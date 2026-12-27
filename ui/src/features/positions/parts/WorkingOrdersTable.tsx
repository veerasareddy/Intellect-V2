import type { WorkingOrder } from '@/data/positions'
import { useCommandLock } from '@/shared/locks'
import { formatMoney } from '@/shared/money'
import { TradeLink } from '@/shared/TradeLink'
import { orderStatus } from '@/shared/orderStatus'
import styles from './WorkingOrdersTable.module.css'
const HEAD = ['Trade', 'Contract', 'Action', 'Type', 'Qty', 'Entry', 'Limit', 'Target', 'Bid', 'Ask', 'Status', 'Route', 'Change'] as const
const KIND: Readonly<Record<WorkingOrder['role'], string>> = { ENTRY: 'entry', PROTECT: 'target', EXIT: 'exit', LEG: 'leg' }
const money = (n: number | null, currency: string): string => (n === null ? '—' : formatMoney(n, currency))
interface WorkingOrdersTableProps {
  readonly orders: readonly WorkingOrder[]
  readonly busy: boolean
  readonly onModify: (order: WorkingOrder) => void
  readonly onCancel: (order: WorkingOrder) => void
  readonly onCancelAll: () => void
}
function OrderRow({ o, busy, onModify, onCancel }: { o: WorkingOrder } & Pick<WorkingOrdersTableProps, 'busy' | 'onModify' | 'onCancel'>) {
  const status = orderStatus(o.state, o.filled_qty, o.qty)
  const lock = useCommandLock()
  return (
    <tr className={styles.row}>
      <td><TradeLink id={o.trade_id} />{o.has_position ? null : <div className={styles.note}>no position yet</div>}</td>
      <td className={styles.contract}>{o.contract}</td>
      <td className={styles.action} data-side={o.side}>{o.side}<span className={styles.kind}>{KIND[o.role]}</span></td>
      <td>{o.type}</td>
      <td className={styles.num}>×{o.qty}</td>
      <td className={styles.num}>{money(o.entry_px, o.currency)}</td>
      <td className={styles.num}><span className={styles.gold}>{o.type === 'MKT' ? 'MKT' : money(o.limit_px, o.currency)}</span></td>
      <td className={styles.num}>{o.target_pct === null ? '—' : <span className={styles.up}>{o.target_pct > 0 ? '+' : ''}{o.target_pct.toFixed(1)}%</span>}</td>
      <td className={styles.num}>{money(o.bid, o.currency)}</td>
      <td className={styles.num}>{money(o.ask, o.currency)}</td>
      <td><span className={styles.status} data-tone={status.tone} title={status.detail}>{status.label}</span></td>
      <td className={styles.route} data-live={o.route.environment.toLowerCase().startsWith('live')}>{o.route.venue} {o.route.account}</td>
      <td className={styles.actions}>
        <button type="button" {...lock(busy || o.type === 'MKT', o.type === 'MKT' ? 'A market order has no price to change.' : undefined)} onClick={() => { onModify(o) }}>Modify</button>
        <button type="button" data-danger="true" {...lock(busy)}onClick={() => { onCancel(o) }}>Cancel</button>
      </td>
    </tr>
  )
}
/** Every working single-leg order, including an entry that has not filled and so has no position yet. */
export function WorkingOrdersTable({ orders, busy, onModify, onCancel, onCancelAll }: WorkingOrdersTableProps) {
  const lock = useCommandLock()
  return (
    <section className={styles.panel} aria-label="Working orders">
      <header className={styles.head}>
        <h2 className={styles.title}>Working orders <span>{orders.length}</span></h2>
        <button type="button" className={styles.cancelAll} {...lock(busy || orders.length === 0, orders.length === 0 ? 'No order is working.' : undefined)} onClick={onCancelAll}>✕ Cancel all</button>
      </header>
      {orders.length === 0 ? <p className={styles.empty}>No working orders.</p> : (
        <div className={styles.wrap}>
          <table className={styles.table}>
            <thead><tr>{HEAD.map((h) => <th key={h} scope="col">{h}</th>)}</tr></thead>
            <tbody>{orders.map((o) => <OrderRow key={o.order_id} o={o} busy={busy} onModify={onModify} onCancel={onCancel} />)}</tbody>
          </table>
        </div>
      )}
    </section>
  )
}
