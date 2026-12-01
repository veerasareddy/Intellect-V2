import { slopeRuns } from './chartGeometry'
import type { Scale } from './chartGeometry'
import styles from './CandleChart.module.css'
interface HullProps { readonly on: boolean; readonly values: readonly (number | null)[] | undefined; readonly scale: Scale }
/** The Hull moving average as Thinkorswim draws it: two colours by direction, two pixels thick, with a dark edge so it stays clear over the candles. */
export function HullLine({ on, values, scale }: HullProps) {
  if (!on) return null
  const runs = slopeRuns(values ?? [], scale)
  return (
    <>
      {runs.map((r, i) => <polyline key={`edge${String(i)}`} className={styles.hullEdge} points={r.points} />)}
      {runs.map((r, i) => <polyline key={`hull${String(i)}`} className={styles.hull} data-line="hma21" data-dir={r.up ? 'up' : 'down'} points={r.points} />)}
    </>
  )
}
