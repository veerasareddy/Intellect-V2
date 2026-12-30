import { useState } from 'react'
import type { Positions } from '@/contract/types'
import { positionsEngine, type PositionsEngine } from '@/data/positionsEngine'
import { Chip } from '@/shared/Chip'
import { CommandBanner } from '@/shared/CommandBanner'
import { etClock, etDate } from '@/shared/etTime'
import { brokerConnected } from '@/shared/figures'
import { NeedsApp } from '@/shared/NeedsApp'
import { PageHeader } from '@/shared/PageHeader'
import { isOld } from '@/shared/useAsked'
import { useNow } from '@/shared/useNow'
import { isWorking, listed } from '@/shared/positions/orders'
import { timeLeft } from './logic/session'
import { ActionDialogs } from '@/shared/positions/ActionDialogs'
import { Hero } from './parts/Hero'
import { PositionsTable } from './parts/PositionsTable'
import { ProtectionNotice } from './parts/ProtectionNotice'
import { Sales } from './parts/Sales'
import { Scoreboard } from './parts/Scoreboard'
import { SessionPulse } from './parts/SessionPulse'
import { TargetDistance } from './parts/TargetDistance'
import { TraceDrawer } from './parts/TraceDrawer'
import { WorkingOrdersTable } from './parts/WorkingOrdersTable'
import type { Seen } from '@/shared/positions/plan'
import { useActions, type Actions } from '@/shared/positions/useActions'
import { EVERY_MS, useFigures, type Figures } from './useFigures'
import styles from './PositionsPage.module.css'

/** Whether what the page shows may be old: a topic that is not in step, or an engine that has stopped answering. */
function oldness(f: Figures, now: number): boolean {
  return (f.positions.data !== null && !f.positions.current) || (f.orders.data !== null && !f.orders.current) ||
    isOld(f.venues, EVERY_MS, now) || isOld(f.status, EVERY_MS, now)
}


function ModeChips({ mode }: { mode: Figures['mode']['data'] }) {
  if (mode === null) return null
  return (
    <>
      {mode.dry_run[mode.environment] ? <Chip tone="warn">DRY RUN</Chip> : null}
      {mode.kill_switch ? <Chip tone="offline">KILL SWITCH ON</Chip> : null}
    </>
  )
}

/** Orders that never came are not known: that is neither live nor old. */
function feed(f: Figures, old: boolean): { tone: 'live' | 'warn'; text: string } {
  if (f.orders.data === null) return { tone: 'warn', text: 'Orders feed UNKNOWN' }
  return old ? { tone: 'warn', text: 'Orders feed STALE' } : { tone: 'live', text: 'Orders feed LIVE' }
}

function Chips({ figures, old }: { figures: Figures; old: boolean }) {
  const venues = figures.venues.data?.venues ?? null
  const orders = feed(figures, old)
  return (
    <>
      {venues === null ? null : <Chip tone={brokerConnected(venues) && !old ? 'live' : 'offline'}>{brokerConnected(venues) ? 'Broker Connected' : 'Broker Offline'}</Chip>}
      <Chip tone={orders.tone}>{orders.text}</Chip>
      <ModeChips mode={figures.mode.data} />
    </>
  )
}

function subtitle(f: Figures, old: boolean): string {
  const count = f.positions.data?.positions.length
  if (count === undefined) return 'Connecting…'
  const at = f.venues.data === null ? '—' : etClock(new Date(f.venues.at).toISOString())
  return `Updated ${at}${old ? ' (old)' : ''} · ${String(count)} ${count === 1 ? 'position' : 'positions'}`
}

interface BodyProps {
  readonly engine: PositionsEngine
  readonly figures: Figures
  readonly data: Positions
  readonly old: boolean
  readonly actions: Actions
  readonly seen: Seen
}

