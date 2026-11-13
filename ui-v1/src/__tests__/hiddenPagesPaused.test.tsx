/**
 * KIRO-06 fix 5 — hidden keep-alive pages must not keep polling and streaming.
 *
 * Production defect (measured 2026-10-26, long-lived tab vs Manual alone):
 * 3.8 vs 1.25 API req/s, 15 vs 9 sockets, and the hidden Health page alone
 * kept /ws/health/full at 3.9 msg/s, 146 KB/s and 157 DOM mutations/s.
 * Root cause: PageActiveContext only paused useFastQuery. Raw intervals,
 * clocks and sockets started with plain useEffect ignored it:
 *   Health  — /ws/health/full, /api/health/pipeline 15 s, /api/health/full 10 s,
 *             /api/health/option-readiness 30 s, 1 s clock
 *   Charts  — private /ws/bars, /api/health/bars-multi every 30 s
 *   Review  — /api/views/review every 5 s
 *   Wealth  — /api/wealth/full every 10 s, 1 s clock
 *
 * Expected: while the page is hidden, 30 s pass with 0 calls, 0 sockets and
 * 0 renders. On activation the page refetches immediately (1 call, no timer
 * wait). Freshness stays truthful: the clock is not frozen past one tick, and
 * the Wealth badge is not turned STALE by the pause while /ws/wealth (kept
 * open, it is not gated) keeps the snapshot current.
 */
import { describe, it, expect, beforeAll, afterAll, beforeEach, afterEach, vi } from 'vitest'
import { act, Profiler, useState, type ReactNode } from 'react'
import { installMiniDom, type MiniDomHandle } from './test-utils/miniDom'
import { PageActiveContext } from '../hooks/usePageActive'

vi.mock('../components/layout/AppPageHeader', () => ({
  AppPageHeader: ({ children }: { children?: ReactNode }) => <div>{children}</div>,
  PageHeaderChip: ({ children }: { children?: ReactNode }) => <span>{children}</span>,
  BuildTag: () => null,
}))
vi.mock('../hooks/useInstruments', () => ({
  useInstruments: () => ({ instruments: [], scannable: [{ symbol: 'ES' }, { symbol: 'SPX' }], isLoading: false }),
}))
vi.mock('../hooks/useModeContext', () => ({ useMode: () => ({ mode: 'paper' }) }))
vi.mock('../components/common/AccountGrowthChart', () => ({ AccountGrowthChart: () => null }))
vi.mock('../components/trading/AiPostmortemModal', () => ({ AiPostmortemModal: () => null }))
vi.mock('../components/DailySystemReport', () => ({ DailySystemReport: () => null }))
vi.mock('../components/analytics/ExcursionPanel', () => ({ ExcursionPanel: () => null }))
vi.mock('../components/common/EliteWealthChart', () => ({ EliteWealthChart: () => null }))
vi.mock('../components/wealth/WealthAdjustPanel', () => ({ WealthAdjustPanel: () => null }))

// ── Fakes ──────────────────────────────────────────────────────────────────
class FakeWebSocket {
  static instances: FakeWebSocket[] = []
  url: string
  closed = false
  onopen: (() => void) | null = null
  onmessage: ((ev: { data: string }) => void) | null = null
  onclose: (() => void) | null = null
  onerror: (() => void) | null = null
  constructor(url: string) { this.url = url; FakeWebSocket.instances.push(this) }
  get path() { return new URL(this.url).pathname }
  close() { this.closed = true }
  send() { /* inert */ }
  emit(msg: unknown) { this.onmessage?.({ data: JSON.stringify(msg) }) }
}
const sockets = (path: string) => FakeWebSocket.instances.filter(s => s.path === path)
const openSockets = (path: string) => sockets(path).filter(s => !s.closed)

const calls: string[] = []
let respond: (path: string) => unknown = () => ({})
let pending = false
const count = (path: string) => calls.filter(p => p === path).length

