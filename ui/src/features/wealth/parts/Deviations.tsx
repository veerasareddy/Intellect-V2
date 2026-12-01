import type { Deviation } from '@/data/wealth'
import { etDateTime } from '@/shared/etTime'
import { TradeLink } from '@/shared/TradeLink'
import { deviationText, money } from '../logic/format'
import styles from './Tables.module.css'
const qty = (n: number | null): string => (n === null ? '—' : String(n))
/** Every time what was executed differed from what the plan specified (REQ-WM-012), planned and executed side by side. */
export function Deviations({ rows }: { rows: readonly Deviation[] }) {
  if (rows.length === 0) return <p className={styles.empty}>No plan deviations. Every entry so far was executed as the plan specified.</p>
  return (
    <div className={styles.scroll} tabIndex={0} role="region" aria-label="Plan deviations">
      <table className={styles.table}>
        <thead><tr><th>Time</th><th>Deviation</th><th>Trade</th><th>Planned qty</th><th>Executed qty</th><th>Planned $</th><th>Executed $</th><th>Why</th></tr></thead>
        <tbody>
          {rows.map((d) => (
            <tr key={d.id}>
              <td>{etDateTime(d.ts)}</td><th scope="row">{deviationText(d.kind)}</th><td>{d.trade_id === null ? '—' : <TradeLink id={d.trade_id} />}</td>
              <td>{qty(d.planned_qty)}</td><td>{d.executed_qty}</td>
              <td>{money(d.planned_dollars, d.currency)}</td><td>{money(d.executed_dollars, d.currency)}</td><td className={styles.note}>{d.reason}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  )
}
