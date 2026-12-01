import type { PositionRow, Positions } from '@/data/positions'
import { Panel } from '@/shared/Panel'
import { pnlTone } from '@/shared/tone'
import { totalText } from '../logic/money'
import { Bar } from '@/shared/Bar'
import styles from './Scoreboard.module.css'
function Cell({ label, value, tone }: { label: string; value: string; tone: 'good' | 'bad' | 'neutral' }) {
  return <div className={styles.cell} data-tone={tone}><div className={styles.cap}>{label}</div><div className={styles.val}>{value}</div></div>
}
/** The open book in four numbers: what it is worth now, what the targets would add, the most it can lose, and how much of it is covered. */
export function Scoreboard({ summary: s, rows }: { summary: Positions['summary']; rows: readonly PositionRow[] }) {
  const tone = pnlTone(s.net_pnl)
  const coverage = s.positions === 0 ? 0 : (s.covered / s.positions) * 100
  return (
    <Panel title="Position scoreboard">
      <div className={styles.hero} data-tone={tone}>
        <div className={styles.cap}>Unrealized P/L</div>
        <div className={styles.big}>{totalText(s.net_pnl, rows, { sign: true })}</div>
        <div className={styles.sub}>{rows.length === 0 ? 'no open positions' : `on ${totalText(s.deployed, rows, { whole: true })} deployed`}</div>
      </div>
      <div className={styles.grid}>
        <Cell label="If targets fill" value={rows.length === 0 ? '—' : totalText(s.if_targets_fill, rows, { sign: true, whole: true })} tone="good" />
        <Cell label="Max risk" value={rows.length === 0 ? '—' : totalText(-s.max_risk, rows, { whole: true })} tone="bad" />
        <Cell label="Reward : risk" value={s.reward_to_risk === null ? '—' : s.reward_to_risk.toFixed(2)} tone="neutral" />
      </div>
      <div className={styles.coverage}><span>Sell coverage</span><span>{s.covered}/{s.positions} ({Math.round(coverage)}%)</span></div>
      <Bar pct={coverage} tone="gold" />
    </Panel>
  )
}
