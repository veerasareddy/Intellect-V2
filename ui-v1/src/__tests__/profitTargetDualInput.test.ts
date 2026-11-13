/**
 * Elite-grade tests for the Profit Target dual-input math.
 *
 * The user has two equivalent ways to specify the target:
 *   • Profit %     — e.g. "+6%"
 *   • Profit $     — e.g. "$500"
 *
 * Both represent the same target.  The math is symmetric:
 *
 *      profit$  = cost × (profitPct / 100)
 *      profitPct = (profit$ / cost) × 100
 *
 * ``cost`` is qty × limitPrice × multiplier, matching the COST card.
 *
 * The exported helpers ``profitDollarsToPct`` and ``pctToProfitDollars``
 * are the only place this conversion happens.  These tests pin them down
 * so the dual-input UI never drifts from the engine's truth.
 */
import { describe, it, expect } from 'vitest'
import fc from 'fast-check'
import {
  profitDollarsToPct,
  pctToProfitDollars,
} from '../components/manual-orders/ScalpPanel'

describe('profitDollarsToPct', () => {
  it('returns 0 when cost is zero', () => {
    expect(profitDollarsToPct(500, 0)).toBe(0)
    expect(profitDollarsToPct(500, -100)).toBe(0)
  })

  it('returns 0 when dollars is zero or negative', () => {
    expect(profitDollarsToPct(0, 5000)).toBe(0)
    expect(profitDollarsToPct(-100, 5000)).toBe(0)
  })

  it('canonical: $500 on $5000 cost = 10%', () => {
    expect(profitDollarsToPct(500, 5000)).toBe(10)
  })

  it('canonical: $300 on $5000 cost = 6%', () => {
    expect(profitDollarsToPct(300, 5000)).toBe(6)
  })

  it('rounds to one decimal place (no UI flicker)', () => {
    // $333 / $5000 = 6.66% → rounded to 6.7
    expect(profitDollarsToPct(333, 5000)).toBe(6.7)
    // $50 / $1000 = 5.0%
    expect(profitDollarsToPct(50, 1000)).toBe(5)
  })

  it('handles small dollar amounts on small cost', () => {
    expect(profitDollarsToPct(95, 4845)).toBeCloseTo(2, 1)  // matches the screenshot
  })

  it('handles large profit % (>100% — fine for cheap options)', () => {
    expect(profitDollarsToPct(2500, 1000)).toBe(250)
  })
})

describe('pctToProfitDollars', () => {
  it('returns 0 when cost is zero', () => {
    expect(pctToProfitDollars(10, 0)).toBe(0)
  })

  it('returns 0 when pct is zero or negative', () => {
    expect(pctToProfitDollars(0, 5000)).toBe(0)
    expect(pctToProfitDollars(-5, 5000)).toBe(0)
  })

  it('canonical: 10% on $5000 cost = $500', () => {
    expect(pctToProfitDollars(10, 5000)).toBe(500)
  })

  it('canonical: 6% on $5000 cost = $300', () => {
    expect(pctToProfitDollars(6, 5000)).toBe(300)
  })

  it('rounds dollars to whole numbers', () => {
    // 6.7% × $4845 = $324.6 → rounds to $325
    expect(pctToProfitDollars(6.7, 4845)).toBe(325)
    // 2% × $4845 = $96.9 → rounds to $97
    expect(pctToProfitDollars(2, 4845)).toBe(97)
  })

  it('handles fractional percent values', () => {
    // 8.5% × $5000 = $425
    expect(pctToProfitDollars(8.5, 5000)).toBe(425)
  })
})

describe('round-trip: % → $ → % stays equivalent', () => {
  it('on canonical values', () => {
    const cost = 5000
    const startPct = 10
    const dollars = pctToProfitDollars(startPct, cost)
    const backToPct = profitDollarsToPct(dollars, cost)
    expect(backToPct).toBe(startPct)
  })

  it('property: integer % values round-trip within rounding tolerance', () => {
    fc.assert(
      fc.property(
        fc.integer({ min: 1, max: 100 }),                    // pct 1-100%
        fc.integer({ min: 100, max: 100_000 }),              // cost $100-$100k
        (pct, cost) => {
          const dollars = pctToProfitDollars(pct, cost)
          const back = profitDollarsToPct(dollars, cost)
          // Two rounding steps in the round trip:
          //   1. ``pctToProfitDollars`` rounds dollars to whole dollars
          //      → max ±0.5 dollar error → ±50/cost percent error
          //   2. ``profitDollarsToPct`` rounds to one decimal place
          //      → ±0.05 percent error
          // Total bound: 0.05 + 50/cost  (plus float epsilon).
          const tolerance = 0.05 + 50 / cost + 1e-9
          return Math.abs(back - pct) <= tolerance
        }
      ),
      { numRuns: 500 }
    )
  })
})

describe('round-trip: $ → % → $ stays close', () => {
  it('on canonical values', () => {
    const cost = 5000
    const startDollars = 500
    const pct = profitDollarsToPct(startDollars, cost)
    const back = pctToProfitDollars(pct, cost)
    // Must be within $1 — the rounding step of pctToProfitDollars
    expect(Math.abs(back - startDollars)).toBeLessThanOrEqual(1)
  })

  it('property: $ amounts round-trip within rounding tolerance', () => {
    fc.assert(
      fc.property(
        fc.integer({ min: 10, max: 50_000 }),                // dollars
        fc.integer({ min: 100, max: 100_000 }),              // cost
        (dollars, cost) => {
          if (dollars > cost) return true  // skip impossible (>100% profit needs separate handling)
          const pct = profitDollarsToPct(dollars, cost)
          const back = pctToProfitDollars(pct, cost)
          // Tolerance: 0.1% of cost (rounding error is bounded by the
          // one-decimal rounding step in profitDollarsToPct)
          return Math.abs(back - dollars) <= Math.max(2, cost * 0.001)
        }
      ),
      { numRuns: 500 }
    )
  })
})

// ═══════════════════════════════════════════════════════════════════════════
// Realistic scenarios from the actual UI
// ═══════════════════════════════════════════════════════════════════════════

describe('realistic UI scenarios', () => {
  it('SCALPER use case: $500 target on $5,000 capital → 10%', () => {
    // User types $500 in profit-$ input → UI displays 10%
    const cost = 5000
    const dollars = 500
    const derivedPct = profitDollarsToPct(dollars, cost)
    expect(derivedPct).toBe(10)
  })

  it('SCALPER use case: 6% target on $5,000 → $300', () => {
    // User clicks 6% preset → UI displays $300
    expect(pctToProfitDollars(6, 5000)).toBe(300)
  })

  it('user changes qty: $ amount must re-derive % to keep $ stable', () => {
    // User typed "$500", initial cost = $5,000 → 10%
    // User bumps qty: cost = $7,500
    // System should re-derive: 500 / 7500 = 6.67%
    const oldCost = 5000
    const newCost = 7500
    const targetDollars = 500

    const oldPct = profitDollarsToPct(targetDollars, oldCost)  // 10
    const newPct = profitDollarsToPct(targetDollars, newCost)  // 6.7

    expect(oldPct).toBe(10)
    expect(newPct).toBeCloseTo(6.7, 1)
    expect(newPct).toBeLessThan(oldPct)  // sanity: cheaper % for same $ on bigger cost
  })

  it('zero-cost edge case (no qty selected): % = 0, $ disabled', () => {
    expect(profitDollarsToPct(500, 0)).toBe(0)
    expect(pctToProfitDollars(10, 0)).toBe(0)
  })
})
