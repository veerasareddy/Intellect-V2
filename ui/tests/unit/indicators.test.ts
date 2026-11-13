import { describe, expect, it } from 'vitest'
import { BarBuilder } from '../../src/mock/engine/bars'
import { blackScholes } from '../../src/mock/engine/bs'
import { atr, ema, heikinAshi, moxy, moxyState, sma, type Bar } from '../../src/mock/engine/indicators'
import { Rng } from '../../src/mock/engine/rng'

const bar = (t: number, o: number, h: number, l: number, c: number): Bar => ({ t, o, h, l, c, origin: 'live' })

describe('indicator library golden values (REQ-MD-009)', () => {
  // Hand-computed reference values. Phase 2 replaces these with values captured from V1.
  it('EMA is SMA-seeded (TOS ExpAverage)', () => {
    const e = ema([1, 2, 3, 4, 5, 6], 3)
    expect(e.slice(0, 2).every(Number.isNaN)).toBe(true)
    expect(e[2]).toBeCloseTo(2, 12)      // SMA(1,2,3)
    expect(e[3]).toBeCloseTo(3, 12)      // 0.5*4 + 0.5*2
    expect(e[5]).toBeCloseTo(5, 12)
  })
  it('SMA over a window', () => {
    expect(sma([2, 4, 6, 8], 2).slice(1)).toEqual([3, 5, 7])
  })
  it('Heikin-Ashi first and second bar', () => {
    const ha = heikinAshi([bar(0, 10, 12, 9, 11), bar(1, 11, 13, 10, 12)])
    expect(ha[0]!.c).toBeCloseTo(10.5); expect(ha[0]!.o).toBeCloseTo(10.5)
    expect(ha[1]!.o).toBeCloseTo(10.5); expect(ha[1]!.c).toBeCloseTo(11.5)
  })
  it('ATR uses Wilder smoothing after a simple seed', () => {
    const bars = [bar(0, 1, 2, 0, 1), bar(1, 1, 3, 1, 2), bar(2, 2, 2, 1, 1)]
    const a = atr(bars, 2)
    expect(a[1]).toBeCloseTo((2 + 2) / 2)
    expect(a[2]).toBeCloseTo((2 * 1 + 1) / 2)
  })
  it('Moxy states: rising series is MOM bull, above zero', () => {
    const bars: Bar[] = []
    for (let i = 0; i < 120; i++) { const c = 10 + i * 0.05 + (i > 100 ? (i - 100) * 0.08 : 0); bars.push(bar(i, c - 0.02, c + 0.05, c - 0.05, c)) }
    const st = moxyState(moxy(bars))!
    expect(st.aboveZero).toBe(true)
    expect(st.momBull).toBe(true)
  })
})

describe('bar building (REQ-MD-005, REQ-MD-006)', () => {
  it('builds 5m directly from marks, not from 2m bars', () => {
    const b2 = new BarBuilder(120), b5 = new BarBuilder(300)
    const t0 = Date.UTC(2026, 10, 12, 15, 0, 0)
    // a spike at 10:04:30 belongs to 5m bar 10:00 but to 2m bar 10:04
    const marks: [number, number][] = [[0, 4], [60, 4.1], [270, 6], [299, 4.2], [301, 4.3], [420, 4.4], [601, 4.5]]
    for (const [s, px] of marks) { b2.mark(px, t0 + s * 1000); b5.mark(px, t0 + s * 1000) }
    const fiveMin0 = b5.bars.find((b) => b.t === t0)!
    expect(fiveMin0.h).toBe(6)
    expect(fiveMin0.c).toBe(4.2)
    const twoMin4 = b2.bars.find((b) => b.t === t0 + 240_000)!
    expect(twoMin4.h).toBe(6)
    expect(twoMin4.c).toBe(4.3) // 2m bar 10:04–10:06 also holds the 10:05:01 mark
  })
  it('merge precedence: live beats vendor history beats snapshot', () => {
    const b = new BarBuilder(120)
    b.seed([{ ...bar(1, 1, 1, 1, 1), origin: 'snapshot' }])
    b.seed([{ ...bar(1, 2, 2, 2, 2), origin: 'vendor_hist' }])
    expect(b.bars[0]!.c).toBe(2)
    b.seed([{ ...bar(1, 3, 3, 3, 3), origin: 'snapshot' }])
    expect(b.bars[0]!.c).toBe(2)
    b.seed([{ ...bar(1, 4, 4, 4, 4), origin: 'live' }])
    expect(b.bars[0]!.c).toBe(4)
  })
})

describe('determinism and pricing (REQ-MOCK-003)', () => {
  it('same seed gives the same sequence', () => {
    const a = new Rng(42), b = new Rng(42)
    for (let i = 0; i < 100; i++) expect(a.next()).toBe(b.next())
  })
  it('Black-Scholes: ATM call delta near 0.5, put-call parity holds', () => {
    const c = blackScholes(5900, 5900, 1 / 365, 0.15, 'C'), p = blackScholes(5900, 5900, 1 / 365, 0.15, 'P')
    expect(c.delta).toBeGreaterThan(0.45); expect(c.delta).toBeLessThan(0.56)
    const parity = c.price - p.price - (5900 - 5900 * Math.exp(-0.04 / 365))
    expect(Math.abs(parity)).toBeLessThan(1e-6)
  })
})
