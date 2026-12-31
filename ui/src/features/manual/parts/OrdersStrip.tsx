import type { Order } from '@/contract/types'
import { useCommandLock } from '@/shared/locks'
import { orderStatus } from '@/shared/orderStatus'
import { Panel } from '@/shared/Panel'
import { canCancel, isRefused, noModify, orderNotes } from '@/shared/positions/orders'
import type { Action } from '@/shared/positions/plan'
import { contractName, orderKind, placedBy, price } from '@/shared/positions/words'
import { TradeLink } from '@/shared/TradeLink'
import styles from './Strip.module.css'

interface OrdersProps { readonly symbol: string; readonly orders: readonly Order[] | null; readonly pending: (subject: string) => boolean; readonly onAsk: (a: Action) => void }

function Row({ o, pending, onAsk }: { o: Order } & Pick<OrdersProps, 'pending' | 'onAsk'>) {
  const lock = useCommandLock()
  const status = orderStatus(o.state, Number(o.filled_qty), Number(o.qty))
  const busy = pending(o.trade_id)
  const refusedWhy = orderNotes(o).join(' ')
  return (
    <tr>
      <td><TradeLink id={o.trade_id} /></td><td>{contractName({ contract: o.contract, other_contract: null })}</td><td data-side={o.side}>{o.side} <small>{orderKind(o)}{o.role === 'ENTRY' ? ` · ${placedBy(o)}` : ''}</small></td>
      <td>{Number(o.filled_qty) > 0 ? `${o.filled_qty}/${o.qty}` : o.qty}</td><td>{price(o.limit_px)}</td>
      <td><span className={styles.status} data-tone={status.tone} title={refusedWhy === '' ? status.detail : refusedWhy}>{status.label}</span></td>
      <td className={styles.actions}>
        {isRefused(o) ? <span>{refusedWhy}</span> : (
          <>
            <button type="button" {...lock(busy || noModify(o) !== null, noModify(o) ?? undefined)} aria-label={`Change order on ${o.trade_id}`} onClick={() => { onAsk({ kind: 'modify', order: o.order_id }) }}>Change</button>
            <button type="button" {...lock(busy || !canCancel(o), canCancel(o) ? undefined : 'This order cannot be cancelled now.')} aria-label={`Cancel order on ${o.trade_id}`} onClick={() => { onAsk({ kind: 'cancel', order: o.order_id }) }}>Cancel</button>
          </>
        )}
      </td>
    </tr>
  )
}

/** The working orders of the instrument on screen, with the refused ones and their reason (REQ-UI-048). */
export function OrdersStrip({ symbol, orders, pending, onAsk }: OrdersProps) {
  return (
    <Panel title={`Working orders · ${symbol} (${orders === null ? '—' : String(orders.length)})`}>
      {orders === null ? <p className={styles.empty}>The working orders are not known.</p> : null}
      {orders?.length === 0 ? <p className={styles.empty}>No working orders on {symbol}.</p> : null}
      {orders !== null && orders.length > 0 ? (
        <div className={styles.scroll}>
          <table className={styles.table} aria-label={`Working orders on ${symbol}`}>
            <thead><tr><th>Trade</th><th>Contract</th><th>Side</th><th>Qty</th><th>Limit</th><th>Status</th><th><span className={styles.sr}>Actions</span></th></tr></thead>
            <tbody>{orders.map((o) => <Row key={o.order_id} o={o} pending={pending} onAsk={onAsk} />)}</tbody>
          </table>
        </div>
      ) : null}
    </Panel>
  )
}
