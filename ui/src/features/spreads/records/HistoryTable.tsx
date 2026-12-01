import type { SpreadHistoryRow } from '@/data/spreads'
import { formatHold } from '@/shared/duration'
import { etDateTime } from '@/shared/etTime'
import { PnlPill } from '@/shared/PnlPill'
import { TradeLink } from '@/shared/TradeLink'
import { closeReason, money, netText, percent, signed } from '../logic/format'
import styles from './Table.module.css'
const COLUMNS = ['#', 'Spread', 'Entry', 'Close', 'Net P/L', 'Credit kept', 'Closed'] as const
const NUMERIC = new Set<string>(['Entry', 'Close', 'Net P/L', 'Credit kept'])
function Row({ h }: { h: SpreadHistoryRow }) {
  return (
    <tr>
      <td>
        <TradeLink id={h.trade_id} />
        {h.book === 'DRY' ? <span className={styles.tag} title="Dry run: not sent to a broker, and not counted in the statistics">🧪 DRY</span> : null}
        {h.receipt_status === 'PROVISIONAL' ? <span className={styles.tag} title="The receipt is not final yet: fees can still change the result">PROVISIONAL</span> : null}
      </td>
      <td><span className={styles.sym}>{h.symbol}</span> {h.structure_label} ×{h.qty} <span className={styles.broker}>{h.venue}</span></td>
      <td data-num="true">{netText(h.entry_net, h.credit, h.currency)}</td>
      <td data-num="true">{money(h.close_net, h.currency)}</td>
      <td data-num="true"><PnlPill pnl={h.net} text={signed(h.net, h.currency)} /><span className={styles.sub}>{percent(h.return_pct, { sign: true })} return</span></td>
      <td data-num="true">{percent(h.credit_captured_pct)}</td>
      <td><span>{closeReason(h.exit_reason)}</span><span className={styles.sub}>{etDateTime(h.closed_at, { zone: false })} ET · held {formatHold(h.held_s)}</span></td>
    </tr>
  )
}
/** Closed spreads from their receipts, newest first. The close price is worked out from the receipt's gross result. */
export function HistoryTable({ rows }: { rows: readonly SpreadHistoryRow[] }) {
  if (rows.length === 0) return <p className={styles.empty}><strong>No closed spreads yet</strong>A spread appears here when it closes.</p>
  return (
    <div className={styles.wrap}>
      <table className={styles.table} aria-label="Closed spreads">
        <thead><tr>{COLUMNS.map((c) => <th key={c} scope="col" data-num={NUMERIC.has(c)}>{c}</th>)}</tr></thead>
        <tbody>{rows.map((h) => <Row key={`${h.trade_id}:${h.receipt_status}`} h={h} />)}</tbody>
      </table>
    </div>
  )
}
