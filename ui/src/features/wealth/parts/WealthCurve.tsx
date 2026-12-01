import type { LadderRow, Wealth } from '@/data/wealth'
import { Panel } from '@/shared/Panel'
import { wealthCurve } from '../logic/curve'
import { whole } from '../logic/format'
import styles from './WealthCurve.module.css'
const WIDTH = 320
const HEIGHT = 170
const PAD = 8
const stagesOf = (ladder: readonly LadderRow[]) => ladder.map((r) => ({ week: r.week, phase: r.phase, total: r.total, actualEnd: r.actual ? r.actual.end : null }))
/** The plan's total after each stage (gold) against the book reached so far (green), with each phase shaded. */
export function WealthCurve({ w }: { w: Wealth }) {
  const curve = wealthCurve(stagesOf(w.ladder), w.stage, WIDTH, HEIGHT, PAD)
  const last = w.ladder[w.ladder.length - 1]
  return (
    <Panel title="Wealth curve" headerRight={last ? `plan ends at ${whole(last.total, w.currency)}` : null}>
      {curve ? (
        <svg className={styles.svg} viewBox={`0 0 ${String(WIDTH)} ${String(HEIGHT)}`} preserveAspectRatio="none" role="img" aria-label={`Plan total by stage: ${String(w.stages)} stages, currently stage ${String(w.stage)}`}>
          {curve.bands.map((b) => <rect key={b.phase} className={styles.band} data-i={b.index % 4} x={b.x} y={0} width={b.width} height={HEIGHT} />)}
          <polygon className={styles.area} points={curve.area} />
          <polyline className={styles.plan} points={curve.plan} />
          {curve.actual ? <polyline className={styles.actual} points={curve.actual} /> : null}
          {curve.marker ? <circle className={styles.marker} cx={curve.marker.x} cy={curve.marker.y} r="3.5" /> : null}
        </svg>
      ) : <p className={styles.empty}>The plan has too few stages to draw.</p>}
      <div className={styles.legend}><span className={styles.planKey}>Plan total</span><span className={styles.actualKey}>Book reached</span><span>● now</span></div>
    </Panel>
  )
}
