/**
 * KIRO-06 fix 3 — the Manual page must not re-render at the /ws/positions frame rate.
 *
 * Production defect (measured 2026-10-26, flat book): ManualOrdersPage rendered
 * ~4×/s, the same rate as /ws/positions frames, and cascaded into every child
 * (CandleChart5m alone 452 ms per 20 s). Root cause: useSafetyStatus called
 * setStatus(prev => ({ ...new object })) on every WS frame and every REST poll,
 * even when killSwitch / dryRun / environment were unchanged, so React always
 * re-rendered the page. QuickChart (primitive props) was not memoised, so each
 * page render re-rendered the chart too.
 *
 * Expected: identical frames cause no re-render; a real kill-switch change is
 * applied on the frame that carries it (no debounce, no delay).
 */
import { describe, it, expect, beforeAll, afterAll, beforeEach, afterEach, vi } from 'vitest'
import { act } from 'react'
import { installMiniDom, type MiniDomHandle } from './test-utils/miniDom'
import type { SafetyStatus } from '../types/manual-orders'

class FakeWebSocket {
  static instances: FakeWebSocket[] = []
  url: string
  onmessage: ((ev: { data: string }) => void) | null = null
  onclose: (() => void) | null = null
  onerror: (() => void) | null = null
  constructor(url: string) { this.url = url; FakeWebSocket.instances.push(this) }
  close() { /* inert */ }
  send() { /* inert */ }
  emit(msg: unknown) { this.onmessage?.({ data: JSON.stringify(msg) }) }
}

function frame(seq: number, killSwitch = false) {
  return {
    seq, stream_sequence: seq, timestamp: `2026-10-26T20:00:${String(seq).padStart(2, '0')}Z`,
    positions: [],
    safety_status: { kill_switch: killSwitch, dry_run: false, environment: 'paper', ready: true, broker_connected: true },
  }
}

let dom: MiniDomHandle
const realFetch = globalThis.fetch
const realWs = (globalThis as { WebSocket?: unknown }).WebSocket
beforeAll(() => { dom = installMiniDom() })
afterAll(() => {
  globalThis.fetch = realFetch
  ;(globalThis as { WebSocket?: unknown }).WebSocket = realWs
  dom.uninstall()
})
beforeEach(() => {
  FakeWebSocket.instances = []
  ;(globalThis as { WebSocket?: unknown }).WebSocket = FakeWebSocket
})
afterEach(() => { vi.useRealTimers() })

async function mountProbe() {
  const { createRoot } = await import('react-dom/client')
  const { useSafetyStatus } = await import('../hooks/useSafetyStatus')
  const probe = { renders: 0, status: null as SafetyStatus | null }
  function Probe() {
    probe.status = useSafetyStatus()
    probe.renders++
    return null
  }
  const root = createRoot(dom.container() as unknown as Element)
  await act(async () => { root.render(<Probe />) })
  return { probe, root }
}

describe('useSafetyStatus', () => {
  it('identical /ws/positions frames do not re-render; a kill switch lands on its own frame', async () => {
    globalThis.fetch = (() => new Promise(() => {})) as typeof fetch // REST stays pending
    const { probe, root } = await mountProbe()
    const ws = FakeWebSocket.instances.at(-1)!
    expect(ws.url).toContain('/ws/positions')

    const before = probe.renders
    // ≤ 1 below: React may run the component once more before it bails out on
    // an unchanged state (children are not re-rendered); one per frame is the bug.
    for (let i = 1; i <= 10; i++) await act(async () => { ws.emit(frame(i)) })
    expect(probe.renders - before, '10 identical safety frames re-rendered the page').toBeLessThanOrEqual(1)
    expect(probe.status?.killSwitch).toBe(false)

    await act(async () => { ws.emit(frame(11, true)) })
    expect(probe.status?.killSwitch, 'kill switch must apply on the frame that carries it').toBe(true)

    await act(async () => { ws.emit(frame(12, false)) })
    expect(probe.status?.killSwitch).toBe(false)

    await act(async () => { root.unmount() })
  })

  it('identical REST polls do not re-render', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'setInterval', 'clearInterval'] })
    const body = { kill_switch: false, dry_run: false, environment: 'paper', ready: true, broker_connected: true }
    globalThis.fetch = (async () => ({ ok: true, json: async () => body })) as unknown as typeof fetch
    const { probe, root } = await mountProbe() // the socket never delivers, so REST stays primary

    await act(async () => { await vi.advanceTimersByTimeAsync(3000) }) // settle debounced ready/connected
    const before = probe.renders
    for (let i = 0; i < 5; i++) { // 5 more identical polls, each committed on its own
      await act(async () => { await vi.advanceTimersByTimeAsync(2000) })
    }
    // ≤ 1: React may run the component once more before it bails out on an
    // unchanged state (children are not re-rendered); one per poll is the bug.
    expect(probe.renders - before, '5 identical REST polls re-rendered the page').toBeLessThanOrEqual(1)

    await act(async () => { root.unmount() })
  })
})

describe('QuickChart', () => {
  it('is memoised (primitive props), so a parent re-render with the same symbol/price skips it', async () => {
    const { QuickChart } = await import('../components/manual-orders/QuickChart')
    expect((QuickChart as unknown as { $$typeof?: symbol }).$$typeof).toBe(Symbol.for('react.memo'))
  })
})
