import type { WorkingOrder } from '@/data/positions'
import { useCommandLock } from '@/shared/locks'
import { formatMoney } from '@/shared/money'
import { orderStatus } from '@/shared/orderStatus'
import { Panel } from '@/shared/Panel'
import { TradeLink } from '@/shared/TradeLink'
import type { StripAction } from '../logic/stripText'
import styles from './Strip.module.css'
const px = (v: number | null, currency: string): string => (v === null ? '—' : formatMoney(v, currency))
/** The working orders of the instrument on screen. An order that is not working any more is not listed. */
export function OrdersStrip({ symbol, orders, busy, onAsk }: { symbol: string; orders: readonly WorkingOrder[]; busy: boolean; onAsk: (a: StripAction) => void }) {
  const lock = useCommandLock()
  return (
    <Panel title={`Working orders · ${symbol} (${String(orders.length)})`}>
      {orders.length === 0 ? <p className={styles.empty}>No working orders on {symbol}.</p> : (
        <div className={styles.scroll}>
          <table className={styles.table} aria-label={`Working orders on ${symbol}`}>
            <thead><tr><th>Trade</th><th>Contract</th><th>Side</th><th>Qty</th><th>Limit</th><th>Status</th><th><span className={styles.sr}>Actions</span></th></tr></thead>
            <tbody>
              {orders.map((o) => {
                const s = orderStatus(o.state, o.filled_qty, o.qty)
                return (
                  <tr key={o.order_id}>
                    <td><TradeLink id={o.trade_id} /></td><td>{o.contract}</td><td data-side={o.side}>{o.side} <small>{o.role === 'PROTECT' ? 'target' : 'entry'}</small></td>
                    <td>{o.filled_qty > 0 ? `${String(o.filled_qty)}/${String(o.qty)}` : o.qty}</td><td title={`bid ${px(o.bid, o.currency)} / ask ${px(o.ask, o.currency)}`}>{px(o.limit_px, o.currency)}</td>
                    <td><span className={styles.status} data-tone={s.tone} title={s.detail}>{s.label}</span></td>
                    <td className={styles.actions}>
                      <button type="button" {...lock(busy)} aria-label={`Change order on ${o.trade_id}`} onClick={() => { onAsk({ kind: 'modify', order: o }) }}>Change</button>
                      <button type="button" {...lock(busy)} aria-label={`Cancel order on ${o.trade_id}`}onClick={() => { onAsk({ kind: 'cancel', order: o }) }}>Cancel</button>
                    </td>
                  </tr>
                )
              })}
            </tbody>
          </table>
        </div>
      )}
    </Panel>
  )
}
