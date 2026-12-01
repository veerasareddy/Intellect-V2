import fc from 'fast-check'
import { describe, expect, it } from 'vitest'
import { fmtMoney, fmtPx, minorUnits, mul, parsePx, pxToNumber, toPx } from '../contract/money'
import { contractFor, contractShort, exposureKey, formatContractId, parseContractId, type ContractKey } from '../contract/contractId'
import { isOnTick, roundToTick, tickFor } from '../contract/tick'
import { INSTRUMENTS } from '../fixtures/instruments'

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

const key = (over: Partial<ContractKey> = {}): ContractKey =>
  ({ market: null, optionClass: 'SPXW', underlying: 'SPX', expiry: '20261112', strike: parsePx('5900'), right: 'C', ...over })

describe('ContractId (REQ-A-015, T-A-015, 05 §1)', () => {
  it('formats and parses the canonical CLASS:UNDERLYING:YYYYMMDD:STRIKE:RIGHT form', () => {
    expect(formatContractId(key())).toBe('SPXW:SPX:20261112:5900:C')
    expect(parseContractId('SPXW:SPX:20261112:5900:C')).toEqual({ ...key(), symbol: 'SPX' })
  })

  it('names the exact futures month for a futures option, and derives the instrument root', () => {
    const id = formatContractId(key({ optionClass: 'EW', underlying: 'ES.202612' }))
    expect(id).toBe('EW:ES.202612:20261112:5900:C')
    expect(parseContractId(id).symbol).toBe('ES')
  })

  it('keeps half strikes without trailing zeros', () => {
    expect(formatContractId(key({ optionClass: 'QQQ', underlying: 'QQQ', strike: parsePx('507.5'), right: 'P' }))).toBe('QQQ:QQQ:20261112:507.5:P')
  })

  it('rejects the legacy four-part form and other malformed ids', () => {
    for (const bad of ['SPX:20261112:5900:C', 'SPXW:SPX:2026111:5900:C', 'SPXW:SPX:20261112:5900:X', 'SPXW:SPX:20261112::C', 'spx', ''])
      expect(() => parseContractId(bad)).toThrow()
  })

  it('round-trips random contracts', () => {
    fc.assert(fc.property(
      fc.constantFrom('SPX', 'SPY', 'ES', 'NQ', 'QQQ', 'IWM'),
      fc.integer({ min: 1, max: 40000 }), fc.boolean(), fc.constantFrom('C', 'P'),
      (symbol, k, half, right) => {
        const inst = INSTRUMENTS[symbol]!
        const id = contractFor(inst, '20261112', parsePx(String(k)) + (half ? 500_000 : 0), right as 'C' | 'P')
        expect(formatContractId(parseContractId(id))).toBe(id)
        expect(parseContractId(id).symbol).toBe(symbol)
      }))
  })
})

describe('stable identity across markets (05 §1b, T-GLB-002)', () => {
  it('writes every non-US market with its MIC prefix, always, and leaves US ids unprefixed', () => {
    // Illustration only: no non-US market exists. This proves the identity rule, not a market.
    const eu = formatContractId(key({ market: 'XEUR', optionClass: 'ODAX', underlying: 'DAX', strike: parsePx('19500') }))
    expect(eu).toBe('XEUR/ODAX:DAX:20261112:19500:C')
    expect(parseContractId(eu).market).toBe('XEUR')
    expect(formatContractId(key())).toBe('SPXW:SPX:20261112:5900:C')
  })

  it('keeps two markets that share a class code distinct, and the US id unchanged', () => {
    const us = formatContractId(key({ optionClass: 'XYZ', underlying: 'XYZ' }))
    const other = formatContractId(key({ market: 'XEUR', optionClass: 'XYZ', underlying: 'XYZ' }))
    expect(us).toBe('XYZ:XYZ:20261112:5900:C')
    expect(other).not.toBe(us)
    expect(parseContractId(us).market).toBeNull()
    expect(parseContractId(other).market).toBe('XEUR')
  })

  it('builds every registry instrument as an unprefixed US contract with its own class and underlying', () => {
    expect(contractFor(INSTRUMENTS.SPX!, '20261112', parsePx('5900'), 'C')).toBe('SPXW:SPX:20261112:5900:C')
    expect(contractFor(INSTRUMENTS.ES!, '20261112', parsePx('5900'), 'P')).toBe('EW:ES.202612:20261112:5900:P')
    for (const inst of Object.values(INSTRUMENTS)) expect(inst.identityPrefix).toBeNull()
  })

  it('does not change an identity when the routing venue changes', () => {
    const id = contractFor(INSTRUMENTS.SPX!, '20261112', parsePx('5900'), 'C')
    for (const venue of ['ibkr', 'tastytrade', 'sim']) expect(exposureKey(venue, 'paper', 'A1', id).endsWith(`:${id}`)).toBe(true)
  })

  it('shows a short label from the identity', () => {
    expect(contractShort('SPXW:SPX:20261112:5900:C')).toBe('SPX 5900C')
    expect(contractShort('EW:ES.202612:20261112:5900:P')).toBe('ES 5900P')
  })
})

describe('ExposureKey carries the environment (05 §1, R02)', () => {
  const id = 'SPXW:SPX:20261112:5900:C'

  it('is venue:environment:account:ContractId', () => {
    expect(exposureKey('ibkr', 'paper', 'DU1234567', id)).toBe('ibkr:paper:DU1234567:SPXW:SPX:20261112:5900:C')
  })

  it('makes the same account text in paper and live two different exposures', () => {
    expect(exposureKey('ibkr', 'paper', 'DU1', id)).not.toBe(exposureKey('ibkr', 'live', 'DU1', id))
  })
})

describe('currency-aware money (05 §2, REQ-GLB-003)', () => {
  it('shows the currency instead of assuming dollars', () => {
    expect(fmtMoney(parsePx('9035'), 'USD')).toBe('$9,035.00')
    expect(fmtMoney(parsePx('9035'), 'EUR')).toBe('€9,035.00')
    expect(fmtMoney(parsePx('-1240.5'), 'USD')).toBe('-$1,240.50')
  })

  it('never mistakes an unfamiliar currency for dollars', () => {
    expect(fmtMoney(parsePx('100'), 'CHF')).toBe('CHF 100.00')
  })

  it("uses a currency's own minor units, and an explicit sign on request", () => {
    expect(minorUnits('JPY')).toBe(0)
    expect(minorUnits('USD')).toBe(2)
    expect(fmtMoney(parsePx('15000'), 'JPY')).toBe('¥15,000')
    expect(fmtMoney(parsePx('10'), 'USD', { sign: true })).toBe('+$10.00')
  })

  it('carries a currency on every instrument in the registry', () => {
    for (const inst of Object.values(INSTRUMENTS)) expect(inst.currency).toMatch(/^[A-Z]{3}$/)
  })
})

describe('time zones are explicit on instruments (05 §3a)', () => {
  it('names the zone of every expiry cut-off and never uses a bare clock time', () => {
    for (const inst of Object.values(INSTRUMENTS)) {
      expect(inst.expiryCutoff.clock).toMatch(/^\d{2}:\d{2}$/)
      expect(inst.expiryCutoff.timeZone).toBe(inst.exchangeTz)
    }
  })

  it('keeps SPX in its own market zone (Chicago), so 15:00 there is 16:00 Eastern', () => {
    expect(spx.exchangeTz).toBe('America/Chicago')
    expect(spx.expiryCutoff).toEqual({ clock: '15:00', timeZone: 'America/Chicago' })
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
