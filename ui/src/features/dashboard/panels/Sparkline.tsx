import { useId, useState, type PointerEvent } from 'react'
import { formatMinute, formatPrice } from '../logic/format'
import { HEIGHT, WIDTH, area, baseline, geometry, line, nearestIndex, top, type Geometry } from '../logic/sparkline'
import styles from './Sparkline.module.css'

function Tooltip({ label, price, first }: { label: string; price: number; first: number }) {
  const change = price - first
  const percent = first === 0 ? null : (change / first) * 100
  return (
    <div className={styles.tip} role="status">
      <div className={styles.tipTime}>{label}</div>
      <div className={styles.tipPrice}>{formatPrice(price)}</div>
      <div className={styles.tipChange} data-dir={change === 0 ? 'flat' : change > 0 ? 'up' : 'down'}>
        {change >= 0 ? '+' : ''}{change.toFixed(2)}{percent == null ? '' : ` (${percent >= 0 ? '+' : ''}${percent.toFixed(2)}%)`}
      </div>
    </div>
  )
}

function Crosshair({ g, index }: { g: Geometry; index: number }) {
  const x = g.xs[index]
  const y = g.ys[index]
  if (x === undefined || y === undefined) return null
  return (
    <>
      <line x1={x} y1={top} x2={x} y2={baseline} className={styles.cross} />
      <circle cx={x} cy={y} r="5" className={styles.hoverDot} />
    </>
  )
}

function Chart({ g, id, hover }: { g: Geometry; id: string; hover: number | null }) {
  const lastX = g.xs[g.xs.length - 1] ?? 0
  const lastY = g.ys[g.ys.length - 1] ?? 0
  return (
    <svg viewBox={`0 0 ${String(WIDTH)} ${String(HEIGHT)}`} className={styles.svg} preserveAspectRatio="none" role="img" aria-label="Price trend">
      <defs>
        <linearGradient id={`${id}-fill`} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" className={styles.fillTop} /><stop offset="100%" className={styles.fillBottom} />
        </linearGradient>
        <radialGradient id={`${id}-pulse`} cx="50%" cy="50%" r="50%">
          <stop offset="0%" className={styles.pulseCore} /><stop offset="100%" className={styles.pulseEdge} />
        </radialGradient>
      </defs>
      <polygon points={area(g.xs, g.ys)} fill={`url(#${id}-fill)`} />
      <polyline points={line(g.xs, g.ys)} className={styles.line} />
      <circle cx={lastX} cy={lastY} r="6" fill={`url(#${id}-pulse)`} opacity="0.7" />
      <circle cx={lastX} cy={lastY} r="3" className={styles.dot} />
      {hover != null ? <Crosshair g={g} index={hover} /> : null}
    </svg>
  )
}

/** An area chart with a live dot at the right edge and a crosshair tooltip on hover. */
export function Sparkline({ values, timestamps }: { values: readonly number[]; timestamps: readonly string[] }) {
  const id = useId()
  const [hover, setHover] = useState<number | null>(null)
  if (values.length < 2) return <div className={styles.empty}>No data</div>
  const g = geometry(values, timestamps)
  const price = hover == null ? undefined : g.series.values[hover]

  const onMove = (event: PointerEvent<HTMLDivElement>): void => {
    const box = event.currentTarget.getBoundingClientRect()
    setHover(nearestIndex((event.clientX - box.left) / box.width, g.series.values.length))
  }

  return (
    <div className={styles.wrap} data-dir={g.up ? 'up' : 'down'} onPointerMove={onMove} onPointerLeave={() => { setHover(null) }}>
      <Chart g={g} id={id} hover={hover} />
      {hover != null && price !== undefined ? <Tooltip label={formatMinute(g.series.labels[hover])} price={price} first={g.series.values[0] ?? 0} /> : null}
    </div>
  )
}
