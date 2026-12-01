import type { PlanStatement } from '@/data/wealth'
import { money } from '../logic/format'
import styles from './Tables.module.css'
/** The Plan Statement of each stage reached: opening + trade P&L + adjustments − withdrawals = closing. Sizing credit is shown apart and is never part of the sum. */
export function Statements({ rows, currency }: { rows: readonly PlanStatement[]; currency: string }) {
  return (
    <table className={styles.table}>
      <caption className={styles.caption}>Opening book + trade P&amp;L + adjustments − withdrawals = closing book. Sizing credit is kept apart.</caption>
      <thead><tr><th>Stage</th><th>Opening</th><th>Trade P&amp;L</th><th>Adjustments</th><th>Withdrawals</th><th>Closing</th><th>Sizing credit</th><th>Check</th></tr></thead>
      <tbody>
        {[...rows].reverse().map((s) => (
          <tr key={s.stage}>
            <th scope="row">S{s.stage}</th>
            <td>{money(s.opening_book, currency)}</td>
            <td data-sign={s.trade_pnl > 0 ? 'up' : s.trade_pnl < 0 ? 'down' : 'even'}>{money(s.trade_pnl, currency, { sign: true })}</td>
            <td>{money(s.adjustments, currency, { sign: true })}</td>
            <td>{money(-s.withdrawals, currency, { sign: true })}</td>
            <td><strong>{money(s.closing_book, currency)}</strong></td>
            <td>{money(s.sizing_credit, currency)}</td>
            <td data-sign={s.balances ? 'up' : 'down'}>{s.balances ? 'Balances' : 'DOES NOT BALANCE'}</td>
          </tr>
        ))}
      </tbody>
    </table>
  )
}
