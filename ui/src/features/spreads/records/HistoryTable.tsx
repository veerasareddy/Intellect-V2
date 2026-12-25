import type { SpreadHistoryRow } from '@/data/spreads'
import { formatHold } from '@/shared/duration'
import { etDateTime } from '@/shared/etTime'
import { PnlPill } from '@/shared/PnlPill'
import { TradeLink } from '@/shared/TradeLink'
import { Bias } from '../cards/Bias'
import { closeReason, money, netText, percent, signed } from '../logic/format'
import { isBooked, legText } from '../logic/history'
import styles from './Table.module.css'
const COLUMNS = ['#', 'Closed', 'Spread', 'Legs · fill in → out', 'Entry → close', 'Net P/L', 'Risk · kept', 'Exit'] as const
const NUMERIC = new Set<string>(['Entry → close', 'Net P/L', 'Risk · kept'])
function Row({ h }: { h: SpreadHistoryRow }) {
  return (
    <tr data-booked={isBooked(h)}>
      <td>
        <TradeLink id={h.trade_id} />
        {h.book === 'DRY' ? <span className={styles.tag} title="Dry run: not sent to a broker, and not counted in the statistics">🧪 DRY</span> : null}
        {h.receipt_status === 'PROVISIONAL' ? <span className={styles.tag} title="The receipt is not final yet: fees can still change the result">PROVISIONAL</span> : null}
      </td>
      <td>{etDateTime(h.closed_at, { zone: false })}<span className={styles.sub}>ET · held {formatHold(h.held_s)}</span></td>
      <td><span className={styles.sym}>{h.symbol}</span> <Bias bias={h.direction} /><span className={styles.sub}>{h.structure_label} ×{h.qty} · <span className={styles.broker}>{h.venue}</span></span></td>
      <td><span className={styles.legList}>{h.legs.map((l) => <span key={l.label} data-side={l.side}>{legText(l)}</span>)}</span></td>
      <td data-num="true">{netText(h.entry_net, h.credit, h.currency)}<span className={styles.sub}>→ {money(h.close_net, h.currency)}</span></td>
      <td data-num="true"><PnlPill pnl={h.net} text={signed(h.net, h.currency)} /><span className={styles.sub}>{percent(h.return_pct, { sign: true })} on risk</span></td>
      <td data-num="true">{money(h.risk, h.currency)}<span className={styles.sub}>{percent(h.credit_captured_pct)} kept</span></td>
      <td>{closeReason(h.exit_reason)}</td>
    </tr>
  )
}
/** Closed spreads from their receipts, newest first: when, what, each leg's fills in and out, the price in and out, the result, the risk it was against, and how it ended. */
export function HistoryTable({ rows, empty }: { rows: readonly SpreadHistoryRow[]; empty: string }) {
  if (rows.length === 0) return <p className={styles.empty}><strong>No closed spreads</strong>{empty}</p>
  return (
    <div className={styles.wrap}>
      <table className={styles.table} aria-label="Closed spreads">
        <thead><tr>{COLUMNS.map((c) => <th key={c} scope="col" data-num={NUMERIC.has(c)}>{c}</th>)}</tr></thead>
        <tbody>{rows.map((h) => <Row key={`${h.trade_id}:${h.receipt_status}`} h={h} />)}</tbody>
      </table>
    </div>
  )
}