function Tables({ engine, figures, data, old, actions, seen }: BodyProps) {
  const [traced, setTraced] = useState<string | null>(null)
  const orders = figures.orders.data?.orders ?? null
  const held = new Set(data.positions.map((p) => p.trade_id))
  const working = listed(orders ?? []).filter(isWorking).length
  const { ask, pending, send } = actions
  const now = figures.status.data?.sessions?.now
  return (
    <>
      {data.positions.length === 0 && working === 0 ? null : <ProtectionNotice />}
      <Sales sales={data.unassigned} pending={pending} onAssign={(sale, trade) => { ask({ kind: 'assign', sale, trade }) }} />
      <WorkingOrdersTable orders={orders} held={held} count={orders === null ? '—' : String(working)} pending={pending}
        onModify={(order) => { ask({ kind: 'modify', order }) }} onCancel={(order) => { ask({ kind: 'cancel', order }) }}
        onCancelAll={() => { ask({ kind: 'cancel-all' }) }} onTrace={setTraced} />
      {data.positions.length === 0 ? <p className={styles.empty}><strong>No open positions</strong>Positions appear here as soon as an entry fills.</p> : (
        <PositionsTable positions={data.positions} pending={pending} old={old} unassigned={data.unassigned.length > 0}
          orders={seen.orders} today={now === undefined ? null : etDate(Date.parse(now)).replaceAll('-', '')}
          onLimit={(trade) => { ask({ kind: 'limit', trade }) }} onSell={(trade) => { ask({ kind: 'sell', trade }) }}
          onPolicy={(p, to) => {
            if (to === p.policy || to === 'UNRESOLVED') return
            if (to === 'USER_MANAGED') ask({ kind: 'takeover', trade: p.trade_id })
            else if (p.policy === 'USER_MANAGED' || p.policy === 'UNRESOLVED') ask({ kind: 'handback', trade: p.trade_id, to })
            else send(p.trade_id, `Management of #${p.trade_id}`, (e) => e.handBack(p.trade_id, to))
          }} />
      )}
      <ActionDialogs actions={actions} seen={seen} />
      <TraceDrawer engine={engine} order={traced} onClose={() => { setTraced(null) }} />
    </>
  )
}

function Body(props: Omit<BodyProps, 'actions' | 'seen'>) {
  const { engine, figures, data, old } = props
  const seen: Seen = { data, orders: figures.orders.data?.orders ?? [] }
  const actions = useActions(engine, seen)
  // Orders that never came are not "none": Cancel all stays possible.
  const none = figures.orders.data !== null && !seen.orders.some(isWorking)
  const summary = figures.stats.data?.summary
  return (
    <div className={styles.body}>
      {actions.banners.map((banner) => <CommandBanner key={banner.subject} banner={banner} onClose={() => { actions.clearBanner(banner.subject) }} />)}
      <Hero totals={data.totals} timeLeft={timeLeft(figures.status.data?.sessions)} pending={actions.pending}
        noPositions={data.positions.some((p) => p.side === 'LONG') ? undefined : 'No position to sell is open.'}
        noOrders={none ? 'No order is working.' : undefined}
        onFlattenAll={() => { actions.ask({ kind: 'sell-all' }) }} onCancelAll={() => { actions.ask({ kind: 'cancel-all' }) }} />
      {old ? <p className={styles.stale} role="status">Showing the last positions received. The latest update failed, so prices, orders and protection may have changed.</p> : null}
      <Tables {...props} actions={actions} seen={seen} />
      <div className={styles.panels}>
        <Scoreboard totals={data.totals} />
        <TargetDistance positions={data.positions} />
        <SessionPulse totals={data.totals} averageHoldS={summary?.avg_hold_s ?? null} />
      </div>
    </div>
  )
}

function Live({ engine }: { engine: PositionsEngine }) {
  const figures = useFigures(engine)
  const now = useNow(1000)
  const old = oldness(figures, now.getTime())
  const { data, problem } = figures.positions
  return (
    <>
      <PageHeader title="Positions Dashboard" subtitle={subtitle(figures, old)}><Chips figures={figures} old={old} /></PageHeader>
      {data === null && problem !== null ? (
        <div className={styles.error} role="alert">
          <strong>⚠ Data unavailable</strong>The positions could not be loaded: {problem} Nothing on this page is current.
          {' '}<button type="button" onClick={figures.retry}>Try again</button>
        </div>
      ) : null}
      {data === null && problem === null ? <p className={styles.loading} role="status">Loading positions…</p> : null}
      {data === null ? null : <Body engine={engine} figures={figures} data={data} old={old} />}
    </>
  )
}

/** Manage open single-leg exposure: every position with its working orders, protection, shield and the exits you can give it. */
export function PositionsPage() {
  const [engine] = useState(() => positionsEngine())
  return (
    <div className={styles.page}>
      {engine === null ? (
        <>
          <PageHeader title="Positions Dashboard" />
          <div className={styles.body}><NeedsApp title="Open positions" /></div>
        </>
      ) : <Live engine={engine} />}
    </div>
  )
}
