import type { Analytics } from '@/data/analytics'
import { Panel } from '@/shared/Panel'
import { isThin, money, percent, profitFactor } from '../logic/format'
import styles from './Tables.module.css'
const tone = (v: number | null): 'good' | 'bad' | 'muted' => (v === null || v === 0 ? 'muted' : v > 0 ? 'good' : 'bad')
const Thin = () => <abbr className={styles.thin} title="Fewer than 5 trades: this figure is noisy">*</abbr>
/** One row per strategy or scanner: keep it, tune it, or switch it off. */
export function StrategyTable({ data }: { data: Analytics }) {
  const c = data.currency
  return (
    <Panel title="Strategy performance">
      <p className={styles.caption}>Informs: <strong>keep, tune or disable</strong> a scanner or lane.</p>
      {data.strategies.length === 0 ? <p className={styles.empty}>No counted trades in this range and book.</p> : (
        <div className={styles.scroll}>
          <table className={styles.table}>
            <thead><tr><th>Strategy</th><th>Trades</th><th>Win rate</th><th>Avg win</th><th>Avg loss</th><th>Expectancy</th><th>Last 20</th><th>Profit factor</th><th>Total</th></tr></thead>
            <tbody>
              {data.strategies.map((s) => (
                <tr key={s.strategy}>
                  <th scope="row">{s.strategy}</th><td>{s.trades}</td>
                  <td>{percent(s.win_rate, 0)}{isThin(s.trades) ? <Thin /> : null}</td>
                  <td data-tone="good">{money(s.avg_win, c, { sign: true })}</td><td data-tone="bad">{money(s.avg_loss, c)}</td>
                  <td data-tone={tone(s.expectancy)}>{money(s.expectancy, c, { sign: true })}</td><td data-tone={tone(s.last20_expectancy)}>{money(s.last20_expectancy, c, { sign: true })}</td>
                  <td>{profitFactor(s.profit_factor, s.trades)}</td><td data-tone={tone(s.net)}>{money(s.net, c, { sign: true })}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </Panel>
  )
}
