import type { WealthPosting } from '@/data/wealth'
import { etDateTime } from '@/shared/etTime'
import { TradeLink } from '@/shared/TradeLink'
import { kindText, money } from '../logic/format'
import styles from './Tables.module.css'
/** Every posting that moved this plan, newest first. A trade's posting links to the trade. */
export function Journal({ rows, currency }: { rows: readonly WealthPosting[]; currency: string }) {
  if (rows.length === 0) return <p className={styles.empty}>No postings yet.</p>
  return (
    <div className={styles.scroll} tabIndex={0} role="region" aria-label="Wealth journal">
      <table className={styles.table}>
        <thead><tr><th>Time</th><th>Stage</th><th>Kind</th><th>Structure</th><th>Amount</th><th>Trade</th><th>Note</th></tr></thead>
        <tbody>
          {rows.map((p) => (
            <tr key={p.posting_id}>
              <td>{etDateTime(p.ts)}</td><th scope="row">S{p.stage}</th><td>{kindText(p.kind)}</td>
              <td>{p.structure === null ? '—' : p.structure === 'SINGLE' ? 'Single leg' : 'Spread'}</td>
              <td data-sign={p.amount > 0 ? 'up' : p.amount < 0 ? 'down' : 'even'}>{money(p.amount, currency, { sign: true })}</td>
              <td>{p.trade_id === null ? '—' : <TradeLink id={p.trade_id} />}</td><td className={styles.note}>{p.note}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  )
}
