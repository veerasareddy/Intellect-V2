import { lazy, memo, Suspense, useEffect } from 'react'
import { getClient } from '../client'
import { ToastHost } from '../dna/components'
import { FirstRun, Login } from './Login'
import { AlertsInbox, DecisionDrawer, DiagnosticsDrawer, EventsDrawer, OptionChartModal, ScenarioPlayer, TimelineDrawer } from './Overlays'
import { ConnectionBanner, Sidebar, SimBanner, TopBar } from './Shell'
import { PAGES, useUi, type PageKey } from './store'

const PAGE_COMPONENTS: Record<PageKey, React.LazyExoticComponent<() => React.JSX.Element>> = {
  dashboard: lazy(() => import('../pages/dashboard/DashboardPage')),
  manual: lazy(() => import('../pages/manual/ManualPage')),
  positions: lazy(() => import('../pages/positions/PositionsPage')),
  spreads: lazy(() => import('../pages/spreads/SpreadsPage')),
  portfolio: lazy(() => import('../pages/portfolio/PortfolioPage')),
  wealth: lazy(() => import('../pages/wealth/WealthPage')),
  tracking: lazy(() => import('../pages/tracking/TrackingPage')),
  logs: lazy(() => import('../pages/logs/TradeLogsPage')),
  config: lazy(() => import('../pages/config/ConfigPage')),
}

/** Visited pages stay mounted and are hidden when inactive (REQ-UI-006). */
const KeepAlive = memo(function KeepAlive({ k, active }: { k: PageKey; active: boolean }) {
  const C = PAGE_COMPONENTS[k]
  return <div style={{ display: active ? 'block' : 'none' }} data-testid={`page-${k}`} aria-hidden={!active}><Suspense fallback={<div style={{ padding: 24 }} />}><C /></Suspense></div>
})

export default function App() {
  const user = useUi((s) => s.user), firstRunDone = useUi((s) => s.firstRunDone)
  const page = useUi((s) => s.page), visited = useUi((s) => s.visited)
  useEffect(() => { getClient() }, [])
  useEffect(() => {
    const onHash = () => { const h = window.location.hash.slice(1) as PageKey; if (PAGES.some((p) => p.key === h)) useUi.getState().setPage(h) }
    window.addEventListener('hashchange', onHash)
    return () => window.removeEventListener('hashchange', onHash)
  }, [])
  if (!user) return <><Login /><ToastHost /></>
  return (
    <>
      <Sidebar />
      <main>
        <SimBanner />
        <TopBar />
        <ConnectionBanner />
        {PAGES.filter((p) => visited.has(p.key) || p.key === page).map((p) => <KeepAlive key={p.key} k={p.key} active={p.key === page} />)}
      </main>
      {!firstRunDone && <FirstRun />}
      <TimelineDrawer /><DecisionDrawer /><AlertsInbox /><EventsDrawer /><ScenarioPlayer /><OptionChartModal /><DiagnosticsDrawer />
      <ToastHost />
    </>
  )
}
