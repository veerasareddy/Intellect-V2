import { Fragment, useEffect, useState } from 'react'
import type { WorkingSpreadOrder } from '@/data/spreads'
import { formatMoney } from '@/shared/money'
import { TradeLink } from '@/shared/TradeLink'
import { LiveLegs } from '../cards/LiveLegs'
import { awayText, stepPrice, toMicro } from '../logic/price'
import table from '../records/Table.module.css'
import { InlinePrice } from './InlinePrice'
import styles from './WorkingOrders.module.css'
interface Props {
  readonly rows: readonly WorkingSpreadOrder[]
  readonly busy: boolean
  readonly problemFor: (key: string) => string | null
  readonly onApply: (o: WorkingSpreadOrder, net: string) => void
  readonly onCancel: (o: WorkingSpreadOrder) => void
}
const COLUMNS = ['#', 'Order', 'Your price', 'Market now (click to use)', 'Waiting', ''] as const
const waited = (s: number): string => (s < 90 ? `${String(s)}s` : `${String(Math.round(s / 60))}m`)
const fixed = (n: number, tick: number): string => stepPrice(String(n), tick, 0, n)
interface RowProps { readonly o: WorkingSpreadOrder; readonly busy: boolean; readonly problem: string | null; readonly onApply: Props['onApply']; readonly onCancel: Props['onCancel'] }
/** One working order on one line: its price is a control right in the row. Change it and press Apply, or cancel. The legs open under the row. */
function Row({ o, busy, problem, onApply, onCancel }: RowProps) {
  const [text, setText] = useState(fixed(o.net, o.tick))
  const [legs, setLegs] = useState(false)
  useEffect(() => { setText(fixed(o.net, o.tick)) }, [o.net, o.tick])
  const typed = toMicro(text)
  const dirty = typed !== null && typed !== toMicro(String(o.net))
  const credit = o.side === 'SELL'
  return (
    <Fragment>
      <tr className={styles.row}>
        <td><TradeLink id={o.trade_id} />{o.book === 'DRY' ? <span className={table.tag} title="Dry run: not sent to a broker">🧪 DRY</span> : null}</td>
        <td>
          <span className={styles.what}><strong>{o.role === 'ENTRY' ? 'Open' : 'Close'} {o.structure_label.toLowerCase()} ×{o.qty}</strong><span className={table.sym}>{o.symbol}</span></span>
          <button type="button" className={styles.legsToggle} aria-expanded={legs} onClick={() => { setLegs(!legs) }}><span className={table.legs}>{o.leg_text}</span> {legs ? '▴' : '▾'}</button>
        </td>
        <td>
          <InlinePrice label={`Net price of ${o.trade_id} in ${o.currency}`} text={text} tick={o.tick} fallback={o.market_net} onText={setText} />
          <span className={styles.side}>{credit ? 'credit' : 'debit'} · {typed === null ? 'type a price' : awayText(typed / 1_000_000, o.market_net, o.currency)}</span>
          {problem ? <span className={styles.problem} role="alert">{problem}</span> : null}
        </td>
        <td>
          <span className={styles.chips}>
            <button type="button" className={styles.chip} onClick={() => { setText(fixed(o.market_net, o.tick)) }} aria-label={`Use the mid price of ${o.trade_id}`}>Mid {formatMoney(o.market_net, o.currency)}</button>
            <button type="button" className={styles.chip} onClick={() => { setText(fixed(o.natural_net, o.tick)) }} aria-label={`Use the natural price of ${o.trade_id}`}>Natural {formatMoney(o.natural_net, o.currency)}</button>
          </span>
        </td>
        <td className={table.muted} title={o.state.toLowerCase().replace(/_/g, ' ')}>{waited(o.age_s)}</td>
        <td>
          <span className={table.actions}>
            <button type="button" className={styles.apply} disabled={busy || !dirty} onClick={() => { onApply(o, text.trim()) }} aria-label={`Apply the new price to ${o.trade_id}`}>Apply</button>
            <button type="button" className={table.close} disabled={busy} onClick={() => { onCancel(o) }} aria-label={`Cancel the order for ${o.trade_id}`}>Cancel</button>
          </span>
        </td>
      </tr>
      {legs ? <tr className={table.detail}><td colSpan={COLUMNS.length}><div className={styles.legs}><LiveLegs legs={o.legs} currency={o.currency} name={o.trade_id} position={false} /></div></td></tr> : null}
    </Fragment>
  )
}
/** Combo orders the broker has not finished, one line each, with the price control in the row. */
export function WorkingOrders({ rows, busy, problemFor, onApply, onCancel }: Props) {
  if (rows.length === 0) return <p className={table.empty}>No working orders. An order that does not fill at once waits here, and you change its price on its own line.</p>
  return (
    <div className={table.wrap}>
      <table className={table.table} aria-label="Working spread orders">
        <thead><tr>{COLUMNS.map((c, i) => <th key={`${c}${String(i)}`} scope="col">{c}</th>)}</tr></thead>
        <tbody>{rows.map((o) => <Row key={o.order_id} o={o} busy={busy} problem={problemFor(o.order_id)} onApply={onApply} onCancel={onCancel} />)}</tbody>
      </table>
    </div>
  )
}