function fakeFetch(input: RequestInfo | URL) {
  const path = new URL(String(input), 'http://localhost').pathname
  calls.push(path)
  if (pending) return new Promise<Response>(() => {})
  const body = respond(path)
  return Promise.resolve({ ok: true, status: 200, json: async () => body } as Response)
}

// ── Harness: one page under a PageActiveContext the test can flip ─────────
let dom: MiniDomHandle
const realFetch = globalThis.fetch
const realWs = (globalThis as { WebSocket?: unknown }).WebSocket
let commits = 0
let setActive: (v: boolean) => void = () => {}

function Host({ children }: { children: ReactNode }) {
  const [active, set] = useState(true)
  setActive = set
  return (
    <PageActiveContext.Provider value={active}>
      <Profiler id="page" onRender={() => { commits++ }}>{children}</Profiler>
    </PageActiveContext.Provider>
  )
}

beforeAll(() => {
  dom = installMiniDom()
  ;(window as unknown as { location: Record<string, string> }).location.origin = 'http://localhost'
  // Canvas-drawing children get no context (nothing to draw in node).
  const proto = Object.getPrototypeOf(dom.document.createElement('canvas')) as Record<string, unknown>
  proto.getContext = () => null
  proto.getBoundingClientRect = () => ({ width: 0, height: 0, top: 0, left: 0, right: 0, bottom: 0 })
  ;(globalThis as { ResizeObserver?: unknown }).ResizeObserver = class { observe() {} unobserve() {} disconnect() {} }
  ;(globalThis as { requestAnimationFrame?: unknown }).requestAnimationFrame = (cb: () => void) => setTimeout(cb, 16)
  ;(globalThis as { cancelAnimationFrame?: unknown }).cancelAnimationFrame = (id: number) => clearTimeout(id)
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
  globalThis.fetch = fakeFetch as typeof fetch
  calls.length = 0
  pending = false
  commits = 0
})
afterEach(() => { vi.useRealTimers() })

async function flush() {
  for (let i = 0; i < 5; i++) await act(async () => { await Promise.resolve() })
}

async function mount(el: ReactNode) {
  const { createRoot } = await import('react-dom/client')
  const root = createRoot(dom.container() as unknown as Element)
  await act(async () => { root.render(<Host>{el}</Host>) })
  await flush()
  return root
}

async function advance(ms: number) {
  await act(async () => { await vi.advanceTimersByTimeAsync(ms) })
  await flush()
}

/** Hide the page, let 30 s pass, and return what happened while hidden. */
async function hideFor30s() {
  await act(async () => { setActive(false) })
  await flush()
  const callsBefore = calls.length
  const socketsBefore = FakeWebSocket.instances.length
  commits = 0
  await advance(30_000)
  return {
    calls: calls.slice(callsBefore),
    newSockets: FakeWebSocket.instances.slice(socketsBefore).map(s => s.path),
    commits,
  }
}

async function activate() {
  calls.length = 0
  await act(async () => { setActive(true) })
  await flush()
}

// ── Fixtures ───────────────────────────────────────────────────────────────
const iso = (ms: number) => new Date(ms).toISOString()

function healthSnapshot() {
  return {
    status: 'live', timestamp: iso(Date.now()), seq: 1,
    pipeline_monitor: { components: {}, trading_safe: true, failed: [] },
    data: {
      system: { running: true, shutdown: false, pid: 1, environment: 'paper', broker_connected: true },
      prices: {}, prices_meta: {}, symbols: {}, greek_streaming: {}, instrument: { configured_trade: 'ES' },
      candles: [], mdm: { total: 0, limit: 100, by_owner: {} },
      strategy_scanners: [], es_gate: {}, es_2m_closes: [], es_2m_timestamps: [],
    },
  }
}

