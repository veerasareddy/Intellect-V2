import { useId } from 'react'
import styles from './EquityCurve.module.css'
const WIDTH = 480
const HEIGHT = 80
const PAD = 4
/** Cumulative P&L after each completed trade. Fewer than two trades draw no line. */
export function EquityCurve({ points }: { points: readonly number[] }) {
  const gradient = useId()
  if (points.length < 2) return null
  const min = Math.min(...points)
  const max = Math.max(...points)
  const range = max - min || 1
  const x = (i: number): number => PAD + (i / (points.length - 1)) * (WIDTH - PAD * 2)
  const y = (v: number): number => HEIGHT - PAD - ((v - min) / range) * (HEIGHT - PAD * 2)
  const line = points.map((v, i) => `${String(x(i))},${String(y(v))}`).join(' ')
  const last = points[points.length - 1] ?? 0
  const tone = last >= 0 ? 'good' : 'bad'
  return (
    <svg className={styles.svg} data-tone={tone} width="100%" height={HEIGHT} viewBox={`0 0 ${String(WIDTH)} ${String(HEIGHT)}`} preserveAspectRatio="none" role="img" aria-label="Equity curve">
      <defs>
        <linearGradient id={gradient} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" className={styles.stop} stopOpacity="0.25" />
          <stop offset="100%" className={styles.stop} stopOpacity="0" />
        </linearGradient>
      </defs>
      {min < 0 && max > 0 ? <line className={styles.zero} x1={PAD} x2={WIDTH - PAD} y1={y(0)} y2={y(0)} /> : null}
      <polygon points={`${String(PAD)},${String(HEIGHT)} ${line} ${String(WIDTH - PAD)},${String(HEIGHT)}`} fill={`url(#${gradient})`} />
      <polyline className={styles.line} points={line} />
      <circle className={styles.dot} cx={x(points.length - 1)} cy={y(last)} r="3" />
    </svg>
  )
}
