import type { Wealth } from '@/data/wealth'
import { Bar } from '@/shared/Bar'
import { useCssVar } from '@/shared/useCssVar'
import { money, percent, whole } from '../logic/format'
import styles from './StageBar.module.css'
interface Mark { readonly label: string; readonly value: number }
function Marker({ mark, from, to }: { mark: Mark; from: number; to: number }) {
  const at = to > from ? Math.max(0, Math.min(100, ((mark.value - from) / (to - from)) * 100)) : 0
  const ref = useCssVar<HTMLSpanElement>('--at', `${String(at)}%`)
  return <span ref={ref} className={styles.mark} title={`${mark.label} ${String(mark.value)}`}>{mark.label}</span>
}
/** Progress through the current stage, from its trade start to T3, with T1 and T2 marked. */
export function StageBar({ w }: { w: Wealth }) {
  const row = w.ladder.find((r) => r.state === 'current')
  if (!row) return null
  const c = w.currency
  return (
    <section className={styles.bar} aria-label="Stage progress">
      <div className={styles.head}>
        <strong>S{w.stage} · {w.progress.phase}</strong>
        <span className={styles.chip}>{w.progress.ladder}</span>
        <span className={styles.pnl}>{money(w.week.pnl, c, { sign: true, whole: true })} this week</span>
        <span className={styles.pct}>{percent(w.progress.pct)}</span>
      </div>
      <div className={styles.track}>
        <Bar pct={w.progress.pct} tone={w.progress.floored ? 'bad' : 'gold'} />
        <Marker mark={{ label: 'T1', value: row.t1 }} from={row.trade_start} to={row.t3} />
        <Marker mark={{ label: 'T2', value: row.t2 }} from={row.trade_start} to={row.t3} />
        <Marker mark={{ label: 'T3', value: row.t3 }} from={row.trade_start} to={row.t3} />
      </div>
      <div className={styles.foot}><span>{whole(row.trade_start, c)} trade start</span><span>{w.progress.floored ? 'Sizing is held at the plan floor' : `${whole(w.progress.capital, c)} sizing capital`}</span><span>{whole(row.t3, c)} T3</span></div>
    </section>
  )
}