function wealthSnapshot(generatedAtMs: number) {
  return {
    status: 'live', stale_after_sec: 120, offline_after_sec: 300, timestamp: iso(generatedAtMs),
    data: {
      source: 'runtime_store',
      system: { environment: 'paper' },
      wealth: {
        generated_at: iso(generatedAtMs), seq: 1, model_name: 'WM235K', current_week: 1,
        current_capital: 5000, sizing_credit: 0, trade_start: 5000, t1: 5100, t2: 5200, t3: 5300,
        week_realized_pnl: 0, week_target: 300, status: 'live',
      },
      plan: { model_name: 'WM235K', row_count: 1, current_row: null, rows: [{ week: 1, trade_start: 5000, t1: 5100, t2: 5200, t3: 5300 }] },
    },
  }
}

function wealthPush(generatedAtMs: number, seq: number) {
  return {
    type: 'wealth', timestamp: iso(Date.now()), seq: Date.now(),
    models: { WM235K: { ...wealthSnapshot(generatedAtMs).data.wealth, seq } },
  }
}

// ── Tests ──────────────────────────────────────────────────────────────────
describe('hidden keep-alive pages pause their own polls, clocks and sockets', () => {
  it('Analytics (ReviewPage): no /api/views/review while hidden; one immediate refetch on activation', async () => {
    respond = () => ({ data: null })
    const { ReviewPage } = await import('../pages/ReviewPage')
    const root = await mount(<ReviewPage />)
    expect(count('/api/views/review')).toBeGreaterThan(0)

    const hidden = await hideFor30s()
    expect(hidden.calls.filter(p => p === '/api/views/review'), 'hidden Analytics kept polling').toEqual([])
    expect(hidden.commits, 'hidden Analytics re-rendered').toBe(0)

    await activate()
    expect(count('/api/views/review'), 'no immediate refetch on activation').toBe(1)
    await act(async () => { root.unmount() })
  })

  it('Charts: /ws/bars closed and no bars-multi while hidden; refetch + socket on activation', async () => {
    respond = () => ({ timeframes: {} })
    const { ChartsPage } = await import('../pages/ChartsPage')
    const root = await mount(<ChartsPage />)
    expect(openSockets('/ws/bars')).toHaveLength(1)

    const hidden = await hideFor30s()
    expect(openSockets('/ws/bars'), 'hidden Charts kept its /ws/bars socket').toHaveLength(0)
    expect(hidden.calls.filter(p => p === '/api/health/bars-multi'), 'hidden Charts kept polling bars-multi').toEqual([])
    expect(hidden.newSockets).toEqual([])

    await activate()
    expect(count('/api/health/bars-multi'), 'no immediate bars refetch on activation').toBeGreaterThan(0)
    expect(openSockets('/ws/bars'), 'socket not reopened on activation').toHaveLength(1)
    await act(async () => { root.unmount() })
  })

  it('Health: /ws/health/full closed, no REST polls and no clock renders while hidden; immediate refetch on activation', async () => {
    respond = (p) => {
      if (p === '/api/health/full') return healthSnapshot()
      if (p === '/api/health/pipeline') return { trading_safe: true, components: {} }
      if (p === '/api/health/option-readiness') return { strikes_total: 0, pct_ready: 0, symbol: 'ES' }
      if (p.startsWith('/api/flow/')) return { status: 'unavailable', data: null }
      return {}
    }
    const { HealthPage } = await import('../pages/HealthPage')
    const root = await mount(<HealthPage />)
    expect(openSockets('/ws/health/full')).toHaveLength(1)
    expect(count('/api/health/pipeline')).toBeGreaterThan(0)
    expect(count('/api/health/option-readiness')).toBeGreaterThan(0)

    const hidden = await hideFor30s()
    expect(openSockets('/ws/health/full'), 'hidden Health kept /ws/health/full open').toHaveLength(0)
    const healthCalls = hidden.calls.filter(p => p.startsWith('/api/health/'))
    expect(healthCalls, 'hidden Health kept polling').toEqual([])
    expect(hidden.newSockets.filter(p => p === '/ws/health/full')).toEqual([])
    expect(hidden.commits, 'hidden Health re-rendered (1 s clock)').toBe(0)

    await activate()
    expect(openSockets('/ws/health/full'), 'socket not reopened on activation').toHaveLength(1)
    expect(count('/api/health/pipeline'), 'pipeline not refetched immediately').toBe(1)
    expect(count('/api/health/option-readiness'), 'readiness not refetched immediately').toBe(1)
    // HealthPage's own load + PipelineHealthPanel's v2 fallback read.
    expect(count('/api/health/full'), 'health snapshot not refetched immediately').toBe(2)
    // The clock resumes: it ticks within one second of activation.
    commits = 0
    await advance(1_000)
    expect(commits, 'clock did not resume after activation').toBeGreaterThan(0)
    await act(async () => { root.unmount() })
  })

  it('Wealth: no /api/wealth/full and no clock renders while hidden; immediate refetch; no false STALE', async () => {
    const t0 = Date.now()
    respond = (p) => {
      if (p === '/api/wealth/full') return wealthSnapshot(Date.now())
      if (p === '/api/wealth/models') return { active_model: 'WM235K', models: [] }
      return {}
    }
    const { WealthPage } = await import('../pages/WealthPage')
    const container = dom.container()
    const { createRoot } = await import('react-dom/client')
    const root = createRoot(container as unknown as Element)
    await act(async () => { root.render(<Host><WealthPage /></Host>) })
    await flush()
    expect(count('/api/wealth/full')).toBe(1)
    expect(container.textContent).toContain('LIVE')

    const hidden = await hideFor30s()
    expect(hidden.calls.filter(p => p.startsWith('/api/wealth/')), 'hidden Wealth kept polling').toEqual([])
    expect(hidden.commits, 'hidden Wealth re-rendered (1 s clock)').toBe(0)
    // /ws/wealth is NOT gated (low-rate push, keeps the snapshot current).
    expect(openSockets('/ws/wealth').length, '/ws/wealth must stay subscribed').toBeGreaterThan(0)

    // Hidden for 10 more minutes; the publisher keeps pushing every 60 s.
    for (let i = 1; i <= 10; i++) {
      await advance(60_000)
      const ws = openSockets('/ws/wealth').at(-1)!
      await act(async () => { ws.emit(wealthPush(Date.now(), 1 + i)) })
    }
    expect(Date.now() - t0).toBeGreaterThan(600_000)

    // Activation with the refetch still in flight: the badge must not turn
    // STALE from the pause (the pushed snapshot is fresh).
    pending = true
    await activate()
    expect(count('/api/wealth/full'), 'no immediate wealth refetch on activation').toBe(1)
    expect(container.textContent, 'reactivation produced a false STALE').not.toContain('STALE')
    expect(container.textContent).toContain('LIVE')
    await act(async () => { root.unmount() })
  })

  it('Wealth: a genuinely stale snapshot still shows STALE within one clock tick of activation', async () => {
    respond = (p) => {
      if (p === '/api/wealth/full') return wealthSnapshot(Date.now())
      if (p === '/api/wealth/models') return { active_model: 'WM235K', models: [] }
      return {}
    }
    const { WealthPage } = await import('../pages/WealthPage')
    const container = dom.container()
    const { createRoot } = await import('react-dom/client')
    const root = createRoot(container as unknown as Element)
    await act(async () => { root.render(<Host><WealthPage /></Host>) })
    await flush()
    expect(container.textContent).toContain('LIVE')

    pending = true          // from here no poll or refetch answers
    await hideFor30s()
    await advance(150_000)  // 3 min hidden, no pushes: the data really is > stale_after old
    await activate()
    await advance(1_000)
    expect(container.textContent, 'the pause hid a real STALE').toContain('STALE')
    await act(async () => { root.unmount() })
  })
})
