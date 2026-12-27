import { describe, expect, it } from 'vitest'
import { barWidths } from './waterfall'
describe('barWidths', () => {
  it('gives the longest stage the full width and keeps a short stage visible', () => {
    const [short, long] = barWidths([1, 300_000])
    expect(long).toBe(100)
    expect(short).toBeGreaterThanOrEqual(2)
    expect(short).toBeLessThan(20)
  })
  it('never lets a timed stage vanish, however short', () => {
    expect(barWidths([0.001, 300_000])[0]).toBe(2)
  })
  it('orders the bars like the durations', () => {
    const w = barWidths([5, 50, 5000])
    expect(w[0] ?? 0).toBeLessThan(w[1] ?? 0)
    expect(w[1] ?? 0).toBeLessThan(w[2] ?? 0)
  })
  it('draws nothing wide for no time at all', () => {
    expect(barWidths([0, 0])).toEqual([0, 0])
    expect(barWidths([])).toEqual([])
  })
})
