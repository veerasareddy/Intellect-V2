import { describe, expect, it } from 'vitest'
import { adx, macd, rsi, stochastic, type Bar } from '../indicators'
const bar = (i: number, o: number, h: number, l: number, c: number): Bar => ({ t: i * 60_000, o, h, l, c, origin: 'live' })
const line = (cs: number[]): Bar[] => cs.map((c, i) => bar(i, c, c + 0.5, c - 0.5, c))
describe('RSI (Wilder)', () => {
  it('is NaN until n changes have been seen', () => {
    const r = rsi([1, 2, 3, 4, 5], 3)
    expect(r.slice(0, 3).every(Number.isNaN)).toBe(true)
    expect(Number.isFinite(r[3])).toBe(true)
  })
  it('is 100 when every change is a gain, 0 when every change is a loss, and 50 when gains and losses are equal', () => {
    expect(rsi([1, 2, 3, 4, 5, 6], 3).at(-1)).toBe(100)
    expect(rsi([6, 5, 4, 3, 2, 1], 3).at(-1)).toBe(0)
    expect(rsi([10, 11, 10, 11, 10, 11, 10], 6)[6]).toBeCloseTo(50, 8)
  })
  it('follows a hand-worked case: gains 2, 2, 0 and losses 0, 0, 1 over n = 3 give 100 − 100 ÷ (1 + (4/3) ÷ (1/3)) = 80', () => {
    expect(rsi([10, 12, 14, 13], 3)[3]).toBeCloseTo(80, 8)
  })
})
describe('MACD', () => {
  it('is zero on a flat series and has the line above zero while rising', () => {
    const flat = macd(new Array<number>(60).fill(10), 3, 6, 3)
    expect(flat.at(-1)).toEqual({ line: 0, signal: 0, hist: 0 })
    const up = macd(Array.from({ length: 60 }, (_, i) => 10 + i), 3, 6, 3).at(-1)
    expect(up?.line).toBeGreaterThan(0)
  })
  it('is NaN until the slow average, then the signal, are seeded', () => {
    const m = macd(Array.from({ length: 30 }, (_, i) => i), 3, 6, 3)
    expect(Number.isNaN(m[4]?.line)).toBe(true)
    expect(Number.isFinite(m[5]?.line)).toBe(true)
    expect(Number.isNaN(m[5]?.signal)).toBe(true)
    expect(Number.isFinite(m[7]?.signal)).toBe(true)
  })
})
describe('stochastic', () => {
  it('reads 100 at the highest high of the window, 0 at the lowest low, and 50 for a flat range', () => {
    const bars = [bar(0, 1, 2, 0, 1), bar(1, 1, 3, 0, 1), bar(2, 1, 4, 0, 4), bar(3, 1, 4, 0, 0)]
    expect(stochastic(bars, 3, 1)[2]?.k).toBe(100)
    expect(stochastic(bars, 3, 1)[3]?.k).toBe(0)
    expect(stochastic([bar(0, 5, 5, 5, 5), bar(1, 5, 5, 5, 5)], 2, 1)[1]?.k).toBe(50)
  })
  it('averages %K into %D over d bars, and is NaN before there are enough', () => {
    const bars = [bar(0, 1, 2, 0, 1), bar(1, 1, 3, 0, 3), bar(2, 1, 4, 0, 4), bar(3, 1, 4, 0, 2)]
    const s = stochastic(bars, 2, 2)
    expect(Number.isNaN(s[1]?.d)).toBe(true)
    expect(s[2]?.d).toBeCloseTo(((s[1]?.k ?? 0) + (s[2]?.k ?? 0)) / 2, 8)
  })
})
describe('ADX', () => {
  it('is NaN until 2n bars, and strong with the plus line leading in a steady climb', () => {
    const climb = line(Array.from({ length: 60 }, (_, i) => 100 + i * 2))
    const a = adx(climb, 5)
    expect(Number.isNaN(a[8]?.adx)).toBe(true)
    const end = a.at(-1)
    expect(end?.adx).toBeGreaterThan(50)
    expect(end?.plus).toBeGreaterThan(end?.minus ?? 0)
  })
  it('has the minus line leading in a steady fall, and little strength in a flat market', () => {
    const fall = adx(line(Array.from({ length: 60 }, (_, i) => 200 - i * 2)), 5).at(-1)
    expect(fall?.minus).toBeGreaterThan(fall?.plus ?? 0)
    const chop = adx(line(Array.from({ length: 80 }, (_, i) => 100 + (i % 2 === 0 ? 1 : -1))), 5).at(-1)
    expect(chop?.adx).toBeLessThan(25)
  })
})
