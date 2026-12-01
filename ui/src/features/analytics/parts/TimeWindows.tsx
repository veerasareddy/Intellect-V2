import type { Analytics } from '@/data/analytics'
import { Panel } from '@/shared/Panel'
import { isThin, money, percent } from '../logic/format'
import styles from './Tables.module.css'
const tone = (v: number | null): 'good' | 'bad' | 'muted' => (v === null || v === 0 ? 'muted' : v > 0 ? 'good' : 'bad')
/** Win rate and expectancy for each half-hour of entry, in the clock of the instrument's own market. */
export function TimeWindows({ data }: { data: Analytics }) {
  return (
    <Panel title="Entry time window">
      <p className={styles.caption}>Informs: <strong>which hours to trade</strong>. Each table is in its market's own time zone.</p>
      {data.windows.length === 0 ? <p className={styles.empty}>No counted trades yet.</p> : data.windows.map((w) => (
        <div key={w.zone} className={styles.scroll}>
          <table className={styles.table}>
            <caption className={styles.caption}>Market time: {w.zone}</caption>
            <thead><tr><th>Half-hour from</th><th>Trades</th><th>Win rate</th><th>Expectancy</th></tr></thead>
            <tbody>{w.rows.map((r) => <tr key={r.bucket}><th scope="row">{r.bucket}</th><td>{r.trades}</td><td>{percent(r.win_rate, 0)}{isThin(r.trades) ? <abbr className={styles.thin} title="Fewer than 5 trades: this figure is noisy">*</abbr> : null}</td><td data-tone={tone(r.expectancy)}>{money(r.expectancy, data.currency, { sign: true })}</td></tr>)}</tbody>
          </table>
        </div>
      ))}
    </Panel>
  )
}
