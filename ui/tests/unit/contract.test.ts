import fc from 'fast-check'
import { describe, expect, it } from 'vitest'
import { fmtPx, mul, parsePx, pxToNumber, toPx } from '../../src/contract/money'
import { formatContractId, parseContractId } from '../../src/contract/contractId'
import { isOnTick, roundToTick, tickFor } from '../../src/contract/tick'
import { INSTRUMENTS } from '../../src/mock/fixtures/instruments'

const spx = INSTRUMENTS.SPX!
const es = INSTRUMENTS.ES!

describe('fixed-point money (REQ-A-016)', () => {
  it('parses and formats decimal strings exactly', () => {
    expect(parsePx('4.25')).toBe(4_250_000)
    expect(fmtPx(parsePx('2.40'))).toBe('2.40')
    expect(fmtPx(parsePx('-1240'))).toBe('-1240.00')
    expect(fmtPx(parsePx('0.000001'), 6)).toBe('0.000001')
  })
  it('rejects non-decimal input', () => {
    expect(() => parsePx('1e3')).toThrow()
    expect(() => parsePx('abc')).toThrow()
  })
  it('multiplies price by integer quantity without drift', () => {
    expect(mul(parsePx('4.20'), 300 * 100)).toBe(parsePx('126000'))
  })
  it('round-trips any cent value', () => {
    fc.assert(fc.property(fc.integer({ min: -10_000_000, max: 10_000_000 }), (cents) => {
      const px = cents * 10_000
      return parsePx(fmtPx(px)) === px
    }))
  })
  it('toPx converts display numbers once at the edge', () => {
    expect(toPx(4.2)).toBe(4_200_000)
    expect(pxToNumber(4_200_000)).toBe(4.2)
  })
})

describe('ContractId (REQ-A-015, T-A-015)', () => {
  it('formats and parses the canonical form', () => {
    const c = { symbol: 'SPX', expiry: '20261112', strike: parsePx('5900'), right: 'C' as const }
    expect(formatContractId(c)).toBe('SPX:20261112:5900:C')
    expect(parseContractId('SPX:20261112:5900:C')).toEqual(c)
  })
  it('keeps half strikes without trailing zeros', () => {
    expect(formatContractId({ symbol: 'QQQ', expiry: '20261112', strike: parsePx('507.5'), right: 'P' })).toBe('QQQ:20261112:507.5:P')
  })
  it('rejects malformed ids', () => {
    for (const bad of ['SPX:2026111:5900:C', 'SPX:20261112:5900:X', 'SPX:20261112::C', 'spx'])
      expect(() => parseContractId(bad)).toThrow()
  })
  it('round-trips random contracts', () => {
    fc.assert(fc.property(
      fc.constantFrom('SPX', 'SPY', 'ES', 'NQ', 'QQQ', 'IWM'),
      fc.integer({ min: 1, max: 40000 }), fc.boolean(), fc.constantFrom('C', 'P'),
      (symbol, k, half, right) => {
        const c = { symbol, expiry: '20261112', strike: parsePx(String(k)) + (half ? 500_000 : 0), right: right as 'C' | 'P' }
        expect(parseContractId(formatContractId(c))).toEqual(c)
      }))
  })
})

describe('tick grid from registry (REQ-MD-008, T-L-014)', () => {
  it('uses SPX tiers: 0.05 below 3.00, 0.10 at and above', () => {
    expect(tickFor(spx, parsePx('2.95'))).toBe(parsePx('0.05'))
    expect(tickFor(spx, parsePx('3.00'))).toBe(parsePx('0.10'))
  })
  it('never changes an on-tick price (V1 2.40 → 2.35 bug)', () => {
    expect(roundToTick(spx, parsePx('2.40'), 'down')).toBe(parsePx('2.40'))
    expect(roundToTick(spx, parsePx('2.40'), 'up')).toBe(parsePx('2.40'))
  })
  it('snaps a 3% target on 4.00 up to 4.20 on SPX', () => {
    expect(roundToTick(spx, parsePx('4.12'), 'up')).toBe(parsePx('4.20'))
    expect(roundToTick(INSTRUMENTS.SPY!, parsePx('4.12'), 'up')).toBe(parsePx('4.12'))
  })
  it('applies the Tastytrade override for ES', () => {
    expect(tickFor(es, parsePx('3.00'))).toBe(parsePx('0.05'))
    expect(tickFor(es, parsePx('3.00'), 'tastytrade')).toBe(parsePx('0.25'))
  })
  it('rounding always lands on the grid for every instrument', () => {
    fc.assert(fc.property(
      fc.constantFrom(...Object.values(INSTRUMENTS).filter((i) => i.tradeable)),
      fc.integer({ min: 10_000, max: 250_000_000 }), fc.constantFrom('up', 'down') as fc.Arbitrary<'up' | 'down'>,
      (inst, px, dir) => {
        const r = roundToTick(inst, px, dir)
        expect(isOnTick(inst, r)).toBe(true)
        if (dir === 'down') expect(r).toBeLessThanOrEqual(px)
        else expect(r).toBeGreaterThanOrEqual(px)
      }))
  })
})
