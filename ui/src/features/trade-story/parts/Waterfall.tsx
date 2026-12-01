import type { StoryWaterfall } from '@/data/decisions'
import { useCssVar } from '@/shared/useCssVar'
import { formatValue } from '../logic/value'
import { barWidths } from '../logic/waterfall'
import styles from './Waterfall.module.css'
function Bar({ width }: { width: number }) {
  const ref = useCssVar<HTMLDivElement>('--w', `${String(width)}%`)
  return <div ref={ref} className={styles.bar} />
}
/** Where the time between the decision and the exit went. Bars are on a log scale; the figure beside each is the real duration. */
export function Waterfall({ waterfall: w }: { waterfall: StoryWaterfall }) {
  const widths = barWidths(w.stages.map((s) => s.ms))
  return (
    <div>
      <div className={styles.head}>
        <div><div className={styles.cap}>Signal to first fill</div><div className={styles.big}>{w.total_ms === null ? '—' : formatValue({ kind: 'duration_ms', ms: w.total_ms })}</div></div>
        <div><div className={styles.cap}>Decision took</div><div className={styles.big}>{w.decision_us === null ? '—' : formatValue({ kind: 'duration_us', us: w.decision_us })}</div></div>
      </div>
      {w.stages.length === 0 ? <p className={styles.none}>No timed stages were recorded.</p> : (
        <ul className={styles.list} aria-label="Latency by stage">
          {w.stages.map((s, i) => (
            <li key={s.key} className={styles.row}><span className={styles.label}>{s.label}</span><span className={styles.track}><Bar width={widths[i] ?? 0} /></span><span className={styles.ms}>{formatValue({ kind: 'duration_ms', ms: s.ms })}</span></li>
          ))}
        </ul>
      )}
      <p className={styles.scale}>Bars use a log scale so a microsecond stage and a minute-long one can share a chart.</p>
    </div>
  )
}
