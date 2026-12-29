import type { Trade } from '@/contract/types'
import { etClock } from '@/shared/etTime'
import { exitView } from '@/shared/exits'
import { amountSign, amountText, contractText, toneOfSign } from '@/shared/figures'
import { useShell } from '@/shared/shell'
import { TradeLink } from '@/shared/TradeLink'
import type { Asked } from '@/shared/useAsked'
import styles from './Board.module.css'
const SHOWN = 5
function Rows({ trades }: { readonly trades: readonly Trade[] }) {
  if (trades.length === 0) return <p className={styles.quiet}>No trade has closed yet.</p>
  return (
    <table>
      <thead><tr><th>Closed (ET)</th><th>Trade</th><th>Contract</th><th className={styles.num}>Result</th><th>Ended by</th></tr></thead>
      <tbody>
        {trades.slice(0, SHOWN).map((t) => (
          <tr key={t.trade_id}>
            <td>{t.closed === null ? '—' : etClock(t.closed)}</td><td><TradeLink id={t.trade_id} /></td><td>{contractText(t)}</td>
            <td className={styles.num} data-tone={toneOfSign(amountSign(t.net))}>{amountText(t.net)}</td>
            <td>{exitView(t.exit_reason).label}</td>
          </tr>
        ))}
      </tbody>
    </table>
  )
}
/** The last five closed trades, the newest first as the engine lists them, each opening its story. */
export function RecentTrades({ closed }: { readonly closed: Asked<readonly Trade[]> }) {
  const { go } = useShell()
  return (
    <section className={styles.card} aria-label="Recent trades">
      <header><h2>Recent trades</h2><button type="button" onClick={() => { go('portfolio-risk') }}>All trades ›</button></header>
      {closed.problem === null ? null : <p className={styles.warn} role="status">The closed trades could not be read. {closed.problem}</p>}
      {closed.data === null ? (closed.problem === null ? <p className={styles.quiet} role="status">Reading the closed trades…</p> : null) : <Rows trades={closed.data} />}
    </section>
  )
}
