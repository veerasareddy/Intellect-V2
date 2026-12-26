import type { ReactNode } from 'react'
import type { HealthSnapshot } from '@/data/health'
import { isSimulated } from '@/data/source'
import { PageHeader } from '@/shared/PageHeader'
import { HealthTiles } from './command/HealthTiles'
import { LiveDetails } from './command/LiveDetails'
import { healthTiles } from './logic/tiles'
import { todayFigures } from './logic/today'
import { verdictOf } from './logic/verdict'
import { runningNow } from './logic/running'
import { RecentTrades } from './command/RecentTrades'
import { RunningNow } from './command/RunningNow'
import { TodayStrip } from './command/TodayStrip'
import { useCommand, type Command } from './command/useCommand'
import { useKillSwitch } from './command/useKillSwitch'
import { VerdictCard } from './command/VerdictCard'
import { controlLabels } from './logic/controlLabels'
import { environmentLabel } from './logic/format'
import { Banner } from './panels/Banner'
import { ControlBar } from './panels/ControlBar'
import { Connecting } from './panels/Connecting'
import { DashboardHeader } from './panels/DashboardHeader'
import { ReadinessStrip } from './panels/ReadinessStrip'
import { useDashboard, type Dashboard } from './useDashboard'
import styles from './DashboardPage.module.css'
interface LoadedProps { readonly snapshot: HealthSnapshot; readonly dashboard: Dashboard; readonly command: Command }
function CommandCentre({ snapshot, dashboard, command }: LoadedProps) {
  const { system } = snapshot.data
  const kill = useKillSwitch(command.refresh)
  const killSwitch = command.positions === null || command.positionsStale ? null : command.positions.system.kill_switch
  const verdict = verdictOf({ items: dashboard.readiness, running: system.running && !system.shutdown, brokerConnected: system.broker_connected, killSwitch, unprotected: command.positions === null ? null : command.positions.summary.positions - command.positions.summary.covered })
  const checked = dashboard.feed.ageSec === null ? '' : ` · checked ${String(Math.round(dashboard.feed.ageSec))}s ago`
  const mode = `${environmentLabel(system.environment)}${system.dry_run ? ' · DRY RUN' : ''}${checked}`
  return (
    <>
      <VerdictCard verdict={verdict} mode={mode} killSwitch={killSwitch} kill={kill} checked={<ReadinessStrip items={dashboard.readiness} />} />
      {command.stale ? <p className={styles.stale} role="status">Showing the last figures received. The latest update failed, so they may be out of date.</p> : null}
      <HealthTiles tiles={healthTiles(snapshot, dashboard.feed, dashboard.readiness, command.positions)} />
      <TodayStrip figures={todayFigures(command.positions, command.portfolio, command.wealth)} />
      <div className={styles.pair}>
        <RunningNow running={runningNow(command.definitions)} />
        <RecentTrades portfolio={command.portfolio} />
      </div>
    </>
  )
}
function Loaded({ snapshot, dashboard, command, offer }: LoadedProps & { readonly offer: ReactNode }) {
  const { system } = snapshot.data
  const simulated = isSimulated()
  const liveOrders = environmentLabel(system.environment) === 'LIVE' && !system.dry_run
  return (
    <>
      {dashboard.restart.notice ? <Banner kind="restart" notice={dashboard.restart.notice} /> : null}
      {dashboard.live.failing ? <Banner kind="recovering" /> : null}
      {liveOrders ? <Banner kind="live" text={controlLabels(simulated).liveBanner} /> : null}
      <div className={styles.controls}><ControlBar system={system} restarting={dashboard.restart.pending} onRestart={dashboard.restart.start} controls={dashboard.controls} simulated={simulated} /></div>
      <DashboardHeader snapshot={snapshot} feed={dashboard.feed} nowMs={dashboard.nowMs} />
      <div className={styles.body}>
        {offer}
        <CommandCentre snapshot={snapshot} dashboard={dashboard} command={command} />
        <LiveDetails snapshot={snapshot} dashboard={dashboard} />
      </div>
    </>
  )
}
/** The landing page: is it safe to trade, and if not, why not; then the day at a glance, what is running, and everything V1 showed, one press away under Live details. */
export function DashboardPage({ offer }: { readonly offer?: ReactNode }) {
  const dashboard = useDashboard()
  const command = useCommand()
  const { health } = dashboard.live
  return (
    <div className={styles.page}>
      {health ? <Loaded snapshot={health} dashboard={dashboard} command={command} offer={offer} /> : (
        <>
          <PageHeader title="Dashboard" subtitle={dashboard.restart.pending ? 'System is restarting safely. Live services are coming back online one by one.' : 'Connecting to live services…'} />
          <Connecting restarting={dashboard.restart.pending} failing={dashboard.live.failing} onRetry={dashboard.live.retry} />
        </>
      )}
    </div>
  )
}
