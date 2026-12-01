import type { Analytics } from '@/data/analytics'
import { Bar } from '@/shared/Bar'
import { Panel } from '@/shared/Panel'
import { useShell } from '@/shared/shell'
import { money, percent } from '../logic/format'
import styles from './WealthJourney.module.css'
function Figure({ label, value, sub, tone }: { label: string; value: string; sub: string; tone?: 'good' | 'bad' | undefined }) {
  return <div className={styles.figure}><span className={styles.label}>{label}</span><strong data-tone={tone}>{value}</strong><span className={styles.sub}>{sub}</span></div>
}
/** Where the active wealth plan stands, whatever range and book are chosen above: the plan only ever counts real, single-leg trades. */
export function WealthJourney({ data }: { data: Analytics }) {
  const j = data.journey
  const { go } = useShell()
  const gain = j.book - j.seed
  const sign = (v: number): 'good' | 'bad' | undefined => (v > 0 ? 'good' : v < 0 ? 'bad' : undefined)
  return (
    <Panel title="Wealth journey" headerRight={<button type="button" className={styles.link} onClick={() => { go('wealth') }}>Open Wealth →</button>}>
      <p className={styles.plan}>{j.plan} · stage {j.stage} · {j.phase}</p>
      <div className={styles.figures}>
        <Figure label="Book capital" value={money(j.book, j.currency)} sub={`${money(gain, j.currency, { sign: true })} from the ${money(j.seed, j.currency, { whole: true })} seed`} tone={sign(gain)} />
        <Figure label="Return on seed" value={percent(j.return_pct)} sub="book capital against the seed" tone={sign(j.return_pct ?? 0)} />
        <Figure label="This stage" value={money(j.week_pnl, j.currency, { sign: true })} sub={`${percent(j.week_pct, 0)} of the ${money(j.week_target, j.currency, { whole: true })} target`} tone={sign(j.week_pnl)} />
        <Figure label="Next target" value={`${j.next_target.label} ${money(j.next_target.value, j.currency, { whole: true })}`} sub={`${money(Math.max(0, j.next_target.value - j.capital), j.currency, { whole: true })} to go`} />
      </div>
      <Bar pct={j.progress_pct} tone="gold" />
      <ol className={styles.marks} aria-label="Stage milestones">{j.marks.map((m) => <li key={m.label}>{m.label} <span>{money(m.value, j.currency, { whole: true })}</span></li>)}</ol>
    </Panel>
  )
}
