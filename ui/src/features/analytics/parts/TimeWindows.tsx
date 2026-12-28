import type { Statistics } from '@/contract/types'
import { amountSign, amountText, toneOfSign, winText } from '@/shared/figures'
import { Panel } from '@/shared/Panel'
import { isThin, zoneWord } from '../logic/format'
import styles from './Tables.module.css'

/** Win rate and expectancy for each half-hour of entry, in the clock of the instrument's own market. */
export function TimeWindows({ data }: { data: Statistics }) {
  return (
    <Panel title="Entry time window">
      <p className={styles.caption}>Informs: <strong>which hours to trade</strong>. Each table names its time zone.</p>
      {data.entry_times.length === 0 ? <p className={styles.empty}>No counted trades yet.</p> : data.entry_times.map((w) => (
        <div key={w.time_zone} className={styles.scroll} tabIndex={0} role="region" aria-label={`Entry time table, ${zoneWord(w.time_zone)}`}>
          <table className={styles.table}>
            <caption className={styles.caption}>Entry time, {zoneWord(w.time_zone)}</caption>
            <thead><tr><th>Half-hour from</th><th>Trades</th><th>Win rate</th><th>Expectancy</th></tr></thead>
            <tbody>{w.half_hours.map((r) => <tr key={r.from}><th scope="row">{r.from}</th><td>{r.trades}</td><td>{winText(r.win_pct)}{isThin(r.trades) ? <abbr className={styles.thin} title="Fewer than 5 trades: this figure is noisy">*</abbr> : null}</td><td data-tone={toneOfSign(amountSign(r.expectancy))}>{amountText(r.expectancy)}</td></tr>)}</tbody>
          </table>
        </div>
      ))}
    </Panel>
  )
}
