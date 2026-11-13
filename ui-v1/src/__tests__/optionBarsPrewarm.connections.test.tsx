/**
 * KIRO-06 fix 7 — the option-bars prewarm took the browser's connection pool.
 *
 * Production defect (measured 2026-10-26, Manual page): after each chain load
 * the DeltaStrikeGrid prewarm sent ~31 GET /api/health/option-bars-full
 * (~100 KB, ~300 ms cold) with 4 in flight, out of Chrome's 6 HTTP/1.1
 * connections to the origin. A BUY POST in that ~3 s window queued behind
 * them. On cleanup (symbol/expiry change, unmount) the effect only stopped
 * scheduling; in-flight requests had no AbortSignal and ran to completion.
 *
 * Expected:
 *   - at most 2 prewarm requests in flight at any time;
 *   - nothing is requested until the browser is idle after the first chain
 *     render (requestIdleCallback, setTimeout fallback);
 *   - unmount and symbol/expiry change abort every pending request, start no
 *     new ones, and log nothing (an abort is not an error);
 *   - getOptionBarsFull's signal is optional: callers that omit it keep the
 *     same URL and the 15 s timeout; a caller abort rejects with AbortError.
 */
import { describe, it, expect, beforeAll, afterAll, beforeEach, afterEach, vi } from 'vitest'
import { act, type ReactNode } from 'react'
import { installMiniDom, type MiniDomHandle } from './test-utils/miniDom'
import { useOptionBarsPrewarm } from '../components/manual-orders/useOptionBarsPrewarm'
import { getOptionBarsFull } from '../services/api'
import type { DeltaLadderSnapshot, DeltaLadderRow } from '../types/manual-orders'

// ── Fake fetch: every request stays pending until the test settles it ──────
interface Pending {
  url: string
  signal: AbortSignal | undefined
  settled: boolean
  resolve: () => void
}
let requests: Pending[] = []
let maxInFlight = 0
const inFlight = () => requests.filter(r => !r.settled)

function fakeFetch(input: RequestInfo | URL, init?: RequestInit): Promise<Response> {
  const url = String(input)
  const signal = init?.signal ?? undefined
  return new Promise<Response>((resolve, reject) => {
    const req: Pending = {
      url, signal, settled: false,
      resolve: () => {
        if (req.settled) return
        req.settled = true
        resolve({ ok: true, status: 200, json: async () => ({ status: 'ok', bars: [] }) } as unknown as Response)
      },
    }
    requests.push(req)
    maxInFlight = Math.max(maxInFlight, inFlight().length)
    signal?.addEventListener('abort', () => {
      if (req.settled) return
      req.settled = true
      reject(new DOMException('The operation was aborted.', 'AbortError'))
    })
  })
}

const row = (strike: number, delta: number): DeltaLadderRow => ({
  delta_target: Math.round(Math.abs(delta) * 100), strike, contract_symbol: `X${strike}`,
  delta, bid: 5, ask: 5.5,
} as DeltaLadderRow)

/** 6 calls + 6 puts inside delta 0.10–0.70 → 12 prewarm targets. */
const snap = (symbol: string, expiry = '20261027'): DeltaLadderSnapshot => ({
  type: 'full', symbol, underlying_price: 6000, data_version: 1,
  timestamp: '2026-10-27T15:00:00+00:00', chain_expiry: expiry,
  calls: [6000, 6005, 6010, 6015, 6020, 6025].map((k, i) => row(k, 0.6 - i * 0.08)),
  puts: [5995, 5990, 5985, 5980, 5975, 5970].map((k, i) => row(k, -(0.6 - i * 0.08))),
} as unknown as DeltaLadderSnapshot)

function Probe({ snapshot }: { snapshot: DeltaLadderSnapshot | null }): ReactNode {
  useOptionBarsPrewarm(snapshot)
  return null
}

let dom: MiniDomHandle
const realFetch = globalThis.fetch
let errSpy: ReturnType<typeof vi.spyOn>
let warnSpy: ReturnType<typeof vi.spyOn>

beforeAll(() => {
  dom = installMiniDom()
  ;(window as unknown as { location: Record<string, string> }).location.origin = 'http://localhost'
})
afterAll(() => {
  globalThis.fetch = realFetch
  dom.uninstall()
})
beforeEach(() => {
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'setInterval', 'clearInterval', 'Date'] })
  requests = []
  maxInFlight = 0
  globalThis.fetch = fakeFetch as typeof fetch
  errSpy = vi.spyOn(console, 'error')
  warnSpy = vi.spyOn(console, 'warn')
})
afterEach(() => {
  vi.useRealTimers()
  errSpy.mockRestore()
  warnSpy.mockRestore()
  delete (globalThis as { requestIdleCallback?: unknown }).requestIdleCallback
  delete (globalThis as { cancelIdleCallback?: unknown }).cancelIdleCallback
})

