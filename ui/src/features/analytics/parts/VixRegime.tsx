import type { Statistics } from '@/contract/types'
import { amountSign, amountText, toneOfSign, winText } from '@/shared/figures'
import { Panel } from '@/shared/Panel'
import { isThin, VIX_BUCKETS } from '../logic/format'
import styles from './Tables.module.css'

function Row({ b }: { b: Statistics['vix']['buckets'][number] }) {
  const f = b.figures
  return (
    <tr>
      <th scope="row">{VIX_BUCKETS[b.bucket]}</th><td>{f?.trades ?? 0}</td>
      <td>{winText(f?.win_pct ?? null)}{f !== null && isThin(f.trades) ? <abbr className={styles.thin} title="Fewer than 5 trades: this figure is noisy">*</abbr> : null}</td>
      <td data-tone={toneOfSign(amountSign(f?.expectancy ?? null))}>{amountText(f?.expectancy ?? null)}</td>
    </tr>
  )
}

/** Win rate and expectancy by the level of the VIX when the trade was entered. */
export function VixRegime({ data }: { data: Statistics }) {
  const { buckets, without_reading: missing } = data.vix
  return (
    <Panel title="VIX at entry">
      <p className={styles.caption}>Informs: <strong>where to set the VIX gate</strong>.</p>
      <div className={styles.scroll} tabIndex={0} role="region" aria-label="VIX at entry table">
        <table className={styles.table}>
          <thead><tr><th>VIX</th><th>Trades</th><th>Win rate</th><th>Expectancy</th></tr></thead>
          <tbody>{buckets.map((b) => <Row key={b.bucket} b={b} />)}</tbody>
        </table>
      </div>
      {missing > 0 ? <p className={styles.note}>{missing} {missing === 1 ? 'trade has' : 'trades have'} no VIX reading and {missing === 1 ? 'is' : 'are'} not in any row.</p> : null}
    </Panel>
  )
}
