import type { DefinitionStats } from '@/contract/types'
import { amountSign, amountText, profitText, toneOfSign, winText } from '@/shared/figures'
import { Panel } from '@/shared/Panel'
import { isThin } from '../logic/format'
import styles from './Tables.module.css'

const Thin = () => <abbr className={styles.thin} title="Fewer than 5 trades: this figure is noisy">*</abbr>
const tone = (amount: DefinitionStats['net'] | null) => toneOfSign(amountSign(amount))

function Row({ s }: { s: DefinitionStats }) {
  return (
    <tr>
      <th scope="row">{s.definition?.name ?? 'No strategy'}</th><td>{s.trades}</td>
      <td>{winText(s.win_pct)}{isThin(s.trades) ? <Thin /> : null}</td>
      <td data-tone="good">{amountText(s.avg_win)}</td><td data-tone="bad">{amountText(s.avg_loss)}</td>
      <td data-tone={tone(s.expectancy)}>{amountText(s.expectancy)}</td><td data-tone={tone(s.last_20_expectancy)}>{amountText(s.last_20_expectancy)}</td>
      <td>{profitText(s)}</td><td data-tone={tone(s.net)}>{amountText(s.net)}</td>
    </tr>
  )
}

interface TableProps { readonly title: string; readonly column: string; readonly caption: string; readonly rows: readonly DefinitionStats[] }

/** One row per strategy, or per scanner: keep it, tune it, or switch it off. */
export function StrategyTable({ title, column, caption, rows }: TableProps) {
  return (
    <Panel title={title}>
      <p className={styles.caption}>Informs: <strong>{caption}</strong>.</p>
      {rows.length === 0 ? <p className={styles.empty}>No counted trades in this range and book.</p> : (
        <div className={styles.scroll} tabIndex={0} role="region" aria-label={`${title} table`}>
          <table className={styles.table}>
            <thead><tr><th>{column}</th><th>Trades</th><th>Win rate</th><th>Avg win</th><th>Avg loss</th><th>Expectancy</th><th>Last 20</th><th>Profit factor</th><th>Total</th></tr></thead>
            <tbody>{rows.map((s) => <Row key={s.definition?.id ?? ''} s={s} />)}</tbody>
          </table>
        </div>
      )}
    </Panel>
  )
}
