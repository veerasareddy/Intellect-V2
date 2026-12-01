import { describe, expect, it } from 'vitest'
import { barAt, candleShapes, gridLines, linePaths, markShapes, moxyShapes, scaleOf, slopeRuns, timeTicks, type Bar } from './chartGeometry'
const bar = (o: number, h: number, l: number, c: number): Bar => ({ t: '', o, h, l, c })
const two = [bar(10, 20, 5, 15), bar(15, 18, 0, 2)]
describe('scaleOf and candleShapes', () => {
  it('has no scale for fewer than two bars', () => {
    expect(scaleOf([], 100, 100, 5)).toBeNull()
    expect(scaleOf([bar(1, 2, 0, 1)], 100, 100, 5)).toBeNull()
  })
  it('puts the highest high at the top padding and the lowest low at the bottom padding', () => {
    const s = scaleOf(two, 100, 100, 5)
    expect(s?.y(20)).toBe(5)
    expect(s?.y(0)).toBe(95)
    expect(s?.high).toBe(20)
    expect(s?.low).toBe(0)
  })
  it('colours a bar up when it closed at or above its open, and keeps the body at least one pixel tall', () => {
    const bars = [bar(10, 10, 10, 10), bar(10, 12, 8, 8)]
    const s = scaleOf(bars, 100, 100, 5)
    const shapes = s ? candleShapes(bars, s) : []
    expect(shapes[0]?.up).toBe(true)
    expect(shapes[0]?.bodyHeight).toBeGreaterThanOrEqual(1)
    expect(shapes[1]?.up).toBe(false)
  })
  it('lays the candles out left to right inside the padding', () => {
    const bars = [bar(1, 2, 0, 1), bar(1, 2, 0, 1), bar(1, 2, 0, 1)]
    const s = scaleOf(bars, 110, 100, 5)
    const xs = s ? candleShapes(bars, s).map((k) => k.x) : []
    expect(xs[0]).toBeGreaterThan(5)
    expect(xs[2]).toBeLessThan(105)
    expect(xs[1] ?? 0).toBeGreaterThan(xs[0] ?? 0)
  })
  it('draws grid lines from the high down to the low', () => {
    const s = scaleOf(two, 100, 100, 5)
    const g = s ? gridLines(s, 4, 100, 5) : []
    expect(g).toHaveLength(5)
    expect(g[0]).toEqual({ value: 20, y: 5 })
    expect(g[4]).toEqual({ value: 0, y: 95 })
  })
})
describe('linePaths', () => {
  const s = scaleOf([bar(1, 4, 0, 1), bar(1, 4, 0, 1), bar(1, 4, 0, 1), bar(1, 4, 0, 1)], 100, 100, 0)
  it('draws one run when every value is known', () => {
    expect(s ? linePaths([1, 2, 3, 4], s) : []).toHaveLength(1)
  })
  it('breaks the line at a gap instead of joining across it, and skips a lone point', () => {
    expect(s ? linePaths([null, 1, 2, null], s) : []).toHaveLength(1)
    expect(s ? linePaths([1, null, 2, 3], s) : []).toHaveLength(1)
    expect(s ? linePaths([1, null, 2, null], s) : ['x']).toHaveLength(0)
    expect(s ? linePaths([null, null, null, null], s) : ['x']).toEqual([])
  })
})
describe('barAt and timeTicks', () => {
  it('finds the bar under a position, and none outside the chart', () => {
    expect(barAt(10, 5, 105, 5)).toBe(0)
    expect(barAt(10, 99, 105, 5)).toBe(9)
    expect(barAt(10, 2, 105, 5)).toBeNull()
    expect(barAt(10, 104, 105, 5)).toBeNull()
    expect(barAt(0, 50, 105, 5)).toBeNull()
  })
  it('spreads time labels evenly and away from the edges', () => {
    expect(timeTicks(100, 3)).toEqual([25, 50, 74])
    expect(timeTicks(1, 3)).toEqual([])
    expect(timeTicks(100, 0)).toEqual([])
  })
})
describe('moxyShapes', () => {
  const pts = [null, { mom: 1, signal: 0.5, hist: 0.5 }, { mom: -1, signal: 0, hist: -1 }, { mom: 0.5, signal: 0.2, hist: 0.3 }]
  it('needs at least two known points', () => {
    expect(moxyShapes([null, null, { mom: 1, signal: 1, hist: 0 }], 100, 60, 4)).toBeNull()
  })
  it('puts zero in the middle, and a positive bar above it and a negative bar below it', () => {
    const m = moxyShapes(pts, 100, 60, 4)
    expect(m?.zeroY).toBeCloseTo(30, 6)
    const [first, second] = m?.bars ?? []
    expect(first?.up).toBe(true)
    expect((first?.y ?? 0) + (first?.height ?? 0)).toBeCloseTo(30, 6)
    expect(second?.up).toBe(false)
    expect(second?.y).toBeCloseTo(30, 6)
  })
  it('skips the bars that are still warming up', () => {
    expect(moxyShapes(pts, 100, 60, 4)?.bars).toHaveLength(3)
  })
})
describe('the buy and sell arrows on a chart', () => {
  const bars = [0, 1, 2, 3, 4].map((i) => ({ t: new Date(Date.UTC(2026, 10, 12, 15, i * 2)).toISOString(), o: 10, h: 12, l: 9, c: 11 }))
  const scale = scaleOf(bars, 500, 200, 6)
  if (!scale) throw new Error('no scale')
  const at = (minute: number, second = 30): string => new Date(Date.UTC(2026, 10, 12, 15, minute, second)).toISOString()
  const arrow = (t: string, price = 10, kind: 'ENTRY' | 'EXIT' = 'ENTRY') => ({ t, price, kind, title: 'fill' })
  it('points at the exact moment inside the bar, not the middle of it, and at the fill\'s own price', () => {
    const [early] = markShapes(bars, [arrow(at(2))], scale)
    const [late] = markShapes(bars, [arrow(at(3), 11)], scale)
    const left = scale.x(1) - scale.step / 2
    expect(early?.x).toBeCloseTo(left + 0.25 * scale.step, 6)
    expect(late?.x).toBeCloseTo(left + 0.75 * scale.step, 6)
    expect(early?.y).toBeCloseTo(scale.y(10), 6)
    expect(late?.y).toBeCloseTo(scale.y(11), 6)
  })
  it('keeps what the arrow says when pointed at, and prints nothing', () => {
    const [one] = markShapes(bars, [arrow(at(2))], scale)
    expect(one?.title).toBe('fill')
    expect(Object.keys(one ?? {}).sort()).toEqual(['kind', 'title', 'x', 'y'])
  })
  it('leaves out a fill from before the first bar', () => {
    expect(markShapes(bars, [arrow('2026-11-12T14:00:00.000Z')], scale)).toEqual([])
  })
})
describe('a line in two colours by direction (the Hull moving average)', () => {
  const bars = Array.from({ length: 8 }, (_, i) => ({ t: String(i), o: 10, h: 20, l: 0, c: 10 }))
  const scale = scaleOf(bars, 400, 100, 5)
  if (!scale) throw new Error('no scale')
  it('is up where the value rose from the bar before and down where it did not, with the stretches sharing the point where they meet', () => {
    const runs = slopeRuns([1, 2, 3, 2.5, 2, 2.5, 3, 4], scale)
    expect(runs.map((r) => r.up)).toEqual([true, false, true])
    expect(runs.map((r) => r.points.split(' ').length)).toEqual([3, 3, 4])
    const [a, b] = [runs[0]?.points.split(' ') ?? [], runs[1]?.points.split(' ') ?? []]
    expect(a[a.length - 1]).toBe(b[0])
  })
  it('treats a value that did not change as down, as Thinkorswim does, and draws nothing across a gap', () => {
    expect(slopeRuns([1, 1], scale).map((r) => r.up)).toEqual([false])
    expect(slopeRuns([1, 2, null, 3, 4], scale).map((r) => r.points.split(' ').length)).toEqual([2, 2])
  })
})
