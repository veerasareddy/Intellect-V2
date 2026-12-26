import type { MoxySide } from '@/contract/types'
import { moxyShapes } from '@/shared/chart/chartGeometry'
import styles from './Moxy.module.css'

const W = 560
const H = 150
const PAD = 6

/** The averaged Moxy of one side: the histogram around a zero line with the momentum line and the signal line, scaled so the biggest swing fills the panel. */
export function MoxyChart({ side, label }: { readonly side: MoxySide; readonly label: string }) {
  const points = side.points.map((p) => ({ mom: Number(p.momentum), signal: Number(p.signal), hist: Number(p.histogram) }))
  const shapes = moxyShapes(points, W, H, PAD)
  if (shapes === null) return <p className={styles.warming} role="status">Moxy is warming up: it needs more bars.</p>
  return (
    <svg className={styles.chart} viewBox={`0 0 ${String(W)} ${String(H)}`} preserveAspectRatio="none" role="img" aria-label={label}>
      <line className={styles.zero} x1={PAD} x2={W - PAD} y1={shapes.zeroY} y2={shapes.zeroY} />
      {shapes.bars.map((b) => <rect key={b.x} className={styles.hist} data-up={b.up} x={b.x} y={b.y} width={b.width} height={b.height} />)}
      {shapes.mom.map((p) => <polyline key={`m${p}`} className={styles.line} points={p} stroke="#22d3ee" />)}
      {shapes.signal.map((p) => <polyline key={`s${p}`} className={styles.line} points={p} stroke="#facc15" />)}
    </svg>
  )
}
