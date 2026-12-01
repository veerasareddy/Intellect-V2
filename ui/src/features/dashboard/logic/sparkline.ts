// Geometry for the instrument chart. Pure, so the SVG component only draws.
import { downsample, type Series } from './downsample'

export const WIDTH = 520
export const HEIGHT = 170
const PAD = 8
const MAX_POINTS = 120

export interface Geometry {
  readonly series: Series
  readonly xs: readonly number[]
  readonly ys: readonly number[]
  readonly up: boolean
}

export function geometry(values: readonly number[], labels: readonly string[]): Geometry {
  const series = downsample({ values, labels }, MAX_POINTS)
  const min = Math.min(...series.values)
  const range = Math.max(...series.values) - min || 1
  const last = Math.max(series.values.length - 1, 1)
  return {
    series,
    xs: series.values.map((_, i) => PAD + (i / last) * (WIDTH - PAD * 2)),
    ys: series.values.map((v) => HEIGHT - PAD - ((v - min) / range) * (HEIGHT - PAD * 2)),
    up: (series.values[series.values.length - 1] ?? 0) >= (series.values[0] ?? 0),
  }
}

/** The point nearest the pointer, from its horizontal position as a 0–1 share of the chart width. */
export function nearestIndex(share: number, count: number): number {
  const inner = (share * WIDTH - PAD) / (WIDTH - PAD * 2)
  return Math.max(0, Math.min(count - 1, Math.round(inner * (count - 1))))
}

export const line = (xs: readonly number[], ys: readonly number[]): string =>
  xs.map((x, i) => `${x.toFixed(2)},${(ys[i] ?? 0).toFixed(2)}`).join(' ')

export const area = (xs: readonly number[], ys: readonly number[]): string =>
  `${PAD},${String(HEIGHT - PAD)} ${line(xs, ys)} ${String(WIDTH - PAD)},${String(HEIGHT - PAD)}`

export const baseline = HEIGHT - PAD
export const top = PAD
