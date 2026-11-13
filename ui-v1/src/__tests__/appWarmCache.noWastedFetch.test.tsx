/**
 * KIRO-06 lower-priority — App `warmCache` fired fetches nobody read.
 *
 * Production defect (measured 2026-10-26, cold load, every page): ~800 ms after
 * login App sent GET /api/views/portfolio-risk, /api/positions and /api/health
 * with plain `fetch(..., { cache: 'no-store' })` and dropped the bodies. They
 * never entered the React Query cache (PortfolioRiskPage reads
 * ['portfolio-risk'] via useApi; no page queries /api/positions or /api/health),
 * the browser cache was bypassed, and the server's portfolio-risk response
 * cache lives 1.5 s. The ~900 ms "API idle" on every cold load was these calls.
 *
 * Expected: the App shell sends none of these requests on its own.
 */
import { describe, it, expect, beforeAll, afterAll, vi } from 'vitest'
import { act } from 'react'
import { installMiniDom, type MiniDomHandle } from './test-utils/miniDom'

function stub() {
  return function StubPage() { return null }
}

vi.mock('../pages/HealthPage', () => ({ HealthPage: stub() }))
vi.mock('../pages/ChartsPage', () => ({ ChartsPage: stub() }))
vi.mock('../pages/OptionsIntelligencePage', () => ({ OptionsIntelligencePage: stub() }))
vi.mock('../pages/LiveFeedPage', () => ({ LiveFeedPage: stub() }))
vi.mock('../pages/TradeCenterPage', () => ({ TradeCenterPage: stub() }))
vi.mock('../pages/PortfolioRiskPage', () => ({ PortfolioRiskPage: stub() }))
vi.mock('../pages/PositionsPage', () => ({ PositionsPage: stub() }))
vi.mock('../pages/WealthPage', () => ({ WealthPage: stub() }))
vi.mock('../pages/ReviewPage', () => ({ ReviewPage: stub() }))
vi.mock('../pages/ManualOrdersPage', () => ({ ManualOrdersPage: stub() }))
vi.mock('../pages/SpreadManagerPage', () => ({ default: stub() }))
vi.mock('../pages/LabsPage', () => ({ LabsPage: stub() }))
vi.mock('../components/config/ConfigPage', () => ({ default: stub() }))
vi.mock('../pages/LoginPage', () => ({ LoginPage: () => null }))
vi.mock('../live/useSystemEventsChannel', () => ({ useSystemEventsChannel: () => {} }))
vi.mock('../live/useTradeSoundChannel', () => ({ useTradeSoundChannel: () => {} }))
vi.mock('../hooks/useVersionWatch', () => ({ useVersionWatch: () => ({ updated: false, reload: () => {} }) }))
vi.mock('../live/serverReachability', () => ({ useServerReachable: () => ({ reachable: true, consecutiveFailures: 0, lastOkAt: 0 }) }))
vi.mock('../components/SetupChecklist', () => ({ SetupChecklist: () => null }))
vi.mock('../components/TelegramConnect', () => ({ TelegramConnect: () => null }))
vi.mock('../components/core/Toast', () => ({ ToastContainer: () => null }))

const WASTED = ['/api/views/portfolio-risk', '/api/positions', '/api/health']

let dom: MiniDomHandle
const realFetch = globalThis.fetch
const requested: string[] = []

beforeAll(() => {
  dom = installMiniDom()
  window.localStorage.setItem('intellect_auth_token', 'test-token')
  window.localStorage.setItem('intellect_auth_expiry', String(Date.now() + 3_600_000))
  globalThis.fetch = ((input: RequestInfo | URL) => {
    requested.push(typeof input === 'string' ? input : input instanceof URL ? input.href : input.url)
    return new Promise(() => {})
  }) as typeof fetch
})
afterAll(() => {
  globalThis.fetch = realFetch
  dom.uninstall()
})

describe('App shell after login', () => {
  it('sends no fire-and-forget warm-up requests whose bodies nobody reads', async () => {
    const { createRoot } = await import('react-dom/client')
    const { default: App } = await import('../app/App')
    const root = createRoot(dom.container() as unknown as Element)

    await act(async () => { root.render(<App />) })
    // warmCache fired at +800 ms; wait past it.
    await act(async () => { await new Promise(r => setTimeout(r, 1200)) })

    const wasted = requested.filter(u => WASTED.some(w => u === w || u.endsWith(w)))
    expect(wasted, 'App fired warm-up fetches outside the React Query cache').toEqual([])

    await act(async () => { root.unmount() })
  })
})
