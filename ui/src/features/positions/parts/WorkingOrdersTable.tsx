import type { Order } from '@/contract/types'
import { etClock } from '@/shared/etTime'
import { useCommandLock } from '@/shared/locks'
import { orderStatus } from '@/shared/orderStatus'
import { TradeLink } from '@/shared/TradeLink'
import { canCancel, isRefused, isWorking, listed, noModify, orderNotes } from '@/shared/positions/orders'
import { contractName, orderKind, percent, placedBy, price, routeText } from '@/shared/positions/words'
import styles from './WorkingOrdersTable.module.css'

const HEAD = ['Trade', 'Contract', 'Action', 'Type', 'Qty', 'Entry', 'Limit', 'Target', 'Bid', 'Ask', 'Status', 'Route', 'Change'] as const

interface Handlers {
  readonly pending: (subject: string) => boolean
  readonly onModify: (order: string) => void
  readonly onCancel: (order: string) => void
  readonly onTrace: (order: string) => void
}

function Actions({ o, pending, onModify, onCancel }: { o: Order } & Omit<Handlers, 'onTrace'>) {
  const lock = useCommandLock()
  const why = noModify(o)
  const busy = pending(o.trade_id)
  if (!isWorking(o)) return null
  return (
    <>
      <button type="button" {...lock(busy || why !== null, why ?? undefined)} onClick={() => { onModify(o.order_id) }}>Modify</button>
      <button type="button" data-danger="true" {...lock(busy || !canCancel(o), canCancel(o) ? undefined : 'A cancel is waiting already.')} onClick={() => { onCancel(o.order_id) }}>Cancel</button>
    </>
  )
}

function Status({ o, onTrace }: { o: Order; onTrace: Handlers['onTrace'] }) {
  const status = orderStatus(o.state, Number(o.filled_qty), Number(o.qty))
  return (
    <button type="button" className={styles.status} data-tone={isRefused(o) ? 'bad' : status.tone} title={`${status.detail} Open the order’s record.`}
      aria-label={`${status.label}: open the record of the order on #${o.trade_id}`} onClick={() => { onTrace(o.order_id) }}>{status.label}</button>
  )
}

function OrderRow({ o, hasPosition, ...handlers }: { o: Order; hasPosition: boolean } & Handlers) {
  const notes = orderNotes(o)
  return (
    <>
      <tr className={styles.row}>
        <td><TradeLink id={o.trade_id} />{hasPosition || o.role !== 'ENTRY' || !isWorking(o) ? null : <div className={styles.note}>no position yet · {placedBy(o)}</div>}</td>
        <td className={styles.contract}>{contractName({ contract: o.contract, other_contract: null })}</td>
        <td className={styles.action} data-side={o.side}>{o.side}<span className={styles.kind}>{orderKind(o)}</span></td>
        <td>{o.limit_px === null ? 'MKT' : 'LMT'}</td>
        <td className={styles.num}>×{o.qty}{o.filled_qty === '0' ? null : <span className={styles.kind}>{o.filled_qty} filled</span>}</td>
        <td className={styles.num}>{price(o.entry_px)}</td>
        <td className={styles.num}><span className={styles.gold}>{o.limit_px === null ? 'MKT' : price(o.limit_px)}</span></td>
        <td className={styles.num}>{o.over_entry_pct === null ? '—' : <span className={styles.up}>{percent(o.over_entry_pct)}</span>}</td>
        <td className={styles.num}>{price(o.quote.bid)}</td>
        <td className={styles.num}>{price(o.quote.ask)}</td>
        <td><Status o={o} onTrace={handlers.onTrace} /><div className={styles.note}>{etClock(o.created)}</div></td>
        <td className={styles.route} data-live={o.route.manual_route === 'ACCOUNT' && o.route.real_money}>{routeText(o.route)}</td>
        <td className={styles.actions}><Actions o={o} {...handlers} /></td>
      </tr>
      {notes.length === 0 ? null : <tr className={styles.why} data-bad={isRefused(o) || o.state === 'UNKNOWN'}><td colSpan={HEAD.length}>{notes.join(' ')}</td></tr>}
    </>
  )
}

interface PanelProps extends Handlers {
  /** null while the engine has not sent the orders: that is not "no orders". */
  readonly orders: readonly Order[] | null
  readonly held: ReadonlySet<string>
  readonly count: string
  readonly onCancelAll: () => void
}

/** Every working single-leg order, also an entry that has not filled and so has no position yet. */
export function WorkingOrdersTable({ orders, held, count, pending, onCancelAll, ...handlers }: PanelProps) {
  const lock = useCommandLock()
  const rows = listed(orders ?? [])
  // Orders that are not known are not "none": they can still all be cancelled.
  const nothing = orders !== null && !rows.some(isWorking)
  return (
    <section className={styles.panel} aria-label="Working orders">
      <header className={styles.head}>
        <h2 className={styles.title}>Working orders <span>{count}</span></h2>
        <button type="button" className={styles.cancelAll} {...lock(pending('cancel-all') || nothing, nothing ? 'No order is working.' : undefined)} onClick={onCancelAll}>✕ Cancel all</button>
      </header>
      {orders === null ? <p className={styles.empty}>The working orders are not known yet.</p> : null}
      {orders !== null && rows.length === 0 ? <p className={styles.empty}>No working orders.</p> : null}
      {rows.length === 0 ? null : (
        <div className={styles.wrap} tabIndex={0} role="group" aria-label="Working orders table">
          <table className={styles.table}>
            <thead><tr>{HEAD.map((h) => <th key={h} scope="col">{h}</th>)}</tr></thead>
            <tbody>{rows.map((o) => <OrderRow key={o.order_id} o={o} hasPosition={held.has(o.trade_id)} pending={pending} {...handlers} />)}</tbody>
          </table>
        </div>
      )}
    </section>
  )
}
