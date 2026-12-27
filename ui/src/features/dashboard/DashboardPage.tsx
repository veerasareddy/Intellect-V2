import type { ReactNode } from 'react'
import type { HealthSnapshot } from '@/data/health'
import { useLocks } from '@/shared/locks'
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
import { VerdictCard } from './command/VerdictCard'
import { Banner } from './panels/Banner'
import { Connecting } from './panels/Connecting'
import { DashboardHeader } from './panels/DashboardHeader'
import { ReadinessStrip } from './panels/ReadinessStrip'
import { useDashboard, type Dashboard } from './useDashboard'
import styles from './DashboardPage.module.css'
interface LoadedProps { readonly snapshot: HealthSnapshot; readonly dashboard: Dashboard; readonly command: Command }
function CommandCentre({ snapshot, dashboard, command }: LoadedProps) {
  const { system } = snapshot.data
  const { holds } = useLocks()
  const positions = command.positionsStale ? null : command.positions
  const verdict = verdictOf({ items: dashboard.readiness, running: system.running && !system.shutdown, brokerConnected: system.broker_connected, unprotected: positions === null ? null : positions.summary.positions - positions.summary.covered, holds })
  const checked = dashboard.feed.ageSec === null ? '' : `checked ${String(Math.round(dashboard.feed.ageSec))}s ago`
  return (
    <>
      <VerdictCard verdict={verdict} mode={checked} checked={<ReadinessStrip items={dashboard.readiness} />} />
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
  return (
    <>
      {dashboard.live.failing ? <Banner /> : null}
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
          <PageHeader title="Dashboard" subtitle="Connecting to live services…" />
          <Connecting failing={dashboard.live.failing} onRetry={dashboard.live.retry} />
        </>
      )}
    </div>
  )
}
