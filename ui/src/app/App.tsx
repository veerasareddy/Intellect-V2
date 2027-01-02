import { useMemo, useState, type ReactNode } from 'react'
import { alertsEngine } from '@/data/alerts'
import { controlEngine, type ControlEngine } from '@/data/controls'
import { ownerEngine, type OwnerEngine } from '@/data/owner'
import { playerEngine } from '@/data/player'
import { isSimulated } from '@/data/source'
import { AnalyticsPage } from '@/features/analytics/AnalyticsPage'
import { ConfigPage } from '@/features/config/ConfigPage'
import { DashboardPage } from '@/features/dashboard/DashboardPage'
import { EngineLogin } from '@/features/login/EngineLogin'
import { LoginPage } from '@/features/login/LoginPage'
import { ManualPage } from '@/features/manual/ManualPage'
import { OptionsPage } from '@/features/options/OptionsPage'
import { PortfolioPage } from '@/features/portfolio/PortfolioPage'
import { PositionsPage } from '@/features/positions/PositionsPage'
import { SpreadsPage } from '@/features/spreads/SpreadsPage'
import { TradeStoryPage } from '@/features/trade-story/TradeStoryPage'
import { WealthPage } from '@/features/wealth/WealthPage'
import { useLocks } from '@/shared/locks'
import { ShellContext, type Shell } from '@/shared/shell'
import { SimulatedBanner } from '@/shared/SimulatedBanner'
import { AlertBell } from './alerts/AlertBell'
import { AlertsProvider } from './alerts/AlertsProvider'
import { LockedAlerts } from './alerts/LockedAlerts'
import { StandingAlerts } from './alerts/StandingAlerts'
import { EngineGate } from './EngineGate'
import { LockedBanner } from './player/LockedBanner'
import { PageBoundary } from './player/PageBoundary'
import { PlayerPage } from './player/PlayerPage'
import { PlayerProvider } from './player/PlayerProvider'
import { SessionBanner } from './player/SessionBanner'
import { PAGES, type PageKey } from './route'
import { LockedQuit } from './stop/LockedQuit'
import { useShellQuit, type ShellQuit } from './stop/shellQuit'
import { StopAnswer } from './stop/StopAnswer'
import { Sidebar } from './Sidebar'
import { NextStep } from './start/NextStep'
import { SetupGate } from './start/SetupGate'
import { navigate, useRoute } from './useRoute'
import { useEngineSession } from './useEngineSession'
import { TopBarFrame } from './topbar/TopBarFrame'
import { useSession } from './useSession'
import styles from './App.module.css'

/** An install has one owner and no username (21 §5). */
const OWNER_NAME = 'Owner'

const go = (key: string, params?: Readonly<Record<string, string>>): void => {
  const target = PAGES.find((p) => p.key === key)
  if (target) navigate(target.key, params)
}

function Page({ page, engine }: { page: PageKey; engine: ControlEngine | null }) {
  if (page === 'player') return <PlayerPage />
  if (page === 'dashboard') return <DashboardPage control={engine} />
  if (page === 'options-intelligence') return <OptionsPage />
  if (page === 'trade-center') return <TradeStoryPage />
  if (page === 'portfolio-risk') return <PortfolioPage />
  if (page === 'positions') return <PositionsPage />
  if (page === 'wealth') return <WealthPage />
  if (page === 'review') return <AnalyticsPage />
  if (page === 'manual-orders') return <ManualPage />
  if (page === 'spread-manager') return <Locked><SpreadsPage /></Locked>
  return <ConfigPage />
}

/** A page that does not ask `shared/locks` itself is switched off as a whole. */
function Locked({ children }: { children: ReactNode }) {
  const { reducing } = useLocks()
  return <fieldset className={styles.locked} disabled={reducing !== null} title={reducing ?? undefined}>{children}</fieldset>
}

interface PagesProps {
  readonly engine: ControlEngine | null
  readonly username: string
  readonly signOut: () => void
  readonly quit?: ShellQuit | undefined
}
function Pages({ engine, username, signOut, quit }: PagesProps) {
  const { page, params } = useRoute()
  const shell = useMemo<Shell>(() => ({ current: page, params, items: PAGES, go }), [page, params])
  return (
    <ShellContext.Provider value={shell}>
      <Sidebar current={page} onSelect={navigate} />
      <main className={styles.main}>
        <TopBarFrame engine={engine} username={username} signOut={signOut} bell={<AlertBell />} quit={quit}
          banner={<><SessionBanner /><StandingAlerts /><NextStep page={page} /></>}>
          <PageBoundary page={page}>
            <Page page={page} engine={engine} />
          </PageBoundary>
        </TopBarFrame>
        {engine === null ? null : <StopAnswer engine={engine} />}
      </main>
    </ShellContext.Provider>
  )
}

/** In a browser there is no engine: the prototype's sign-in on the mock. */
function Prototype() {
  const { session, signedIn, signOut } = useSession()
  return session ? <Pages engine={null} username={session.username} signOut={signOut} /> : <LoginPage onSignedIn={signedIn} />
}

/** Inside the app the engine alone answers for the session. */
function Desktop({ engine }: { engine: OwnerEngine }) {
  const { signedIn, leaving, notice, open, signOut } = useEngineSession(engine)
  const [player] = useState(playerEngine)
  const [control] = useState(controlEngine)
  const [alerts] = useState(alertsEngine)
  const quit = useShellQuit()
  if (signedIn && player !== null) {
    const pages = <Pages engine={control} username={OWNER_NAME} signOut={signOut} quit={quit} />
    return (
      <SetupGate engine={engine}>
        <PlayerProvider engine={player}>
          {alerts === null ? pages : <AlertsProvider engine={alerts}>{pages}</AlertsProvider>}
        </PlayerProvider>
      </SetupGate>
    )
  }
  return (
    <>
      {player === null ? null : <LockedBanner owner={engine} player={player} />}
      <LockedAlerts owner={engine} />
      <LockedQuit quit={quit} engine={control} />
      <EngineLogin engine={engine} notice={notice} leaving={leaving} onSignedIn={open} />
    </>
  )
}

function Workstation() {
  const [engine] = useState(ownerEngine)
  return (
    <>
      {isSimulated() ? <SimulatedBanner /> : null}
      {engine === null ? <Prototype /> : <Desktop engine={engine} />}
    </>
  )
}

export function App() {
  return (
    <EngineGate>
      <Workstation />
    </EngineGate>
  )
}
