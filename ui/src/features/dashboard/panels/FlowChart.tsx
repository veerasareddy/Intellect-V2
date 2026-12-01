import type { FlowPoint } from '@/data/flow'
import styles from './FlowChart.module.css'

const W = 400
const H = 60
const PAD = 4
const BOTTOM = 56
const SPAN = 48

interface Scale {
  readonly min: number
  readonly range: number
  readonly count: number
}

const x = (i: number, count: number): number => PAD + (i / Math.max(count - 1, 1)) * (W - PAD * 2)
const y = (v: number, s: Scale): number => BOTTOM - ((v - s.min) / s.range) * SPAN
const linePath = (values: readonly number[], s: Scale): string =>
  values.map((v, i) => `${i === 0 ? 'M' : 'L'} ${x(i, s.count).toFixed(2)} ${y(v, s).toFixed(2)}`).join(' ')
const fillPath = (values: readonly number[], s: Scale): string =>
  `M ${String(PAD)} ${String(BOTTOM)} ${linePath(values, s).replace(/^M/, 'L')} L ${String(W - PAD)} ${String(BOTTOM)} Z`

/** Calls and puts premium over time, drawn on one shared scale. */
export function FlowChart({ points }: { points: readonly FlowPoint[] }) {
  if (points.length < 2) return <div className={styles.waiting}>Waiting for data...</div>
  const calls = points.map((p) => p.calls)
  const puts = points.map((p) => p.puts)
  const all = [...calls, ...puts]
  const min = Math.min(...all)
  const scale: Scale = { min, range: Math.max(...all) - min || 1, count: points.length }
  const endX = x(points.length - 1, scale.count)
  return (
    <svg viewBox={`0 0 ${String(W)} ${String(H)}`} className={styles.svg} preserveAspectRatio="none" role="img" aria-label="Calls and puts premium">
      <line x1={PAD} x2={W - PAD} y1={BOTTOM - 0.33 * SPAN} y2={BOTTOM - 0.33 * SPAN} className={styles.grid} />
      <line x1={PAD} x2={W - PAD} y1={BOTTOM - 0.66 * SPAN} y2={BOTTOM - 0.66 * SPAN} className={styles.grid} />
      <path d={fillPath(calls, scale)} className={styles.callsFill} />
      <path d={fillPath(puts, scale)} className={styles.putsFill} />
      <path d={linePath(calls, scale)} className={styles.calls} />
      <path d={linePath(puts, scale)} className={styles.puts} />
      <circle cx={endX} cy={y(calls[calls.length - 1] ?? 0, scale)} r="2.5" className={styles.callsDot} />
      <circle cx={endX} cy={y(puts[puts.length - 1] ?? 0, scale)} r="2.5" className={styles.putsDot} />
    </svg>
  )
}
