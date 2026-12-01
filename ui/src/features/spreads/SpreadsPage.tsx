import { useState } from 'react'
import type { OpenSpread, Spreads } from '@/data/spreads'
import { Chip } from '@/shared/Chip'
import { CommandBanner } from '@/shared/CommandBanner'
import { ConfirmDialog } from '@/shared/ConfirmDialog'
import { etClock } from '@/shared/etTime'
import { PageHeader } from '@/shared/PageHeader'
import { Panel } from '@/shared/Panel'
import { Tabs } from '@/shared/Tabs'
import { OpenTable } from './cards/OpenTable'
import { money, signed } from './logic/format'
import { WorkingOrders } from './orders/WorkingOrders'
import { Kpis } from './parts/Kpis'
import { HistoryTable } from './records/HistoryTable'
import { StatsTables } from './records/StatsTables'
import { Ticket } from './ticket/Ticket'
import { useSpreadActions } from './useSpreadActions'
import { useSpreads } from './useSpreads'
import styles from './SpreadsPage.module.css'
type Section = 'history' | 'stats'
const envLabel = (environment: string): string => (environment.toLowerCase().startsWith('live') ? 'LIVE' : 'PAPER')
function Records({ s }: { s: Spreads }) {
  const [section, setSection] = useState<Section>('history')
  const tabs: { key: Section; label: string }[] = [{ key: 'history', label: `Trade history (${String(s.history.length)})` }, { key: 'stats', label: 'Statistics' }]
  return (
    <Panel title="Closed spreads">
      <Tabs label="Spread records" tabs={tabs} current={section} onChange={setSection} />
      <div className={styles.records}>
        {section === 'history' ? <HistoryTable rows={s.history} /> : <StatsTables stats={s.stats} currency={s.kpis.currency} />}
      </div>
    </Panel>
  )
}
function CloseNow({ spread, busy, onConfirm, onCancel }: { spread: OpenSpread | null; busy: boolean; onConfirm: () => void; onCancel: () => void }) {
  return (
    <ConfirmDialog
      open={spread !== null} danger title={spread ? `Close ${spread.trade_id} now?` : ''} confirmLabel={busy ? 'Closing…' : 'Close spread'}
      message={spread ? `All ${String(spread.legs.length)} legs close together at the current net price, ${money(spread.current_net, spread.currency)}. Its result now is ${signed(spread.pnl, spread.currency)}. The engine refuses the close if the price is outside the spread's width.` : ''}
      onConfirm={onConfirm} onCancel={onCancel}
    />
  )
}
function Body({ s, stale, reload }: { s: Spreads; stale: boolean; reload: () => void }) {
  const actions = useSpreadActions(reload)
  const [placed, setPlaced] = useState<string | null>(null)
  const [closing, setClosing] = useState<string | null>(null)
  const target = s.open.find((o) => o.trade_id === closing) ?? null
  const banner = actions.banner ?? (placed ? { kind: 'ok' as const, text: `Spread ${placed} accepted by the engine. It is in Working orders until the broker fills it, then in Open spreads.` } : null)
  const card = { busy: actions.busy, problemFor: actions.problemFor, saveExits: (id: string, tp: number, sl: number) => { void actions.saveExits(id, tp, sl) }, closeAt: (id: string, net: string) => { void actions.closeAt(id, net) }, closeNow: (o: OpenSpread) => { setClosing(o.trade_id) } }
  return (
    <div className={styles.body}>
      <CommandBanner banner={banner} onClose={() => { actions.clearBanner(); setPlaced(null) }} />
      {stale ? <p className={styles.stale} role="status">Showing the last figures received. The latest update failed, so prices and results may have moved.</p> : null}
      <Kpis s={s} />
      <div className={styles.layout}>
        <div className={styles.main}>
          <Panel title="Working orders" headerRight={<span>{s.working.length}</span>}>
            <WorkingOrders rows={s.working} busy={actions.busy} problemFor={actions.problemFor} onApply={(o, net) => { void actions.changePrice(o.order_id, o.trade_id, net) }} onCancel={(o) => { void actions.cancelOrder(o.order_id, o.trade_id) }} />
          </Panel>
          <Panel title="Open spreads" headerRight={<span>{s.open.length === 0 ? '' : 'Manage ▾ opens the legs, the exit rules and the close controls · '}{s.open.length}</span>}><OpenTable rows={s.open} actions={card} /></Panel>
          <Records s={s} />
        </div>
        <Ticket setup={s.setup} realMoney={s.real_money} onPlaced={(id) => { setPlaced(id ?? 'order'); reload() }} />
      </div>
      <CloseNow spread={target} busy={actions.busy} onCancel={() => { setClosing(null) }} onConfirm={() => { if (target) void actions.closeNow(target.trade_id).then(() => { setClosing(null) }) }} />
    </div>
  )
}
function Header({ data, stale }: { data: Spreads | null; stale: boolean }) {
  return (
    <PageHeader title="Spreads Command Center" environment={data ? envLabel(data.environment) : undefined} subtitle={data ? `Updated ${etClock(data.generated_at)} · Multi-leg positions` : 'Connecting…'}>
      {data ? <Chip tone={stale ? 'warn' : 'live'}>{stale ? 'Spreads STALE' : 'Spreads LIVE'}</Chip> : null}
    </PageHeader>
  )
}
/** The Spreads Command Center: the ticket to place a spread, working orders and open spreads you can change on their cards, and the closed ones. */
export function SpreadsPage() {
  const { feed, reload } = useSpreads()
  const ready = feed.state === 'ready' ? feed : null
  return (
    <div className={styles.page}>
      <Header data={ready?.value ?? null} stale={ready?.stale ?? false} />
      {feed.state === 'failed' ? <div className={styles.error} role="alert"><strong>⚠ Data unavailable</strong>The spreads could not be loaded. The page tries again every second. Nothing on this screen is a guess.</div> : null}
      {feed.state === 'loading' ? <p className={styles.loading} role="status">Loading spreads…</p> : null}
      {ready ? <Body s={ready.value} stale={ready.stale} reload={reload} /> : null}
    </div>
  )
}
