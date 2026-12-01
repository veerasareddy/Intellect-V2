import type { Wealth } from '@/data/wealth'
import { MetricTile } from '@/shared/MetricTile'
import { gradeTone, money, whole } from '../logic/format'
import { OverallRing } from './OverallRing'
import styles from './Hero.module.css'
const TONE = { good: 'good', warn: 'gold', bad: 'bad', muted: 'muted' } as const
/** The plan at a glance: sizing capital, where on the ladder, the book, the next target, the week's grade and overall progress. */
export function Hero({ w }: { w: Wealth }) {
  const { capital, progress, week } = w
  const c = w.currency
  return (
    <section className={styles.hero} aria-label="Wealth plan at a glance">
      <MetricTile value={whole(capital.sizing_capital, c)} label="Sizing capital" tone="gold" sub={`${w.plan} · ${w.environment.toUpperCase()}`} />
      <MetricTile value={`S${String(w.stage)} · ${progress.ladder}`} label="Stage · ladder" sub={progress.phase} />
      <MetricTile value={whole(capital.book, c)} label="Book capital" tone="good" sub="ledger money, without sizing credit" />
      <MetricTile value={`${progress.next_target.label} ${whole(progress.next_target.value, c)}`} label="Next target" sub={`${whole(progress.remaining, c)} to go`} />
      <MetricTile value={week.target > 0 ? `${week.grade} · ${week.pct.toFixed(0)}%` : '—'} label="Week grade" tone={TONE[gradeTone(week.grade)]} sub={`${money(week.pnl, c, { sign: true, whole: true })} of ${whole(week.target, c)} target`} />
      <OverallRing pct={w.progress.overall_pct} stage={w.stage} stages={w.stages} />
    </section>
  )
}
