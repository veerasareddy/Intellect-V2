import type { Analytics } from '@/data/analytics'
import { Panel } from '@/shared/Panel'
import { isThin, money, percent } from '../logic/format'
import styles from './Tables.module.css'
const tone = (v: number | null): 'good' | 'bad' | 'muted' => (v === null || v === 0 ? 'muted' : v > 0 ? 'good' : 'bad')
/** Win rate and expectancy by the level of the VIX when the trade was entered. */
export function VixRegime({ data }: { data: Analytics }) {
  const { buckets, without_reading: missing } = data.vix
  return (
    <Panel title="VIX at entry">
      <p className={styles.caption}>Informs: <strong>where to set the VIX gate</strong>.</p>
      <div className={styles.scroll}>
        <table className={styles.table}>
          <thead><tr><th>VIX</th><th>Trades</th><th>Win rate</th><th>Expectancy</th></tr></thead>
          <tbody>{buckets.map((b) => <tr key={b.bucket}><th scope="row">{b.bucket}</th><td>{b.trades}</td><td>{b.trades === 0 ? '—' : percent(b.win_rate, 0)}{b.trades > 0 && isThin(b.trades) ? <abbr className={styles.thin} title="Fewer than 5 trades: this figure is noisy">*</abbr> : null}</td><td data-tone={tone(b.expectancy)}>{money(b.expectancy, data.currency, { sign: true })}</td></tr>)}</tbody>
        </table>
      </div>
      {missing > 0 ? <p className={styles.note}>{missing} {missing === 1 ? 'trade has' : 'trades have'} no VIX reading and {missing === 1 ? 'is' : 'are'} not in any row.</p> : null}
    </Panel>
  )
}