async function flush() {
  for (let i = 0; i < 5; i++) await act(async () => { await Promise.resolve() })
}
async function mount(snapshot: DeltaLadderSnapshot | null) {
  const { createRoot } = await import('react-dom/client')
  const root = createRoot(dom.container() as unknown as Element)
  await act(async () => { root.render(<Probe snapshot={snapshot} />) })
  await flush()
  return root
}
async function advance(ms: number) {
  await act(async () => { await vi.advanceTimersByTimeAsync(ms) })
  await flush()
}
/** Settle in-flight requests one at a time until the prewarm has none left. */
async function drain(limit = 100) {
  for (let i = 0; i < limit; i++) {
    await advance(1_000)
    const open = inFlight()
    if (open.length === 0 && i > 2) return
    if (open[0]) await act(async () => { open[0].resolve() })
    await flush()
  }
}
const prewarmUrls = () => requests.filter(r => r.url.includes('/api/health/option-bars-full'))

describe('option-bars prewarm: connection budget and cancellation', () => {
  it('never has more than 2 requests in flight, and still warms every target', async () => {
    const root = await mount(snap('ES'))
    await drain()
    expect(maxInFlight, 'prewarm took more than 2 connections').toBeLessThanOrEqual(2)
    expect(prewarmUrls()).toHaveLength(12)
    expect(new Set(prewarmUrls().map(r => r.url)).size).toBe(12)
    await act(async () => { root.unmount() })
  })

  it('waits for an idle callback after the first chain render', async () => {
    const idle: Array<() => void> = []
    ;(globalThis as { requestIdleCallback?: unknown }).requestIdleCallback =
      (cb: () => void) => { idle.push(cb); return idle.length }
    ;(globalThis as { cancelIdleCallback?: unknown }).cancelIdleCallback = () => {}
    const root = await mount(snap('ES'))
    await advance(5_000)
    expect(prewarmUrls(), 'prewarm started before the browser was idle').toHaveLength(0)
    expect(idle).toHaveLength(1)
    await act(async () => { idle[0]() })
    await advance(50)
    expect(prewarmUrls().length).toBeGreaterThan(0)
    expect(inFlight().length).toBeLessThanOrEqual(2)
    await act(async () => { root.unmount() })
  })

  it('unmount aborts every pending request, starts none afterwards and logs nothing', async () => {
    const root = await mount(snap('ES'))
    await advance(2_000)
    const pending = inFlight()
    expect(pending.length).toBeGreaterThan(0)
    await act(async () => { root.unmount() })
    await flush()
    for (const r of pending) expect(r.signal?.aborted, `pending ${r.url} not aborted`).toBe(true)
    expect(inFlight()).toHaveLength(0)
    const before = requests.length
    await advance(60_000)
    expect(requests.length, 'requests started after unmount').toBe(before)
    expect(errSpy).not.toHaveBeenCalled()
    expect(warnSpy).not.toHaveBeenCalled()
  })

  it('a symbol change aborts the old symbol\'s pending requests', async () => {
    const { createRoot } = await import('react-dom/client')
    const root = createRoot(dom.container() as unknown as Element)
    await act(async () => { root.render(<Probe snapshot={snap('ES')} />) })
    await advance(2_000)
    const esPending = inFlight()
    expect(esPending.length).toBeGreaterThan(0)
    await act(async () => { root.render(<Probe snapshot={snap('NQ')} />) })
    await flush()
    for (const r of esPending) expect(r.signal?.aborted, `ES request ${r.url} not aborted`).toBe(true)
    await drain()
    const after = requests.slice(esPending.length)
    expect(after.every(r => r.url.includes('symbol=NQ')), 'old symbol kept warming').toBe(true)
    expect(maxInFlight).toBeLessThanOrEqual(2)
    expect(errSpy).not.toHaveBeenCalled()
    await act(async () => { root.unmount() })
  })
})

describe('getOptionBarsFull signal parameter', () => {
  it('without a signal: same URL as before and the 15 s timeout still applies', async () => {
    const p = getOptionBarsFull('ES', 6000, 'C', 300)
    expect(requests).toHaveLength(1)
    expect(requests[0].url).toBe(
      'http://localhost/api/health/option-bars-full?symbol=ES&strike=6000&right=C&n=300&timeframe=120',
    )
    expect(requests[0].signal?.aborted).toBe(false)
    const settled = p.then(() => 'ok', (e: Error) => e.message)
    await vi.advanceTimersByTimeAsync(15_000)
    expect(await settled).toMatch(/timed out/)
  })

  it('a caller abort rejects with AbortError, not a timeout message', async () => {
    const ctrl = new AbortController()
    const p = getOptionBarsFull('ES', 6000, 'C', 300, 120, ctrl.signal)
    expect(requests).toHaveLength(1)
    const settled = p.then(() => null, (e: unknown) => e)
    ctrl.abort()
    await vi.advanceTimersByTimeAsync(15_000) // pre-fix: only the timeout ever settles it
    const err = await settled as { name?: string } | null
    expect(requests[0].signal?.aborted).toBe(true)
    expect(err?.name).toBe('AbortError')
  })
})
