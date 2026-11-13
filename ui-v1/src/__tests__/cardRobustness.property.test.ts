/**
 * Properties 8 & 9: Graceful Degradation and Missing Stop/Target Fallback
 * Feature: trader-utility-redesign
 *
 * Property 8: Trade/candidate objects with randomly nulled optional fields
 *   render without throwing and produce valid output with "—" or "partial data".
 *
 * Property 9: null stop → "—" + "No stop configured" + risk "—"
 *             null target → "—" + "No target set"
 *
 * Validates: Requirements 2.5, 3.8, 3.9, 3.10, 9.8
 */
import { describe, it, expect } from 'vitest'
import fc from 'fast-check'

// ── Pure logic extracted from CandidateCard ──

function directionLabel(direction?: string | null, instrumentType?: string | null): string {
  if (instrumentType) {
    const upper = instrumentType.toUpperCase()
    if (upper === 'CALL' || upper === 'PUT') return upper
  }
  if (direction) {
    const upper = direction.toUpperCase()
    if (upper === 'BULLISH') return 'CALL'
    if (upper === 'BEARISH') return 'PUT'
    return upper
  }
  return '—'
}

function candidateHasPartialData(
  partialFlag?: boolean,
  underlyingSymbol?: string | null,
  strategyName?: string | null,
): boolean {
  return partialFlag || (!underlyingSymbol && !strategyName) ? true : false
}

// ── Pure logic extracted from TradeActionCard ──

function fmt(val: number | null | undefined, decimals = 2): string {
  if (val == null) return '—'
  return val.toFixed(decimals)
}

function fmtPnl(val: number | null | undefined): string {
  if (val == null) return '—'
  const sign = val >= 0 ? '+' : ''
  return `${sign}$${val.toFixed(2)}`
}

function formatElapsed(seconds: number | null | undefined): string {
  if (seconds == null) return '—'
  const m = Math.floor(seconds / 60)
  const s = Math.floor(seconds % 60)
  if (m >= 60) {
    const h = Math.floor(m / 60)
    const rm = m % 60
    return `${h}h ${rm}m`
  }
  return `${m}m ${s}s`
}

interface StopTargetResult {
  stopDisplay: string
  stopHint: string | null
  targetDisplay: string
  targetHint: string | null
  riskDisplay: string
}

function computeStopTargetDisplay(
  stopPrice: number | null | undefined,
  targetPrice: number | null | undefined,
  riskRemainingDollars: number | null | undefined,
): StopTargetResult {
  const stopAvailable = stopPrice != null
  const targetAvailable = targetPrice != null

  return {
    stopDisplay: stopAvailable ? fmt(stopPrice) : '—',
    stopHint: stopAvailable ? null : 'No stop configured',
    targetDisplay: targetAvailable ? fmt(targetPrice) : '—',
    targetHint: targetAvailable ? null : 'No target set',
    riskDisplay: stopAvailable && riskRemainingDollars != null ? `$${fmt(riskRemainingDollars)}` : '—',
  }
}

