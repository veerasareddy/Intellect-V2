/**
 * KIRO-06 fix 1 — keep-alive pages must not all re-render on every navigation.
 *
 * Production defect (measured 2026-10-26, long-lived tab, every page visited):
 * each sidebar click cost one 174–179 ms React commit that re-rendered EVERY
 * mounted page, including 386 hidden Live Feed rows. Root cause: App rendered
 * the keep-alive list as `NAV_ITEMS.map(item => item.render())` inside App,
 * so every `setPage` re-rendered every visited page.
 *
 * Expected: navigating A→B re-renders only the pages whose active flag flips
 * (A and B). A third visited page C renders 0 times. Pages still update from
 * their own state, sockets and queries; only the parent-driven render goes.
 */
import { describe, it, expect, beforeAll, afterAll, vi } from 'vitest'
import { act, useContext } from 'react'
import { installMiniDom, type MiniDomHandle } from './test-utils/miniDom'
import { AppNavigationContext, type PageKey } from '../app/navigation'

const h = vi.hoisted(() => {
  const renders: Record<string, number> = {}
  const nav: { setPage: ((p: PageKey) => void) | null } = { setPage: null }
  return { renders, nav }
})

// A stub page counts its own renders. Like AppPageHeader, a small child reads
// the navigation context (that child may re-render; the page body must not).
function makeStub(key: string) {
  function NavGrab() {
    const ctx = useContext(AppNavigationContext)
    h.nav.setPage = ctx?.setPage ?? null
    return null
  }
  return function StubPage() {
    h.renders[key] = (h.renders[key] ?? 0) + 1
    return <div data-page={key}><NavGrab /></div>
  }
}

vi.mock('../pages/HealthPage', () => ({ HealthPage: makeStub('health') }))
vi.mock('../pages/ChartsPage', () => ({ ChartsPage: makeStub('charts') }))
vi.mock('../pages/OptionsIntelligencePage', () => ({ OptionsIntelligencePage: makeStub('options-intelligence') }))
vi.mock('../pages/LiveFeedPage', () => ({ LiveFeedPage: makeStub('live-feed') }))
vi.mock('../pages/TradeCenterPage', () => ({ TradeCenterPage: makeStub('trade-center') }))
vi.mock('../pages/PortfolioRiskPage', () => ({ PortfolioRiskPage: makeStub('portfolio-risk') }))
vi.mock('../pages/PositionsPage', () => ({ PositionsPage: makeStub('positions') }))
vi.mock('../pages/WealthPage', () => ({ WealthPage: makeStub('wealth') }))
vi.mock('../pages/ReviewPage', () => ({ ReviewPage: makeStub('review') }))
vi.mock('../pages/ManualOrdersPage', () => ({ ManualOrdersPage: makeStub('manual-orders') }))
vi.mock('../pages/SpreadManagerPage', () => ({ default: makeStub('spread-manager') }))
vi.mock('../pages/LabsPage', () => ({ LabsPage: makeStub('labs') }))
vi.mock('../components/config/ConfigPage', () => ({ default: makeStub('config') }))
vi.mock('../pages/LoginPage', () => ({ LoginPage: () => <div>login</div> }))
vi.mock('../live/useSystemEventsChannel', () => ({ useSystemEventsChannel: () => {} }))
vi.mock('../live/useTradeSoundChannel', () => ({ useTradeSoundChannel: () => {} }))
vi.mock('../hooks/useVersionWatch', () => ({ useVersionWatch: () => ({ updated: false, reload: () => {} }) }))
vi.mock('../live/serverReachability', () => ({ useServerReachable: () => ({ reachable: true, consecutiveFailures: 0, lastOkAt: 0 }) }))
vi.mock('../components/SetupChecklist', () => ({ SetupChecklist: () => null }))
vi.mock('../components/TelegramConnect', () => ({ TelegramConnect: () => null }))
vi.mock('../components/core/Toast', () => ({ ToastContainer: () => null }))

let dom: MiniDomHandle
const realFetch = globalThis.fetch

beforeAll(() => {
  dom = installMiniDom()
  // Logged-in session so App renders the shell, not the login page.
  window.localStorage.setItem('intellect_auth_token', 'test-token')
  window.localStorage.setItem('intellect_auth_expiry', String(Date.now() + 3_600_000))
  // App's own timers (version chip, cache warm) must not reach a network.
  globalThis.fetch = (() => new Promise(() => {})) as typeof fetch
})
afterAll(() => {
  globalThis.fetch = realFetch
  dom.uninstall()
})

async function flush() {
  // Let lazy() page chunks resolve and Suspense commit.
  for (let i = 0; i < 5; i++) {
    await act(async () => { await new Promise(r => setTimeout(r, 0)) })
  }
}

async function go(page: PageKey) {
  expect(h.nav.setPage, 'navigation context not captured').toBeTypeOf('function')
  await act(async () => { h.nav.setPage!(page) })
  await flush()
}

describe('App keep-alive pages', () => {
  it('navigating A→B does not re-render a third visited page C', async () => {
    const { createRoot } = await import('react-dom/client')
    const { default: App } = await import('../app/App')
    const root = createRoot(dom.container() as unknown as Element)

    // A = health (initial page), then visit B = charts and C = live-feed.
    await act(async () => { root.render(<App />) })
    await flush()
    await go('charts')
    await go('live-feed')
    await go('health')
    expect(h.renders['health']).toBeGreaterThan(0)
    expect(h.renders['charts']).toBeGreaterThan(0)
    expect(h.renders['live-feed']).toBeGreaterThan(0)

    for (const k of Object.keys(h.renders)) h.renders[k] = 0
    await go('charts') // A → B

    expect(h.renders['live-feed'], 'hidden page C re-rendered on an A→B navigation').toBe(0)
    // A and B flip isActive, so each renders (at most twice in dev double-render paths).
    expect(h.renders['health']).toBeGreaterThanOrEqual(1)
    expect(h.renders['charts']).toBeGreaterThanOrEqual(1)

    await act(async () => { root.unmount() })
  })
})
