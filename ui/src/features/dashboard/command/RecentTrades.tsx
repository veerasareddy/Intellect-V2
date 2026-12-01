import type { Portfolio } from '@/data/portfolio'
import { etClock } from '@/shared/etTime'
import { formatMoney } from '@/shared/money'
import { useShell } from '@/shared/shell'
import { TradeLink } from '@/shared/TradeLink'
import { lastClosed } from '../logic/running'
import styles from './Command.module.css'
/** The last five closed trades: when, which, the result and how it ended, each opening its story. */
export function RecentTrades({ portfolio }: { readonly portfolio: Portfolio | null }) {
  const { go } = useShell()
  const rows = portfolio === null ? null : lastClosed(portfolio.trades)
  return (
    <section className={styles.card} aria-label="Recent trades">
      <header><h2>Recent trades</h2><button type="button" onClick={() => { go('portfolio-risk') }}>All trades ›</button></header>
      {rows === null ? <p className={styles.quiet} role="status">Reading the closed trades…</p> : rows.length === 0 ? <p className={styles.quiet}>No trade has closed yet.</p> : (
        <table>
          <thead><tr><th>Closed</th><th>Trade</th><th>Contract</th><th className={styles.num}>Result</th><th>Ended by</th></tr></thead>
          <tbody>
            {rows.map((t) => (
              <tr key={t.trade_id}>
                <td>{etClock(t.closed_at)}</td><td><TradeLink id={t.trade_id} /></td><td>{t.contract}</td>
                <td className={styles.num} data-tone={t.pnl > 0 ? 'good' : t.pnl < 0 ? 'bad' : 'muted'}>{formatMoney(t.pnl, t.currency, { sign: true })}</td>
                <td>{t.exit_reason ?? '—'}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </section>
  )
}
