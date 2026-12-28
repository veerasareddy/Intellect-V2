import { Bar } from '@/shared/Bar'
import { PnlPill } from '@/shared/PnlPill'
import { percent, signed } from '../logic/format'
import styles from './Account.module.css'
interface SplitRow { readonly label: string; readonly trades: number; readonly win_rate: number | null; readonly net: number }
/** Where the result came from: one line per group with its trades, its win rate and a bar for its net result, sized against the largest group. */
export function Splits({ title, rows, currency }: { title: string; rows: readonly SplitRow[]; currency: string | null }) {
  if (rows.length === 0) return null
  const most = Math.max(...rows.map((r) => Math.abs(r.net)), 1)
  return (
    <section className={styles.split} aria-label={title}>
      <h4>{title}</h4>
      {rows.map((r) => (
        <div key={r.label} className={styles.splitRow}>
          <span className={styles.splitName}>{r.label} <small>{r.trades}{r.win_rate === null ? '' : ` · ${percent(r.win_rate)}`}</small></span>
          <Bar pct={(Math.abs(r.net) / most) * 100} tone={r.net >= 0 ? 'good' : 'bad'} />
          <span className={styles.splitNet}>{currency === null ? '—' : <PnlPill pnl={r.net} text={signed(r.net, currency)} />}</span>
        </div>
      ))}
    </section>
  )
}
