/**
 * KIRO-06 fix 6b — the delta-ladder socket had no stall watchdog.
 *
 * useDeltaLadderWS reconnected only on `onclose` and ignored binary frames.
 * The server sends text only when the chain changes, plus a binary b"ping"
 * every 15 s, so a socket whose data loop had died (no onclose, no onerror)
 * stayed open forever and the ladder froze with no reconnect and no warm poll.
 *
 * The server now sends a text {type:'keepalive'} at least every 5 s (6a).
 * Expected on the client:
 *   - no TEXT frame for 12 s → close and reconnect through the onclose path;
 *     binary pings do not count as liveness;
 *   - a keepalive every 4 s keeps the socket (no reconnect);
 *   - a keepalive is never merged as data (data_version stays frozen, so the
 *     stale badges keep telling the truth);
 *   - the watchdog is cleared on close and unmount (no leaked timers, no storm).
 */
import { describe, it, expect, beforeAll, afterAll, beforeEach, afterEach, vi } from 'vitest'
import { act, type ReactNode } from 'react'
import { installMiniDom, type MiniDomHandle } from './test-utils/miniDom'
import { useDeltaLadderWS } from '../hooks/useDeltaLadderWS'
import type { DeltaLadderSnapshot } from '../types/manual-orders'

class FakeWebSocket {
  static instances: FakeWebSocket[] = []
  url: string
  closed = false
  sent: string[] = []
  onopen: (() => void) | null = null
  onmessage: ((ev: { data: unknown }) => void) | null = null
  onclose: (() => void) | null = null
  onerror: (() => void) | null = null
  constructor(url: string) { this.url = url; FakeWebSocket.instances.push(this) }
  close() { this.closed = true }
  send(s: string) { this.sent.push(s) }
  open() { this.onopen?.() }
  text(msg: unknown) { this.onmessage?.({ data: JSON.stringify(msg) }) }
  binary() { this.onmessage?.({ data: new ArrayBuffer(4) }) }
}
const live = () => FakeWebSocket.instances.filter(s => !s.closed)

const FULL = {
  type: 'full', symbol: 'ES', underlying_price: 6000, data_version: 41,
  timestamp: '2026-10-27T15:00:00+00:00', all_stale: false, max_greeks_age_ms: 7000,
  calls: [{ delta_target: 50, strike: 6000, contract_symbol: 'C', delta: 0.5, bid: 10, ask: 10.5 }],
  puts: [{ delta_target: 50, strike: 6000, contract_symbol: 'P', delta: -0.5, bid: 9, ask: 9.5 }],
}
const KEEPALIVE = (v = 41) => ({
  type: 'keepalive', data_version: v, max_greeks_age_ms: 7000, timestamp: new Date().toISOString(),
})

let dom: MiniDomHandle
const realFetch = globalThis.fetch
const realWs = (globalThis as { WebSocket?: unknown }).WebSocket
let latest: DeltaLadderSnapshot | null = null
let renders = 0

function Probe({ symbol }: { symbol: string }): ReactNode {
  const { data } = useDeltaLadderWS(symbol)
  latest = data
  renders++
  return null
}

beforeAll(() => {
  dom = installMiniDom()
  ;(window as unknown as { location: Record<string, string> }).location.origin = 'http://localhost'
})
afterAll(() => {
  globalThis.fetch = realFetch
  ;(globalThis as { WebSocket?: unknown }).WebSocket = realWs
  dom.uninstall()
})
beforeEach(() => {
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'setInterval', 'clearInterval', 'Date'] })
  vi.setSystemTime(new Date('2026-10-27T15:00:00Z'))
  FakeWebSocket.instances = []
  ;(globalThis as { WebSocket?: unknown }).WebSocket = FakeWebSocket
  // Warm poll: REST says "warming" (204) so only the socket supplies data.
  globalThis.fetch = (async () => ({ ok: false, status: 204, json: async () => null }) as Response) as typeof fetch
  latest = null
  renders = 0
})
afterEach(() => { vi.useRealTimers() })

async function flush() {
  for (let i = 0; i < 5; i++) await act(async () => { await Promise.resolve() })
}
async function mount() {
  const { createRoot } = await import('react-dom/client')
  const root = createRoot(dom.container() as unknown as Element)
  await act(async () => { root.render(<Probe symbol="ES" />) })
  await flush()
  return root
}
async function advance(ms: number) {
  await act(async () => { await vi.advanceTimersByTimeAsync(ms) })
  await flush()
}
/** Advance `total` ms, calling `each` every `step` ms on the current socket. */
async function run(total: number, step: number, each: (ws: FakeWebSocket) => void) {
  for (let t = 0; t < total; t += step) {
    await advance(step)
    const ws = FakeWebSocket.instances[FakeWebSocket.instances.length - 1]
    if (!ws.closed) await act(async () => { each(ws) })
  }
}
async function openWithFull() {
  const root = await mount()
  expect(FakeWebSocket.instances).toHaveLength(1)
  const ws = FakeWebSocket.instances[0]
  await act(async () => { ws.open(); ws.text(FULL) })
  await flush()
  expect(latest?.data_version).toBe(41)
  return { root, ws }
}

describe('delta-ladder stall watchdog', () => {
  it('binary pings only for 13 s: closes the silent socket and reconnects', async () => {
    const { root, ws } = await openWithFull()
    await run(13_000, 1_000, s => s.binary())
    expect(ws.closed, 'stalled socket left open').toBe(true)
    expect(FakeWebSocket.instances.length, 'no reconnect after a 13 s text stall').toBe(2)
    expect(live()).toHaveLength(1)
    await act(async () => { root.unmount() })
  })

  it('a text keepalive every 4 s keeps the socket: no reconnect in 30 s', async () => {
    const { root, ws } = await openWithFull()
    await run(30_000, 4_000, s => { s.binary(); s.text(KEEPALIVE()) })
    expect(FakeWebSocket.instances).toHaveLength(1)
    expect(ws.closed).toBe(false)
    await act(async () => { root.unmount() })
  })

  it('a keepalive is not data: snapshot and data_version stay frozen', async () => {
    const { root, ws } = await openWithFull()
    const before = latest
    const rendersBefore = renders
    await act(async () => { ws.text(KEEPALIVE(99)) })
    await flush()
    expect(latest).toBe(before)
    expect(latest?.data_version).toBe(41)
    expect(latest?.timestamp).toBe(FULL.timestamp)
    expect(renders).toBe(rendersBefore)
    await act(async () => { root.unmount() })
  })

  it('a stalled reconnect does not storm: one live socket at a time', async () => {
    const { root } = await openWithFull()
    // Neither socket ever speaks text again; the replacement never even opens.
    await run(40_000, 1_000, () => {})
    expect(live().length).toBeLessThanOrEqual(1)
    // 40 s of total silence: one replacement per ≥12 s stall, not per tick.
    expect(FakeWebSocket.instances.length).toBeLessThanOrEqual(4)
    expect(FakeWebSocket.instances.length).toBeGreaterThanOrEqual(3)
    await act(async () => { root.unmount() })
  })

  it('unmount clears the watchdog: no timers left, no reconnect afterwards', async () => {
    const { root } = await openWithFull()
    await act(async () => { root.unmount() })
    const n = FakeWebSocket.instances.length
    expect(vi.getTimerCount()).toBe(0)
    await advance(60_000)
    expect(FakeWebSocket.instances.length).toBe(n)
    expect(live()).toHaveLength(0)
  })
})