describe('Property 8: Graceful Degradation With Missing Fields', () => {
  const optStr = fc.option(fc.string({ minLength: 1, maxLength: 20 }), { nil: null })
  const optNum = fc.option(fc.double({ min: -1000, max: 10000, noNaN: true }), { nil: null })
  const optInt = fc.option(fc.integer({ min: 0, max: 99999 }), { nil: null })

  it('CandidateCard logic never throws with random nulled fields', () => {
    fc.assert(
      fc.property(
        optStr, optStr, optStr, optStr, optStr,
        (candidateRef, symbol, direction, instrumentType, strategyName) => {
          // These should never throw
          const dir = directionLabel(direction, instrumentType)
          expect(typeof dir).toBe('string')
          expect(dir.length).toBeGreaterThan(0)

          const partial = candidateHasPartialData(false, symbol, strategyName)
          expect(typeof partial).toBe('boolean')
        },
      ),
      { numRuns: 200 },
    )
  })

  it('TradeActionCard formatting never throws with random nulled fields', () => {
    fc.assert(
      fc.property(
        optNum, optNum, optNum, optNum, optNum, optInt,
        (entry, current, pnl, stop, target, elapsed) => {
          expect(typeof fmt(entry)).toBe('string')
          expect(typeof fmt(current)).toBe('string')
          expect(typeof fmtPnl(pnl)).toBe('string')
          expect(typeof fmt(stop)).toBe('string')
          expect(typeof fmt(target)).toBe('string')
          expect(typeof formatElapsed(elapsed)).toBe('string')

          // None of these should produce "[object Object]"
          for (const val of [fmt(entry), fmtPnl(pnl), formatElapsed(elapsed)]) {
            expect(val).not.toContain('[object Object]')
          }
        },
      ),
      { numRuns: 200 },
    )
  })

  it('null fields produce "—" consistently', () => {
    expect(fmt(null)).toBe('—')
    expect(fmt(undefined)).toBe('—')
    expect(fmtPnl(null)).toBe('—')
    expect(fmtPnl(undefined)).toBe('—')
    expect(formatElapsed(null)).toBe('—')
    expect(formatElapsed(undefined)).toBe('—')
  })

  it('partial data flag is set correctly based on field presence', () => {
    // Both missing → partial (component fallback triggers)
    expect(candidateHasPartialData(false, null, null)).toBe(true)
    // Both present, no flag → not partial
    expect(candidateHasPartialData(false, 'ES', 'EMA Retest')).toBe(false)
    // Flag explicitly set → always partial
    expect(candidateHasPartialData(true, 'ES', 'EMA Retest')).toBe(true)
    expect(candidateHasPartialData(true, null, null)).toBe(true)
  })
})

describe('Property 9: Missing Stop/Target Fallback', () => {
  it('null stop → "—" display + "No stop configured" hint + risk "—"', () => {
    fc.assert(
      fc.property(
        fc.option(fc.double({ min: 0.01, max: 5000, noNaN: true }), { nil: null }),
        fc.option(fc.double({ min: 0.01, max: 500, noNaN: true }), { nil: null }),
        (targetPrice, riskDollars) => {
          const result = computeStopTargetDisplay(null, targetPrice, riskDollars)
          expect(result.stopDisplay).toBe('—')
          expect(result.stopHint).toBe('No stop configured')
          // Risk is always "—" when stop is null, regardless of riskDollars
          expect(result.riskDisplay).toBe('—')
        },
      ),
      { numRuns: 200 },
    )
  })

  it('null target → "—" display + "No target set" hint', () => {
    fc.assert(
      fc.property(
        fc.option(fc.double({ min: 0.01, max: 5000, noNaN: true }), { nil: null }),
        fc.option(fc.double({ min: 0.01, max: 500, noNaN: true }), { nil: null }),
        (stopPrice, riskDollars) => {
          const result = computeStopTargetDisplay(stopPrice, null, riskDollars)
          expect(result.targetDisplay).toBe('—')
          expect(result.targetHint).toBe('No target set')
        },
      ),
      { numRuns: 200 },
    )
  })

  it('both stop and target present → no hint messages, values formatted', () => {
    fc.assert(
      fc.property(
        fc.double({ min: 0.01, max: 5000, noNaN: true }),
        fc.double({ min: 0.01, max: 5000, noNaN: true }),
        fc.double({ min: 0.01, max: 500, noNaN: true }),
        (stopPrice, targetPrice, riskDollars) => {
          const result = computeStopTargetDisplay(stopPrice, targetPrice, riskDollars)
          expect(result.stopDisplay).not.toBe('—')
          expect(result.stopHint).toBeNull()
          expect(result.targetDisplay).not.toBe('—')
          expect(result.targetHint).toBeNull()
          expect(result.riskDisplay).not.toBe('—')
        },
      ),
      { numRuns: 200 },
    )
  })

  it('stop present but risk null → risk still shows "—"', () => {
    const result = computeStopTargetDisplay(100.5, 200.0, null)
    expect(result.stopDisplay).not.toBe('—')
    expect(result.riskDisplay).toBe('—')
  })
})
