import { useState } from 'react'
import type { OpenSpread, SpreadRange, Spreads } from '@/data/spreads'
import { Chip } from '@/shared/Chip'
import { CommandBanner } from '@/shared/CommandBanner'
import { ConfirmDialog } from '@/shared/ConfirmDialog'
import { Drawer } from '@/shared/Drawer'
import { etClock } from '@/shared/etTime'
import { PageHeader } from '@/shared/PageHeader'
import { Panel } from '@/shared/Panel'
import { OpenTable } from './cards/OpenTable'
import { money, signed } from './logic/format'
import { WorkingOrders } from './orders/WorkingOrders'
import { BookRisk } from './parts/BookRisk'
import { Cards } from './parts/Cards'
import { Today } from './parts/Today'
import { AccountPanel } from './records/AccountPanel'
import { HistoryPanel } from './records/HistoryPanel'
import { RangeBar } from './records/RangeBar'
import { StatsTables } from './records/StatsTables'
import recordStyles from './records/Records.module.css'
import { Ticket } from './ticket/Ticket'
import { useSpreadActions } from './useSpreadActions'
import { useSpreads } from './useSpreads'
import styles from './SpreadsPage.module.css'
const envLabel = (environment: string): string => (environment.toLowerCase().startsWith('live') ? 'LIVE' : 'PAPER')
const RANGE_TEXT: Readonly<Record<string, string>> = { today: 'today', '7d': 'in the last 7 days', '30d': 'in the last 30 days', all: 'so far' }
const rangeText = (r: SpreadRange): string => (r.range === 'custom' ? `from ${r.from ?? 'the start'} to ${r.to ?? 'today'}` : (RANGE_TEXT[r.range] ?? ''))
/** Closed spreads and the account across the whole width, below the live part of the page: the history to narrow and export, and the account figures beside it. */
function Records({ s, range, onRange }: { s: Spreads; range: SpreadRange; onRange: (r: SpreadRange) => void }) {
  return (
    <section aria-label="Closed spreads and account">
      <RangeBar range={range} onChange={onRange} />
      <div className={recordStyles.grid}>
        <HistoryPanel rows={s.history} rangeText={rangeText(range)} />
        <AccountPanel s={s} />
      </div>
      <details className={recordStyles.more}>
        <summary>Detail by structure and how they closed, and what was counted</summary>
        <StatsTables stats={s.stats} currency={s.kpis.currency} />
      </details>
    </section>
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
interface BodyProps { readonly s: Spreads; readonly stale: boolean; readonly reload: () => void; readonly range: SpreadRange; readonly onRange: (r: SpreadRange) => void; readonly ticketOpen: boolean; readonly onTicket: (open: boolean) => void }
function Body({ s, stale, reload, range, onRange, ticketOpen, onTicket }: BodyProps) {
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
      <Cards s={s} />
      <Today s={s} />
      <Panel title="Working orders" headerRight={<span>{s.working.length}</span>}>
        <WorkingOrders rows={s.working} busy={actions.busy} problemFor={actions.problemFor} onApply={(o, net) => { void actions.changePrice(o.order_id, o.trade_id, net) }} onCancel={(o) => { void actions.cancelOrder(o.order_id, o.trade_id) }} />
      </Panel>
      <Panel title="Open spreads" headerRight={<span>{s.open.length === 0 ? '' : 'Manage shows the legs, the exit rules and the ways to close · '}{s.open.length}</span>}><BookRisk s={s} /><OpenTable rows={s.open} actions={card} /></Panel>
      <Drawer open={ticketOpen} title="Quick spread" onClose={() => { onTicket(false) }}>
        <div className={styles.ticketHost}><Ticket setup={s.setup} realMoney={s.real_money} onPlaced={(id) => { setPlaced(id ?? 'order'); onTicket(false); reload() }} /></div>
      </Drawer>
      <Records s={s} range={range} onRange={onRange} />
      <CloseNow spread={target} busy={actions.busy} onCancel={() => { setClosing(null) }} onConfirm={() => { if (target) void actions.closeNow(target.trade_id).then(() => { setClosing(null) }) }} />
    </div>
  )
}
function Header({ data, stale, onQuick }: { data: Spreads | null; stale: boolean; onQuick: () => void }) {
  return (
    <PageHeader title="Spreads Command Center" environment={data ? envLabel(data.environment) : undefined} subtitle={data ? `Updated ${etClock(data.generated_at)} · Multi-leg positions` : 'Connecting…'}>
      {data ? <Chip tone={stale ? 'warn' : 'live'}>{stale ? 'Spreads STALE' : 'Spreads LIVE'}</Chip> : null}
      {data ? <button type="button" className={styles.quick} onClick={onQuick}>⚡ Quick spread</button> : null}
    </PageHeader>
  )
}
/** The Spreads Command Center, laid out as V1's was: the numbers to read first, working orders, open spreads, then the closed ones with the account beside them. The ticket opens from Quick spread (D-39). */
export function SpreadsPage() {
  const [range, setRange] = useState<SpreadRange>({ range: 'all' })
  const [ticketOpen, setTicketOpen] = useState(false)
  const { feed, reload } = useSpreads(range)
  const ready = feed.state === 'ready' ? feed : null
  return (
    <div className={styles.page}>
      <Header data={ready?.value ?? null} stale={ready?.stale ?? false} onQuick={() => { setTicketOpen(true) }} />
      {feed.state === 'failed' ? <div className={styles.error} role="alert"><strong>⚠ Data unavailable</strong>The spreads could not be loaded. The page tries again every second. Nothing on this screen is a guess.</div> : null}
      {feed.state === 'loading' ? <p className={styles.loading} role="status">Loading spreads…</p> : null}
      {ready ? <Body s={ready.value} stale={ready.stale} reload={reload} range={range} onRange={setRange} ticketOpen={ticketOpen} onTicket={setTicketOpen} /> : null}
    </div>
  )
}
