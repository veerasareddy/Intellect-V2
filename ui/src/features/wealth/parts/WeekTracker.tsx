import type { Wealth } from '@/data/wealth'
import { Bar } from '@/shared/Bar'
import { Panel } from '@/shared/Panel'
import { gradeTone, money, percent } from '../logic/format'
import styles from './WeekTracker.module.css'
/** This stage's profit against its target, with the grade V1 gave it: the week's P&L as a share of the target. */
export function WeekTracker({ w }: { w: Wealth }) {
  const { week } = w
  const c = w.currency
  const hasTarget = week.target > 0
  return (
    <Panel title="Week P&L tracker" headerRight={hasTarget ? <span className={styles.grade} data-tone={gradeTone(week.grade)}>{week.grade} · {week.label}</span> : null}>
      <div className={styles.pnl} data-sign={week.pnl > 0 ? 'up' : week.pnl < 0 ? 'down' : 'even'}>{money(week.pnl, c, { sign: true, whole: true })}</div>
      <p className={styles.meta}>{week.trades} {week.trades === 1 ? 'trade' : 'trades'} · target {money(week.target, c, { whole: true })}</p>
      <Bar pct={week.pnl <= 0 ? 0 : week.pct} tone={week.pct >= 100 ? 'good' : 'gold'} />
      <div className={styles.foot}><span>Progress {hasTarget ? percent(week.pct) : '—'}</span><span>Remaining {money(week.remaining, c, { whole: true })}</span></div>
    </Panel>
  )
}
