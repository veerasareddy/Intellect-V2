import type { Positions } from '@/data/positions'
import { Chip } from '@/shared/Chip'
import { CommandBanner } from '@/shared/CommandBanner'
import { etClock } from '@/shared/etTime'
import { PageHeader } from '@/shared/PageHeader'
import { isReal } from './logic/outcome'
import { ActionDialogs } from './parts/ActionDialogs'
import { Hero } from './parts/Hero'
import { PositionsTable } from './parts/PositionsTable'
import { WorkingOrdersTable } from './parts/WorkingOrdersTable'
import { ProtectionNotice } from './parts/ProtectionNotice'
import { Scoreboard } from './parts/Scoreboard'
import { SessionPulse } from './parts/SessionPulse'
import { TargetDistance } from './parts/TargetDistance'
import { useActions } from './useActions'
import { usePositions } from './usePositions'
import styles from './PositionsPage.module.css'
const envLabel = (environment: string): string => (environment.toLowerCase().startsWith('live') ? 'LIVE' : 'PAPER')
function Chips({ system, stale }: { system: Positions['system']; stale: boolean }) {
  return (
    <>
      <Chip tone={system.broker_connected ? 'live' : 'offline'}>{system.broker_connected ? 'Broker Connected' : 'Broker Offline'}</Chip>
      <Chip tone={stale ? 'warn' : 'live'}>{stale ? 'Orders feed STALE' : 'Orders feed LIVE'}</Chip>
      {system.dry_run ? <Chip tone="warn">DRY RUN</Chip> : null}
      {system.kill_switch ? <Chip tone="offline">KILL SWITCH ON</Chip> : null}
    </>
  )
}
function Body({ data, stale, reload }: { data: Positions; stale: boolean; reload: () => void }) {
  const actions = useActions(reload)
  const { summary, positions: rows, system } = data
  return (
    <div className={styles.body}>
      <CommandBanner banner={actions.banner} onClose={actions.clearBanner} />
      <Hero summary={summary} rows={rows} busy={actions.busy} onFlattenAll={() => { actions.ask({ kind: 'flatten-all' }) }} onCancelAll={() => { actions.ask({ kind: 'cancel-all' }) }} />
      {stale ? <p className={styles.stale} role="status">Showing the last positions received. The latest update failed, so prices and orders may have changed.</p> : null}
      {rows.length === 0 && data.orders.length === 0 ? null : <ProtectionNotice />}
      <WorkingOrdersTable orders={data.orders} busy={actions.busy} onModify={(order) => { actions.ask({ kind: 'modify', order }) }} onCancel={(order) => { actions.ask({ kind: 'cancel', order }) }} onCancelAll={() => { actions.ask({ kind: 'cancel-all' }) }} />
      {rows.length === 0 ? <p className={styles.empty}><strong>No open positions</strong>Positions appear here as soon as an entry fills.</p> : (
        <PositionsTable rows={rows} busy={actions.busy} onLimit={(row) => { actions.ask({ kind: 'limit-exit', row }) }} onMarket={(row) => { actions.ask({ kind: 'market-exit', row }) }} onPolicy={actions.choosePolicy} />
      )}
      <div className={styles.panels}><Scoreboard summary={summary} rows={rows} /><TargetDistance rows={rows} /><SessionPulse summary={summary} pulse={data.pulse} /></div>
      <ActionDialogs action={actions.action} busy={actions.busy} real={isReal(system.environment, system.dry_run)} positions={summary.positions} orders={summary.working_orders} onConfirm={actions.confirm} onClose={actions.dismiss} />
    </div>
  )
}
/** Manage open single-leg exposure: every position with its working orders, protection, shield and the exits you can give it. */
export function PositionsPage() {
  const { feed, reload } = usePositions()
  const data = feed.state === 'ready' ? feed.value : null
  return (
    <div className={styles.page}>
      <PageHeader title="Positions Dashboard" environment={data ? envLabel(data.system.environment) : undefined} subtitle={data ? `Updated ${etClock(data.generated_at)} · ${String(data.summary.positions)} ${data.summary.positions === 1 ? 'position' : 'positions'}` : 'Connecting…'}>
        {data ? <Chips system={data.system} stale={feed.state === 'ready' && feed.stale} /> : null}
      </PageHeader>
      {feed.state === 'failed' ? <div className={styles.error} role="alert"><strong>⚠ Data unavailable</strong>The positions could not be loaded. The page tries again every 2 seconds. Nothing on this page is current.</div> : null}
      {feed.state === 'loading' ? <p className={styles.loading} role="status">Loading positions…</p> : null}
      {data && feed.state === 'ready' ? <Body data={data} stale={feed.stale} reload={reload} /> : null}
    </div>
  )
}
