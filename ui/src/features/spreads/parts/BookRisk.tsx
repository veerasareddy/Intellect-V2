import type { Spreads } from '@/data/spreads'
import { money } from '../logic/format'
import styles from './BookRisk.module.css'
const points = (n: number): string => n.toLocaleString('en-US', { minimumFractionDigits: 1, maximumFractionDigits: 1 })
/** What the open book stands to make and lose, and which short strike is nearest the market: the first thing to watch when prices move. */
export function BookRisk({ s }: { s: Spreads }) {
  const cur = s.kpis.currency
  const near = s.risk.nearest_short
  if (s.open.length === 0 || cur === null) return null
  return (
    <p className={styles.risk} aria-label="Risk of the open spreads">
      <span>Most it can lose <b data-tone="bad">{money(s.kpis.at_risk, cur)}</b></span>
      <span>Most it can make <b data-tone="good">{s.risk.max_profit === null ? 'not capped' : money(s.risk.max_profit, cur)}</b></span>
      {near === null ? null : <span>Nearest short strike <b>{near.label}</b>, {near.cushion_pts < 0 ? <b data-tone="bad">breached by {points(-near.cushion_pts)} pts</b> : `${points(near.cushion_pts)} pts away`}{near.cushion_em === null ? '' : ` (${Math.abs(near.cushion_em).toFixed(1)} expected moves)`}</span>}
    </p>
  )
}
