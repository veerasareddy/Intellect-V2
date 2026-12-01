// Geometry of the candle charts. Pure, so the shapes are tested without a browser. One scale serves the candles and every line
// drawn over them, so a line is always on the same price axis as the bars.
export interface Bar { readonly t: string; readonly o: number; readonly h: number; readonly l: number; readonly c: number }
export interface Scale {
  readonly count: number
  readonly step: number
  readonly high: number
  readonly low: number
  readonly x: (index: number) => number
  readonly y: (value: number) => number
}
interface Shape { readonly x: number; readonly width: number; readonly wickTop: number; readonly wickBottom: number; readonly bodyTop: number; readonly bodyHeight: number; readonly up: boolean }
const MIN_BODY = 1
/** The scale for `width` x `height`, fitted to the high and low of the bars. Fewer than two bars have no scale. */
export function scaleOf(bars: readonly Bar[], width: number, height: number, pad: number): Scale | null {
  if (bars.length < 2) return null
  const high = Math.max(...bars.map((b) => b.h))
  const low = Math.min(...bars.map((b) => b.l))
  const range = high - low || 1
  const step = (width - pad * 2) / bars.length
  return { count: bars.length, step, high, low, x: (i) => pad + i * step + step / 2, y: (v) => pad + ((high - v) / range) * (height - pad * 2) }
}
export function candleShapes(bars: readonly Bar[], scale: Scale): Shape[] {
  return bars.map((b, i) => {
    const top = scale.y(Math.max(b.o, b.c)), bottom = scale.y(Math.min(b.o, b.c))
    return { x: scale.x(i), width: Math.max(1, scale.step * 0.7), wickTop: scale.y(b.h), wickBottom: scale.y(b.l), bodyTop: top, bodyHeight: Math.max(MIN_BODY, bottom - top), up: b.c >= b.o }
  })
}
/** A line as one or more runs of points: a gap in the values (an indicator still warming up) breaks the line instead of joining across it. */
export function linePaths(values: readonly (number | null)[], scale: Scale): string[] {
  const runs: string[][] = []
  let run: string[] = []
  values.forEach((v, i) => {
    if (v === null) { if (run.length) runs.push(run); run = []; return }
    run.push(`${scale.x(i).toFixed(1)},${scale.y(v).toFixed(1)}`)
  })
  if (run.length) runs.push(run)
  return runs.filter((r) => r.length > 1).map((r) => r.join(' '))
}
/**
 * A line drawn in two colours by direction, as Thinkorswim draws the Hull moving average: each stretch is up where the value rose from the
 * bar before and down where it did not. Neighbouring stretches share the point where they meet, so the line has no gaps. A gap in the
 * values (still warming up) ends a stretch.
 */
export function slopeRuns(values: readonly (number | null)[], scale: Scale): { up: boolean; points: string }[] {
  const runs: { up: boolean; points: string[] }[] = []
  values.forEach((v, i) => {
    const before = values[i - 1]
    if (v === null || before === undefined || before === null) return
    const up = v > before
    const from = `${scale.x(i - 1).toFixed(1)},${scale.y(before).toFixed(1)}`
    const to = `${scale.x(i).toFixed(1)},${scale.y(v).toFixed(1)}`
    const last = runs[runs.length - 1]
    if (last?.up === up && last.points[last.points.length - 1] === from) last.points.push(to)
    else runs.push({ up, points: [from, to] })
  })
  return runs.map((r) => ({ up: r.up, points: r.points.join(' ') }))
}
export function gridLines(scale: Scale, count: number, height: number, pad: number): { y: number; value: number }[] {
  return Array.from({ length: count + 1 }, (_, i) => ({ value: scale.high - ((scale.high - scale.low) * i) / count, y: pad + (i / count) * (height - pad * 2) }))
}
/** The bar under a horizontal position, for the hover readout. */
export function barAt(count: number, x: number, width: number, pad: number): number | null {
  if (count === 0) return null
  const index = Math.floor(((x - pad) / (width - pad * 2)) * count)
  return index < 0 || index >= count ? null : index
}
/** Bar indices to label on the time axis, spread evenly and never at the very edge. */
export function timeTicks(count: number, wanted: number): number[] {
  if (count < 2 || wanted < 1) return []
  return Array.from({ length: wanted }, (_, i) => Math.round(((i + 1) * (count - 1)) / (wanted + 1)))
}
interface MoxyPointIn { readonly mom: number; readonly signal: number; readonly hist: number }
interface MoxyShapes {
  readonly zeroY: number
  readonly bars: readonly { x: number; width: number; y: number; height: number; up: boolean }[]
  readonly mom: string[]
  readonly signal: string[]
}
/** The Moxy panel: the histogram around a zero line, with the momentum and signal lines. Scaled so the biggest swing fills the panel. */
export function moxyShapes(points: readonly (MoxyPointIn | null)[], width: number, height: number, pad: number): MoxyShapes | null {
  const known = points.filter((p): p is MoxyPointIn => p !== null)
  if (known.length < 2) return null
  const limit = Math.max(...known.flatMap((p) => [Math.abs(p.mom), Math.abs(p.signal), Math.abs(p.hist)])) || 1
  const step = (width - pad * 2) / points.length
  const x = (i: number): number => pad + i * step + step / 2
  const y = (v: number): number => pad + ((limit - v) / (limit * 2)) * (height - pad * 2)
  const scale = { count: points.length, step, high: limit, low: -limit, x, y }
  const zeroY = y(0)
  return {
    zeroY,
    bars: points.flatMap((p, i) => (p === null ? [] : [{ x: x(i) - Math.max(1, step * 0.7) / 2, width: Math.max(1, step * 0.7), y: Math.min(y(p.hist), zeroY), height: Math.max(0.5, Math.abs(y(p.hist) - zeroY)), up: p.hist >= 0 }])),
    mom: linePaths(points.map((p) => p?.mom ?? null), scale), signal: linePaths(points.map((p) => p?.signal ?? null), scale),
  }
}
/** One fill drawn as an arrow at its exact moment and price. Nothing is printed on the chart: `title` is what the arrow says when it is pointed at. */
export interface Mark { readonly t: string; readonly price: number; readonly kind: 'ENTRY' | 'EXIT'; readonly title: string }
export interface MarkShape { readonly x: number; readonly y: number; readonly kind: 'ENTRY' | 'EXIT'; readonly title: string }
/** How far through its bar an instant is, from 0 at the bar's start to 1 at the start of the next. The last bar is as long as the one before it. */
function throughBar(starts: readonly number[], index: number, at: number): number {
  const start = starts[index] ?? at
  const length = (starts[index + 1] ?? start + (start - (starts[index - 1] ?? start - 120_000))) - start
  return length <= 0 ? 0 : Math.min(1, Math.max(0, (at - start) / length))
}
/** Where each arrow points: at the exact moment inside the bar that was running, and at the fill's own price. A fill before the first bar has no place and is left out. */
export function markShapes(bars: readonly Bar[], marks: readonly Mark[], scale: Scale): MarkShape[] {
  const starts = bars.map((b) => Date.parse(b.t))
  return marks.flatMap((m): MarkShape[] => {
    const at = Date.parse(m.t)
    let index = -1
    for (let i = 0; i < starts.length; i++) { if ((starts[i] ?? Infinity) <= at) index = i; else break }
    if (index < 0) return []
    return [{ x: scale.x(index) - scale.step / 2 + throughBar(starts, index, at) * scale.step, y: scale.y(m.price), kind: m.kind, title: m.title }]
  })
}
