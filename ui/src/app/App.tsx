import { useMemo } from 'react'
import { isSimulated } from '@/data/source'
import { AnalyticsPage } from '@/features/analytics/AnalyticsPage'
import { ConfigPage } from '@/features/config/ConfigPage'
import { DashboardPage } from '@/features/dashboard/DashboardPage'
import { LoginPage } from '@/features/login/LoginPage'
import { ManualPage } from '@/features/manual/ManualPage'
import { OptionsPage } from '@/features/options/OptionsPage'
import { PortfolioPage } from '@/features/portfolio/PortfolioPage'
import { PositionsPage } from '@/features/positions/PositionsPage'
import { SpreadsPage } from '@/features/spreads/SpreadsPage'
import { TradeStoryPage } from '@/features/trade-story/TradeStoryPage'
import { WealthPage } from '@/features/wealth/WealthPage'
import { ShellContext, type Shell } from '@/shared/shell'
import { SimulatedBanner } from '@/shared/SimulatedBanner'
import { EngineGate } from './EngineGate'
import { PAGES, type PageKey } from './route'
import { Sidebar } from './Sidebar'
import { navigate, useRoute } from './useRoute'
import { useSession } from './useSession'
import styles from './App.module.css'

const go = (key: string, params?: Readonly<Record<string, string>>): void => {
  const target = PAGES.find((p) => p.key === key)
  if (target) navigate(target.key, params)
}

function Page({ page }: { page: PageKey }) {
  if (page === 'dashboard') return <DashboardPage />
  if (page === 'options-intelligence') return <OptionsPage />
  if (page === 'trade-center') return <TradeStoryPage />
  if (page === 'portfolio-risk') return <PortfolioPage />
  if (page === 'positions') return <PositionsPage />
  if (page === 'wealth') return <WealthPage />
  if (page === 'review') return <AnalyticsPage />
  if (page === 'manual-orders') return <ManualPage />
  if (page === 'spread-manager') return <SpreadsPage />
  return <ConfigPage />
}

function Workstation() {
  const { session, signedIn, signOut } = useSession()
  const { page, params } = useRoute()
  const username = session?.username ?? ''
  const shell = useMemo<Shell>(() => ({ current: page, params, items: PAGES, go, username, signOut }), [page, params, username, signOut])

  const banner = isSimulated() ? null : <SimulatedBanner />
  if (!session) return <>{banner}<LoginPage onSignedIn={signedIn} /></>
  return (
    <ShellContext.Provider value={shell}>
      {banner}
      <Sidebar current={page} onSelect={navigate} />
      <main className={styles.main}>
        <Page page={page} />
      </main>
    </ShellContext.Provider>
  )
}

export function App() {
  return (
    <EngineGate>
      <Workstation />
    </EngineGate>
  )
}
