import type { ManagementPolicy, PositionRow } from '@/data/positions'
import { useCommandLock } from '@/shared/locks'
import { formatMoney } from '@/shared/money'
import { TradeLink } from '@/shared/TradeLink'
import { pnlTone } from '@/shared/tone'
import { priceText } from '../logic/money'
import { CHOICES, POLICIES } from '../logic/policy'
import { protectionBadge } from '@/shared/protection'
import { quoteAge } from '../logic/time'
import { PnlBar } from './PnlBar'
import styles from './PositionRowView.module.css'
interface PositionRowViewProps {
  readonly row: PositionRow
  readonly busy: boolean
  readonly onLimit: (row: PositionRow) => void
  readonly onMarket: (row: PositionRow) => void
  readonly onPolicy: (row: PositionRow, to: ManagementPolicy) => void
}
function Shield({ row }: { row: PositionRow }) {
  const s = row.shield
  if (s === null) return <span className={styles.dim}>{row.policy === 'USER_MANAGED' ? 'off (you manage)' : '—'}</span>
  const eta = s.eta_s === null ? '' : ` in ${String(Math.round(s.eta_s))}s`
  return <span title={`Hard stop ${formatMoney(s.hard_stop_px, row.currency)}${s.profit_locked ? ', profit locked' : ''}`}>{s.name}<span className={styles.dim}> · {s.next_rule}{eta}</span></span>
}
function Policy({ row, busy, onPolicy }: Pick<PositionRowViewProps, 'row' | 'busy' | 'onPolicy'>) {
  const lock = useCommandLock()
  return (
    <select className={styles.policy} aria-label={`Management of ${row.trade_id}`} value={row.policy} {...lock(busy, POLICIES[row.policy].detail)}
      onChange={(e) => { const to = CHOICES.find((c) => c === e.target.value); if (to) onPolicy(row, to) }}>
      {CHOICES.includes(row.policy) ? null : <option value={row.policy} disabled>{POLICIES[row.policy].label}</option>}
      {CHOICES.map((c) => <option key={c} value={c}>{POLICIES[c].label}</option>)}
    </select>
  )
}
function Quote({ row }: { row: PositionRow }) {
  const age = quoteAge(row.quote_age_ms)
  return <span>{formatMoney(row.bid, row.currency)} <span className={styles.dim}>/ {formatMoney(row.ask, row.currency)}</span><span className={styles.age} data-tone={age.tone} title="Age of this quote">{age.text}</span></span>
}
/** One open position and what the owner can do with it. Its working orders are in the Working Orders panel above. */
export function PositionRowView({ row, busy, onLimit, onMarket, onPolicy }: PositionRowViewProps) {
  const badge = protectionBadge(row)
  const tone = pnlTone(row.pnl)
  const targetPct = row.target && row.avg_cost > 0 ? ((row.target.px - row.avg_cost) / row.avg_cost) * 100 : null
  const lock = useCommandLock()
  return (
    <tr className={styles.row} data-tone={tone}>
      <td><TradeLink id={row.trade_id} /><div className={styles.route} data-live={row.route.environment.toLowerCase().startsWith('live')}>{row.route.venue} {row.route.account} · {row.route.environment.toUpperCase()}</div></td>
      <td className={styles.contract}>{row.contract}{row.reconciling ? <span className={styles.flag}>RECONCILING</span> : null}</td>
      <td className={styles.num}>×{row.qty}</td>
      <td className={styles.num}>{priceText(row.avg_cost, row.currency)}</td>
      <td className={styles.num}><Quote row={row} /></td>
      <td className={styles.num}>{row.target ? <><span className={styles.gold}>{formatMoney(row.target.px, row.currency)}</span><span className={styles.up}> {targetPct === null ? '' : `+${targetPct.toFixed(1)}%`}</span></> : '—'}</td>
      <td className={styles.num} data-tone={tone}>{row.pnl_pct > 0 ? '+' : ''}{row.pnl_pct.toFixed(1)}%<PnlBar pct={row.pnl_pct} /></td>
      <td className={styles.num} data-tone={tone}>{formatMoney(row.pnl, row.currency, { sign: true })}</td>
      <td><span className={styles.badge} data-tone={badge.tone} title={badge.detail}>{badge.text}</span></td>
      <td className={styles.shield}><Shield row={row} /></td>
      <td><Policy row={row} busy={busy} onPolicy={onPolicy} /></td>
      <td className={styles.actions}>
        <button type="button" {...lock(busy)} onClick={() => { onLimit(row) }}>Limit</button>
        <button type="button" data-danger="true" {...lock(busy)}onClick={() => { onMarket(row) }}>Sell</button>
      </td>
    </tr>
  )
}
