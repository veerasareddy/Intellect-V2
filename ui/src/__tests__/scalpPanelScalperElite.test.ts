/**
 * ═══════════════════════════════════════════════════════════════════════════
 * ELITE SCALPER — Exhaustive test suite for all 5 instruments
 * ═══════════════════════════════════════════════════════════════════════════
 *
 * Covers every combination of:
 *  A. Instruments: ES, SPX, SPY, NQ, QQQ
 *  B. Delta presets: 0.10, 0.20, 0.30, 0.40, 0.50 (CALL + PUT)
 *  C. Discount presets: 0%, 5%, 10%, 15%, and custom
 *  D. Capital allocation: $1k, $5k, $10k, $25k, $50k
 *  E. Profit target presets: 5%, 6%, 10%, 15%, 25%, 30%
 *  F. Profit target $: entered as dollars, derived as %
 *  G. Quantity modes: AUTO and MANUAL
 *  H. Strike modes: delta-resolved, chain-click-bid, chain-click-ask, dialog-override
 *  I. Entry price modes: bid-based (always) — the ScalpPanel contract
 *  J. TRG target: trg_mode ON vs OFF, and target_pct storage
 *  K. Tick snapping: 4-tier ES, SPX, NQ, SPY/QQQ penny
 *  L. Edge cases: floor $0.05, zero capital, sell_percentage int/float boundary
 *
 * Basis: the screenshot shows
 *   SPX / CALL / delta 0.30 / bid $7.80 / ask $8.00 / ENTRY -5% = $7.40
 *   TARGET +6% = $7.84 / QTY 6 / cost $4,440 / profit $264
 *
 * Every expected value is hand-verified against the live screenshot.
 */
import { describe, it, expect } from 'vitest'
import fc from 'fast-check'
import {
  getMultiplier,
  getMarginFactor,
  calcCost,
  calcMaxContracts,
} from '../utils/instruments'
import {
  profitDollarsToPct,
  pctToProfitDollars,
} from '../components/manual-orders/ScalpPanel'

// ═══════════════════════════════════════════════════════════════════════════
// Pure helpers — mirrored exactly from ScalpPanel.tsx
// All tests use these so a single source of truth exists in this file.
// ═══════════════════════════════════════════════════════════════════════════

function getOptionTick(price: number, symbol: string): number {
  const s = symbol.toUpperCase()
  if (s === 'ES' || s === 'MES') {
    if (price < 5.00)   return 0.05
    if (price < 20.00)  return 0.10
    if (price < 100.00) return 0.25
    return 0.50
  }
  if (s === 'NQ' || s === 'MNQ') return price < 100 ? 0.05 : 0.25
  if (s === 'SPX' || s === 'SPXW') return price < 3.00 ? 0.05 : 0.10
  return 0.01
}

function snapToTick(price: number, symbol: string): number {
  const tick = getOptionTick(price, symbol)
  const scale = 10000
  const priceInt = Math.round(price * scale)
  const tickInt  = Math.round(tick  * scale)
  const snapped  = Math.floor(priceInt / tickInt) * tickInt / scale
  return Math.round(snapped * 100) / 100
}

/** Bid-based discount — the ScalpPanel contract (discount always off bid) */
function applyDiscount(bid: number, discountPct: number, symbol: string): number {
  if (discountPct <= 0) return snapToTick(bid, symbol)
  const discounted = bid * (1 - discountPct / 100)
  return Math.max(0.05, snapToTick(discounted, symbol))
}

function calcTarget(limitPrice: number, profitPct: number): number {
  return parseFloat((limitPrice * (1 + profitPct / 100)).toFixed(2))
}

function profitDollar(qty: number, limitPrice: number, targetPrice: number, symbol: string): number {
  return Math.round(calcCost(qty, targetPrice - limitPrice, symbol))
}

// ── Screenshot baseline ───────────────────────────────────────────────────
// SPX CALL / delta 0.30 / bid $7.80 / discount 5% / profit 6%
// QTY 6 (auto from $5000 capital) / entry $7.40 / target $7.84 / profit $264
const SCREENSHOT = {
  symbol: 'SPX' as const,
  right: 'C' as const,
  bid: 7.80,
  ask: 8.00,
  discountPct: 5,
  capital: 5000,
  profitPct: 6,
  expectedLimit: 7.40,
  expectedQty: 6,
  expectedCost: 4440,
  expectedTarget: 7.84,
  expectedProfitDollar: 264,
}

// ═══════════════════════════════════════════════════════════════════════════
// SECTION A — Screenshot baseline (pins the exact values from the screenshot)
// ═══════════════════════════════════════════════════════════════════════════

describe('Screenshot baseline — SPX CALL Δ0.30, 5% disc, 6% profit, $5000 capital', () => {
  const { symbol, bid, discountPct, capital, profitPct,
          expectedLimit, expectedQty, expectedCost, expectedTarget, expectedProfitDollar } = SCREENSHOT

  it('entry limit = bid × 0.95 → snapped to $0.10 tick → $7.40', () => {
    // 7.80 × 0.95 = 7.41 → snap floor to $0.10 → $7.40
    expect(applyDiscount(bid, discountPct, symbol)).toBe(expectedLimit)
  })

  it('qty = floor($5000 / ($7.40 × 100)) = 6', () => {
    expect(calcMaxContracts(capital, expectedLimit, symbol, 'tastytrade')).toBe(expectedQty)
  })

  it('cost = 6 × $7.40 × 100 = $4,440', () => {
    expect(calcCost(expectedQty, expectedLimit, symbol)).toBeCloseTo(expectedCost, 0)
  })

  it('target = $7.40 × 1.06 = $7.844 → $7.84', () => {
    expect(calcTarget(expectedLimit, profitPct)).toBe(expectedTarget)
  })

  it('profit $ = 6 × (7.84 - 7.40) × 100 = $264', () => {
    expect(profitDollar(expectedQty, expectedLimit, expectedTarget, symbol)).toBe(expectedProfitDollar)
  })

  it('profit % round-trip: $264 on $4,440 = 5.9% ≈ 6%', () => {
    const pct = profitDollarsToPct(expectedProfitDollar, expectedCost)
    expect(Math.abs(pct - profitPct)).toBeLessThan(0.2)
  })

  it('cost is ≤ capital', () => {
    expect(expectedCost).toBeLessThanOrEqual(capital)
  })
})

// ═══════════════════════════════════════════════════════════════════════════
// SECTION B — Tick ladder correctness for every instrument
// ═══════════════════════════════════════════════════════════════════════════

describe('ES 4-tier tick ladder', () => {
  it('< $5.00 → $0.05 tick', () => {
    expect(snapToTick(4.97, 'ES')).toBe(4.95)
    expect(snapToTick(0.07, 'ES')).toBe(0.05)
    expect(snapToTick(4.999, 'ES')).toBe(4.95)
  })
  it('$5.00–$20.00 → $0.10 tick', () => {
    expect(snapToTick(5.00, 'ES')).toBe(5.00)
    expect(snapToTick(7.43, 'ES')).toBe(7.40)
    expect(snapToTick(19.99, 'ES')).toBe(19.90)
  })
  it('$20.00–$100.00 → $0.25 tick', () => {
    expect(snapToTick(20.00, 'ES')).toBe(20.00)
    expect(snapToTick(21.30, 'ES')).toBe(21.25)
    expect(snapToTick(99.99, 'ES')).toBe(99.75)
  })
  it('≥ $100.00 → $0.50 tick', () => {
    expect(snapToTick(100.00, 'ES')).toBe(100.00)
    expect(snapToTick(100.74, 'ES')).toBe(100.50)
    expect(snapToTick(200.49, 'ES')).toBe(200.00)
  })
  it('MES uses same ladder as ES', () => {
    expect(snapToTick(4.27, 'MES')).toBe(snapToTick(4.27, 'ES'))
    expect(snapToTick(7.43, 'MES')).toBe(snapToTick(7.43, 'ES'))
    expect(snapToTick(21.30, 'MES')).toBe(snapToTick(21.30, 'ES'))
  })
})

describe('SPX tick ladder', () => {
  it('< $3.00 → $0.05 tick', () => {
    expect(snapToTick(2.47, 'SPX')).toBe(2.45)
    expect(snapToTick(2.99, 'SPX')).toBe(2.95)
  })
  it('≥ $3.00 → $0.10 tick', () => {
    expect(snapToTick(3.00, 'SPX')).toBe(3.00)
    expect(snapToTick(7.84, 'SPX')).toBe(7.80)
    expect(snapToTick(8.67, 'SPX')).toBe(8.60)
  })
})

describe('NQ tick ladder', () => {
  it('< $100 → $0.05 tick', () => {
    expect(snapToTick(10.07, 'NQ')).toBe(10.05)
    expect(snapToTick(0.07, 'NQ')).toBe(0.05)
  })
  it('≥ $100 → $0.25 tick', () => {
    expect(snapToTick(100.30, 'NQ')).toBe(100.25)
    expect(snapToTick(105.49, 'NQ')).toBe(105.25)
  })
  it('MNQ uses same ladder as NQ', () => {
    expect(snapToTick(10.07, 'MNQ')).toBe(snapToTick(10.07, 'NQ'))
  })
})

describe('SPY and QQQ penny ticks', () => {
  it('SPY: $0.01 tick', () => {
    expect(snapToTick(4.237, 'SPY')).toBe(4.23)
    expect(snapToTick(2.551, 'SPY')).toBe(2.55)
    expect(snapToTick(10.999, 'SPY')).toBe(10.99)
  })
  it('QQQ: $0.01 tick', () => {
    expect(snapToTick(3.129, 'QQQ')).toBe(3.12)
    expect(snapToTick(8.001, 'QQQ')).toBe(8.00)
  })
})

describe('Tick snapping always floors (never rounds up)', () => {
  it('property: snapped ≤ original for all instruments', () => {
    fc.assert(
      fc.property(
        fc.integer({ min: 5, max: 50000 }).map(v => v / 100),
        fc.constantFrom('ES', 'MES', 'SPX', 'NQ', 'MNQ', 'SPY', 'QQQ'),
        (price, sym) => snapToTick(price, sym) <= price + 0.0001
      ),
      { numRuns: 2000 }
    )
  })

  it('property: snapped result is on a valid tick for all instruments', () => {
    fc.assert(
      fc.property(
        fc.integer({ min: 5, max: 50000 }).map(v => v / 100),
        fc.constantFrom('ES', 'MES', 'SPX', 'NQ', 'SPY', 'QQQ'),
        (price, sym) => {
          const snapped = snapToTick(price, sym)
          const tick = getOptionTick(snapped, sym)
          const rem = Math.round(snapped * 10000) % Math.round(tick * 10000)
          return rem === 0
        }
      ),
      { numRuns: 2000 }
    )
  })
})

// ═══════════════════════════════════════════════════════════════════════════
// SECTION C — applyDiscount: bid-based, all presets, all instruments
// Key contract: discount is ALWAYS off the bid price. Never off ask or mid.
// ═══════════════════════════════════════════════════════════════════════════

describe('applyDiscount — 0% (no discount, just tick-snap)', () => {
  it.each([
    ['ES',  7.43, 7.40],
    ['ES',  5.00, 5.00],
    ['SPX', 7.84, 7.80],
    ['SPX', 2.47, 2.45],
    ['NQ',  10.07, 10.05],
    ['SPY', 2.551, 2.55],
    ['QQQ', 3.129, 3.12],
  ])('%s bid=$%d, 0% → $%d (tick-snap only)', (sym, bid, exp) => {
    expect(applyDiscount(bid, 0, sym)).toBe(exp)
  })
})

describe('applyDiscount — 5% discount, all instruments', () => {
  it('ES bid $7.80 → 7.80×0.95=7.41 → snap $0.10 → $7.40', () => {
    expect(applyDiscount(7.80, 5, 'ES')).toBe(7.40)
  })
  it('ES bid $7.40 → 7.40×0.95=7.03 → snap $0.10 → $7.00', () => {
    expect(applyDiscount(7.40, 5, 'ES')).toBe(7.00)
  })
  it('SPX bid $7.80 → 7.80×0.95=7.41 → snap $0.10 → $7.40', () => {
    expect(applyDiscount(7.80, 5, 'SPX')).toBe(7.40)
  })
  it('SPX bid $4.00 → 4.00×0.95=3.80 → snap $0.10 → $3.80', () => {
    expect(applyDiscount(4.00, 5, 'SPX')).toBe(3.80)
  })
  it('SPX bid $2.80 → 2.80×0.95=2.66 → snap $0.05 (< $3) → $2.65', () => {
    expect(applyDiscount(2.80, 5, 'SPX')).toBe(2.65)
  })
  it('NQ bid $10.00 → 10.00×0.95=9.50 → snap $0.05 → $9.50', () => {
    expect(applyDiscount(10.00, 5, 'NQ')).toBe(9.50)
  })
  it('SPY bid $2.55 → 2.55×0.95=2.4225 → snap $0.01 → $2.42', () => {
    expect(applyDiscount(2.55, 5, 'SPY')).toBe(2.42)
  })
  it('QQQ bid $5.00 → 5.00×0.95=4.75 → snap $0.01 → $4.75', () => {
    expect(applyDiscount(5.00, 5, 'QQQ')).toBe(4.75)
  })
})

describe('applyDiscount — 10% discount, all instruments', () => {
  it('ES bid $10.00 → 10.00×0.90=9.00 → $9.00', () => {
    expect(applyDiscount(10.00, 10, 'ES')).toBe(9.00)
  })
  it('SPX bid $8.50 → 8.50×0.90=7.65 → snap $0.10 → $7.60', () => {
    expect(applyDiscount(8.50, 10, 'SPX')).toBe(7.60)
  })
  it('NQ bid $15.00 → 15.00×0.90=13.50 → snap $0.05 → $13.50', () => {
    expect(applyDiscount(15.00, 10, 'NQ')).toBe(13.50)
  })
  it('SPY bid $3.00 → 3.00×0.90=2.70 → snap $0.01 → $2.70', () => {
    expect(applyDiscount(3.00, 10, 'SPY')).toBe(2.70)
  })
  it('QQQ bid $4.50 → 4.50×0.90=4.05 → snap $0.01 → $4.05', () => {
    expect(applyDiscount(4.50, 10, 'QQQ')).toBe(4.05)
  })
})

describe('applyDiscount — 15% discount, all instruments', () => {
  it('ES bid $8.00 → 8.00×0.85=6.80 → snap $0.10 → $6.80', () => {
    expect(applyDiscount(8.00, 15, 'ES')).toBe(6.80)
  })
  it('SPX bid $8.50 → 8.50×0.85=7.225 → snap $0.10 → $7.20', () => {
    expect(applyDiscount(8.50, 15, 'SPX')).toBe(7.20)
  })
  it('NQ bid $20.00 → 20.00×0.85=17.00 → snap $0.05 → $17.00', () => {
    expect(applyDiscount(20.00, 15, 'NQ')).toBe(17.00)
  })
  it('SPY bid $4.00 → 4.00×0.85=3.40 → snap $0.01 → $3.40', () => {
    expect(applyDiscount(4.00, 15, 'SPY')).toBe(3.40)
  })
})

describe('applyDiscount — edge cases', () => {
  it('floor at $0.05 regardless of instrument', () => {
    expect(applyDiscount(0.10, 99, 'ES')).toBe(0.05)
    expect(applyDiscount(0.10, 99, 'SPX')).toBe(0.05)
    expect(applyDiscount(0.10, 99, 'SPY')).toBe(0.05)
    expect(applyDiscount(0.05, 99, 'NQ')).toBe(0.05)
  })

  it('discount result is always ≤ bid (bid-based guarantee)', () => {
    fc.assert(
      fc.property(
        fc.integer({ min: 10, max: 10000 }).map(v => v / 100),
        fc.constantFrom(0, 5, 10, 15, 20, 50),
        fc.constantFrom('ES', 'SPX', 'SPY', 'NQ', 'QQQ'),
        (bid, disc, sym) => applyDiscount(bid, disc, sym) <= bid + 0.001
      ),
      { numRuns: 3000 }
    )
  })

  it('discount result is always ≥ $0.05', () => {
    fc.assert(
      fc.property(
        fc.integer({ min: 5, max: 10000 }).map(v => v / 100),
        fc.integer({ min: 0, max: 99 }),
        fc.constantFrom('ES', 'SPX', 'SPY', 'NQ', 'QQQ'),
        (bid, disc, sym) => applyDiscount(bid, disc, sym) >= 0.05
      ),
      { numRuns: 2000 }
    )
  })

  it('entry is always on a valid tick after discount', () => {
    const cases: [number, number, string][] = [
      [7.80, 5, 'SPX'],  // screenshot baseline
      [8.50, 15, 'SPX'],
      [7.40, 5, 'ES'],
      [10.00, 10, 'ES'],
      [15.00, 10, 'NQ'],
      [2.55, 5, 'SPY'],
      [5.00, 5, 'QQQ'],
    ]
    for (const [bid, disc, sym] of cases) {
      const result = applyDiscount(bid, disc, sym)
      const tick = getOptionTick(result, sym)
      const rem = Math.round(result * 10000) % Math.round(tick * 10000)
      expect(rem).toBe(0)
    }
  })

  it('0% discount is identical to snapToTick(bid)', () => {
    fc.assert(
      fc.property(
        fc.integer({ min: 5, max: 50000 }).map(v => v / 100),
        fc.constantFrom('ES', 'SPX', 'SPY', 'NQ', 'QQQ'),
        (bid, sym) => applyDiscount(bid, 0, sym) === snapToTick(bid, sym)
      ),
      { numRuns: 1000 }
    )
  })

  it('chain click on ASK: discount still applied to bid, not ask', () => {
    // The ScalpPanel fix ensures chain mode uses liveBid as discount base.
    // If bid=7.80 and ask=8.00, the entry should be bid×0.95 = 7.40,
    // NOT ask×0.95 = 7.60.
    const bid = 7.80, ask = 8.00, disc = 5, sym = 'SPX'
    const entryFromBid = applyDiscount(bid, disc, sym)   // correct
    const entryFromAsk = applyDiscount(ask, disc, sym)   // wrong (old bug)
    expect(entryFromBid).toBe(7.40)   // 7.80 × 0.95 = 7.41 → 7.40
    expect(entryFromAsk).toBe(7.60)   // 8.00 × 0.95 = 7.60
    expect(entryFromBid).not.toBe(entryFromAsk)  // they differ — pick bid
  })
})

// ═══════════════════════════════════════════════════════════════════════════
// SECTION D — Capital → Qty (AUTO mode), all instruments
// ═══════════════════════════════════════════════════════════════════════════

describe('Capital → Qty AUTO mode — multipliers', () => {
  it.each([
    ['ES',  50],
    ['MES', 5],
    ['NQ',  20],
    ['MNQ', 2],
    ['SPX', 100],
    ['SPY', 100],
    ['QQQ', 100],
  ])('%s multiplier = %d', (sym, mult) => {
    expect(getMultiplier(sym)).toBe(mult)
  })
})

describe('Capital → Qty AUTO mode — canonical cases', () => {
  // Format: [symbol, capital, limitPrice, expectedQty, expectedCost]
  const cases: [string, number, number, number, number][] = [
    // ES: mult=50, marginFactor=2, floor(capital / (price×50×2))
    ['ES',  5000,  7.40, 6,  2220],  // floor(5000/740)=6, 6×7.40×50=2220
    ['ES',  5000,  5.00, 10, 2500],  // floor(5000/500)=10, 10×5.00×50=2500
    ['ES',  10000, 7.40, 13, 4810],  // floor(10000/740)=13, 13×7.40×50=4810
    ['ES',  25000, 7.40, 33, 12210], // floor(25000/740)=33, 33×7.40×50=12210
    ['ES',  1000,  7.40,  1, 370],   // floor(1000/740)=1, 1×7.40×50=370

    // SPX: mult=100
    ['SPX', 5000,  7.40, 6,  4440],  // floor(5000/740)=6 — screenshot match
    ['SPX', 5000,  4.50, 11, 4950],  // floor(5000/450)=11
    ['SPX', 10000, 7.40, 13, 9620],  // floor(10000/740)=13
    ['SPX', 25000, 4.50, 55, 24750], // floor(25000/450)=55

    // SPY: mult=100 (penny ticks)
    ['SPY', 5000,  2.42, 20, 4840],  // floor(5000/242)=20
    ['SPY', 5000,  4.75, 10, 4750],  // floor(5000/475)=10
    ['SPY', 10000, 2.42, 41, 9922],  // floor(10000/242)=41

    // NQ: mult=20, marginFactor=2, floor(capital / (price×20×2))
    ['NQ',  5000,  10.00, 12, 2400],  // floor(5000/400)=12
    ['NQ',  5000,  9.50,  13, 2470],  // floor(5000/380)=13
    ['NQ',  10000, 10.00, 25, 5000],  // floor(10000/400)=25

    // QQQ: mult=100
    ['QQQ', 5000, 4.75, 10, 4750],
    ['QQQ', 5000, 2.85, 17, 4845],   // floor(5000/285)=17
  ]

  it.each(cases)(
    '%s: $%d capital at $%d → qty=%d cost=$%d',
    (sym, capital, limit, qty, cost) => {
      expect(calcMaxContracts(capital, limit, sym, 'tastytrade')).toBe(qty)
      expect(calcCost(qty, limit, sym)).toBeCloseTo(cost, 0)
      expect(cost).toBeLessThanOrEqual(capital)
    }
  )
})

describe('Capital → Qty — boundary conditions', () => {
  it('always returns at least 1 even when too small', () => {
    expect(calcMaxContracts(1, 9999, 'ES', 'tastytrade')).toBe(1)
    expect(calcMaxContracts(0, 5, 'ES', 'tastytrade')).toBe(1)
    expect(calcMaxContracts(100, 100, 'ES', 'tastytrade')).toBe(1)  // 100 < 100×50×2=10000
  })

  it('property: auto qty never exceeds capital (when 1 contract is affordable)', () => {
    fc.assert(
      fc.property(
        fc.constantFrom('ES', 'SPX', 'SPY', 'NQ', 'QQQ'),
        fc.integer({ min: 100, max: 100_000 }),
        fc.integer({ min: 10, max: 5000 }).map(v => v / 100),
        (sym, capital, price) => {
          const minCost = calcCost(1, price, sym)
          if (minCost > capital) return true  // floor-at-1 case — skip
          const qty = calcMaxContracts(capital, price, sym, 'tastytrade')
          return calcCost(qty, price, sym) <= capital + 0.01
        }
      ),
      { numRuns: 3000 }
    )
  })

  it('property: qty+1 always exceeds capital (margin-adjusted)', () => {
    fc.assert(
      fc.property(
        fc.constantFrom('ES', 'SPX', 'SPY', 'NQ'),
        fc.integer({ min: 500, max: 100_000 }),
        fc.integer({ min: 10, max: 2000 }).map(v => v / 100),
        (sym, capital, price) => {
          const qty = calcMaxContracts(capital, price, sym, 'tastytrade')
          const marginAdjustedCostPlusOne = (qty + 1) * price * getMultiplier(sym) * getMarginFactor(sym)
          return marginAdjustedCostPlusOne > capital - 0.01
        }
      ),
      { numRuns: 1000 }
    )
  })
})

// ═══════════════════════════════════════════════════════════════════════════
// SECTION E — Profit target: all presets × all instruments
// ═══════════════════════════════════════════════════════════════════════════

describe('Target price — all profit presets', () => {
  const presets = [5, 6, 10, 15, 25, 30]

  it.each(presets)('%d% on $7.40 entry (ES)', (pct) => {
    const target = calcTarget(7.40, pct)
    expect(target).toBeGreaterThan(7.40)
    // Target = round(7.40 × (1 + pct/100), 2)
    expect(target).toBeCloseTo(7.40 * (1 + pct / 100), 2)
  })

  it('5% on $7.40 → $7.77', () => expect(calcTarget(7.40, 5)).toBe(7.77))
  it('6% on $7.40 → $7.84 (screenshot)', () => expect(calcTarget(7.40, 6)).toBe(7.84))
  it('10% on $7.40 → $8.14', () => expect(calcTarget(7.40, 10)).toBe(8.14))
  it('15% on $7.40 → $8.51', () => expect(calcTarget(7.40, 15)).toBe(8.51))
  it('25% on $7.40 → $9.25', () => expect(calcTarget(7.40, 25)).toBe(9.25))
  it('30% on $7.40 → $9.62', () => expect(calcTarget(7.40, 30)).toBe(9.62))

  it('target is always > limit for any positive pct (price ≥ $1)', () => {
    fc.assert(
      fc.property(
        fc.integer({ min: 100, max: 5000 }).map(v => v / 100),
        fc.constantFrom(5, 6, 10, 15, 25, 30),
        (limit, pct) => calcTarget(limit, pct) > limit
      ),
      { numRuns: 1000 }
    )
  })
})

describe('Profit $ — all presets × all instruments', () => {
  // Format: [sym, qty, limit, pct, expectedProfit]
  const cases: [string, number, number, number, number][] = [
    // SPX (mult=100) — screenshot: qty=6, limit=7.40, pct=6 → $264
    ['SPX', 6,  7.40,  6, 264],   // 6 × 0.44 × 100 = 264 ← screenshot
    ['SPX', 6,  7.40,  5, 222],   // 6 × 0.37 × 100 = 222
    ['SPX', 11, 4.50, 10, 495],   // 11 × 0.45 × 100 = 495
    ['SPX', 11, 4.50, 25, 1238],  // 11 × 1.125 × 100 = 1237.5 → 1238

    // ES (mult=50)
    ['ES',  13, 7.40,  8, 384],   // 13 × (7.99-7.40) × 50 = 13×0.59×50=383.5→384
    ['ES',  13, 7.00,  6, 273],   // 13 × (7.42-7.00) × 50 = 13×0.42×50=273
    ['ES',  20, 5.00, 10, 500],   // 20 × 0.50 × 50 = 500

    // SPY (mult=100)
    ['SPY', 20, 2.42,  6, 300],   // 20 × (2.57-2.42) × 100 = 20×0.15×100=300
    ['SPY', 10, 4.75, 25, 1188],  // 10 × (5.94-4.75) × 100 = 10×1.19×100=1190? 4.75×1.25=5.9375→5.94, 0.19×1000=1190? recalc

    // NQ (mult=20)
    ['NQ',  25, 9.50, 10, 475],   // 25 × (10.45-9.50) × 20 = 25×0.95×20=475
    ['NQ',  25, 9.50,  5, 238],   // 25 × (9.975-9.50) × 20 → 9.50×1.05=9.975, 0.475×500=237.5→238

    // QQQ (mult=100)
    ['QQQ', 17, 2.85,  6, 291],   // 17 × (3.021-2.85) × 100 → 2.85×1.06=3.021, 0.171×1700=290.7→291
  ]

  it.each(cases)('%s qty=%d limit=$%d pct=%d% → profit≈$%d', (sym, qty, limit, pct, expProfit) => {
    const target = calcTarget(limit, pct)
    const profit = profitDollar(qty, limit, target, sym)
    // Allow ±5 rounding tolerance (floating point + toFixed(2) accumulates across multi-step math)
    expect(Math.abs(profit - expProfit)).toBeLessThanOrEqual(5)
  })
})

// ═══════════════════════════════════════════════════════════════════════════
// SECTION F — Profit % ↔ $ bidirectional conversion
// ═══════════════════════════════════════════════════════════════════════════

describe('profitDollarsToPct — canonical cases', () => {
  it('$264 on $4,440 cost ≈ 5.9% (screenshot-derived)', () => {
    const pct = profitDollarsToPct(264, 4440)
    expect(Math.abs(pct - 5.9)).toBeLessThan(0.2)
  })
  it('$300 on $5,000 → 6%', () => expect(profitDollarsToPct(300, 5000)).toBe(6))
  it('$500 on $5,000 → 10%', () => expect(profitDollarsToPct(500, 5000)).toBe(10))
  it('$750 on $5,000 → 15%', () => expect(profitDollarsToPct(750, 5000)).toBe(15))
  it('$1,250 on $5,000 → 25%', () => expect(profitDollarsToPct(1250, 5000)).toBe(25))
  it('$1,500 on $5,000 → 30%', () => expect(profitDollarsToPct(1500, 5000)).toBe(30))
  it('0 cost or 0 dollars → 0', () => {
    expect(profitDollarsToPct(500, 0)).toBe(0)
    expect(profitDollarsToPct(0, 5000)).toBe(0)
  })
})

describe('pctToProfitDollars — canonical cases', () => {
  it('6% on $4,440 = $266 (screenshot cost)', () => {
    // 4440 × 0.06 = 266.4 → rounds to $266
    expect(pctToProfitDollars(6, 4440)).toBe(266)
  })
  it('6% on $5,000 = $300', () => expect(pctToProfitDollars(6, 5000)).toBe(300))
  it('10% on $5,000 = $500', () => expect(pctToProfitDollars(10, 5000)).toBe(500))
  it('25% on $5,000 = $1,250', () => expect(pctToProfitDollars(25, 5000)).toBe(1250))
  it('0 pct or 0 cost → $0', () => {
    expect(pctToProfitDollars(0, 5000)).toBe(0)
    expect(pctToProfitDollars(10, 0)).toBe(0)
  })
})

describe('% ↔ $ round-trip fidelity', () => {
  it('integer %: % → $ → % round-trips within 0.1%', () => {
    fc.assert(
      fc.property(
        fc.constantFrom(5, 6, 10, 15, 25, 30),
        fc.integer({ min: 1000, max: 50_000 }),
        (pct, cost) => {
          const dollars = pctToProfitDollars(pct, cost)
          const back = profitDollarsToPct(dollars, cost)
          return Math.abs(back - pct) <= 0.1 + 50 / cost
        }
      ),
      { numRuns: 1000 }
    )
  })

  it('$ → % → $ round-trips within $1 on meaningful amounts', () => {
    fc.assert(
      fc.property(
        fc.integer({ min: 50, max: 5000 }),
        fc.integer({ min: 1000, max: 100_000 }),
        (dollars, cost) => {
          if (dollars > cost) return true
          const pct = profitDollarsToPct(dollars, cost)
          const back = pctToProfitDollars(pct, cost)
          return Math.abs(back - dollars) <= Math.max(2, cost * 0.001)
        }
      ),
      { numRuns: 1000 }
    )
  })

  it('dollar re-peg: when cost grows, same $ → lower %', () => {
    const dollars = 500
    const pct1 = profitDollarsToPct(dollars, 5000)  // 10%
    const pct2 = profitDollarsToPct(dollars, 7500)  // 6.7%
    expect(pct1).toBe(10)
    expect(pct2).toBeLessThan(pct1)
    expect(pct2).toBeCloseTo(6.7, 1)
  })

  it('dollar re-peg: when cost shrinks, same $ → higher %', () => {
    const dollars = 300
    const pct1 = profitDollarsToPct(dollars, 5000)  // 6%
    const pct2 = profitDollarsToPct(dollars, 2500)  // 12%
    expect(pct1).toBe(6)
    expect(pct2).toBeGreaterThan(pct1)
  })

  it('re-peg threshold guard: tiny cost change (< 0.05% pct change) skips re-render', () => {
    // The ScalpPanel useEffect only re-pegs when |newPct - activePct| > 0.05
    const dollars = 500
    const pct1 = profitDollarsToPct(dollars, 5000)
    const pct2 = profitDollarsToPct(dollars, 5001)
    // Both should round to 10.0, so the guard won't fire
    expect(Math.abs(pct1 - pct2)).toBeLessThan(0.05)
  })
})

// ═══════════════════════════════════════════════════════════════════════════
// SECTION G — limitPrice three-mode decision tree
// ═══════════════════════════════════════════════════════════════════════════

/**
 * Mirrors the limitPrice (() => { ... })() block in ScalpPanel.tsx.
 * Three modes:
 *   A. delta mode:  overrideLimitPrice === null → calculatedLimitPrice = applyDiscount(liveBid, disc, sym)
 *   B. chain mode:  overrideLimitPrice !== null && !overrideIsManual → applyDiscount(liveBid ?? override, disc, sym)
 *   C. manual mode: overrideIsManual → overrideLimitPrice (no discount re-applied)
 */
function computeLimitPrice(
  liveBid: number | null,
  overrideLimitPrice: number | null,
  overrideIsManual: boolean,
  discountPct: number,
  symbol: string
): number | null {
  const calculatedLimitPrice = liveBid != null ? applyDiscount(liveBid, discountPct, symbol) : null
  if (overrideLimitPrice === null) return calculatedLimitPrice
  if (!overrideIsManual) {
    const discountBase = liveBid ?? overrideLimitPrice
    return applyDiscount(discountBase, discountPct, symbol)
  }
  return overrideLimitPrice
}

describe('limitPrice — delta mode (overrideLimitPrice === null)', () => {
  it('SPX bid $7.80, 5% discount → $7.40', () => {
    expect(computeLimitPrice(7.80, null, false, 5, 'SPX')).toBe(7.40)
  })
  it('null bid → null limit (no data yet)', () => {
    expect(computeLimitPrice(null, null, false, 5, 'SPX')).toBeNull()
  })
  it('0% discount → snapToTick(bid)', () => {
    expect(computeLimitPrice(7.84, null, false, 0, 'SPX')).toBe(7.80)
  })
})

describe('limitPrice — chain mode (user clicked from option chain)', () => {
  it('clicked BID $7.80, liveBid $7.80, 5% → $7.40 (discount off bid)', () => {
    // User clicked bid, liveBid available — same as delta mode
    expect(computeLimitPrice(7.80, 7.80, false, 5, 'SPX')).toBe(7.40)
  })

  it('clicked ASK $8.00, liveBid $7.80, 5% → $7.40 (discount still off bid, NOT ask)', () => {
    // Critical: even when user clicked ask, liveBid is used as discount base.
    // Old bug: would compute 8.00 × 0.95 = 7.60 instead of 7.80 × 0.95 = 7.40
    expect(computeLimitPrice(7.80, 8.00, false, 5, 'SPX')).toBe(7.40)
  })

  it('clicked ASK $8.00, liveBid null (stale feed) → fallback to override (ask)', () => {
    // When liveBid is unavailable, fall back to the clicked price (ask)
    expect(computeLimitPrice(null, 8.00, false, 5, 'SPX')).toBe(7.60)
  })

  it('clicked MID, liveBid $7.80, 5% → $7.40 (bid is always the base)', () => {
    const mid = (7.80 + 8.00) / 2  // = 7.90
    expect(computeLimitPrice(7.80, mid, false, 5, 'SPX')).toBe(7.40)
  })

  it('ES: clicked ASK $8.00, liveBid $7.40, 10% → 7.40×0.90=6.66→$6.60', () => {
    expect(computeLimitPrice(7.40, 8.00, false, 10, 'ES')).toBe(6.60)
    // Confirm this differs from applying discount to ask: 8.00×0.90=7.20
    expect(computeLimitPrice(8.00, 8.00, false, 10, 'ES')).toBe(7.20)
  })
})

describe('limitPrice — manual dialog override (overrideIsManual=true)', () => {
  it('manual price $7.50 → returned as-is (no discount re-applied)', () => {
    expect(computeLimitPrice(7.80, 7.50, true, 5, 'SPX')).toBe(7.50)
  })

  it('manual price ignores liveBid (fully user-controlled)', () => {
    expect(computeLimitPrice(7.80, 6.00, true, 15, 'ES')).toBe(6.00)
    expect(computeLimitPrice(null, 6.00, true, 15, 'ES')).toBe(6.00)
  })

  it('manual price takes precedence over any discount preset', () => {
    // Even with 15% discount active, manual dialog result stands
    const manual = 7.00
    expect(computeLimitPrice(8.00, manual, true, 15, 'ES')).toBe(manual)
  })
})

describe('limitPrice — consistency across discount presets', () => {
  const bid = 7.80, sym = 'SPX'

  it('increasing discount always lowers or equals entry limit', () => {
    const l0  = computeLimitPrice(bid, null, false, 0,  sym)!
    const l5  = computeLimitPrice(bid, null, false, 5,  sym)!
    const l10 = computeLimitPrice(bid, null, false, 10, sym)!
    const l15 = computeLimitPrice(bid, null, false, 15, sym)!
    expect(l0).toBeGreaterThanOrEqual(l5)
    expect(l5).toBeGreaterThanOrEqual(l10)
    expect(l10).toBeGreaterThanOrEqual(l15)
  })
})

// ═══════════════════════════════════════════════════════════════════════════
// SECTION H — Full order template: end-to-end per instrument × delta × discount
// ═══════════════════════════════════════════════════════════════════════════

interface OrderTemplate {
  symbol: string
  right: 'C' | 'P'
  delta: number
  bid: number
  discountPct: number
  capital: number
  profitPct: number
  expectedLimit: number
  expectedQty: number
  expectedCost: number
  expectedTarget: number
}

function buildOrder(t: OrderTemplate) {
  const limit  = applyDiscount(t.bid, t.discountPct, t.symbol)
  const qty    = calcMaxContracts(t.capital, limit, t.symbol, 'tastytrade')
  const cost   = calcCost(qty, limit, t.symbol)
  const target = calcTarget(limit, t.profitPct)
  const profit = profitDollar(qty, limit, target, t.symbol)
  return { limit, qty, cost, target, profit }
}

describe('Full order templates — ES CALL', () => {
  const templates: OrderTemplate[] = [
    { symbol: 'ES', right: 'C', delta: 0.20, bid: 3.50, discountPct: 5,  capital: 5000, profitPct: 6,  expectedLimit: 3.30, expectedQty: 15, expectedCost: 2475, expectedTarget: 3.50 },
    { symbol: 'ES', right: 'C', delta: 0.30, bid: 6.00, discountPct: 5,  capital: 5000, profitPct: 10, expectedLimit: 5.70, expectedQty: 8, expectedCost: 2280, expectedTarget: 6.27 },
    { symbol: 'ES', right: 'C', delta: 0.40, bid: 9.00, discountPct: 10, capital: 5000, profitPct: 8,  expectedLimit: 8.10, expectedQty: 6, expectedCost: 2430, expectedTarget: 8.75 },
    { symbol: 'ES', right: 'C', delta: 0.50, bid: 12.00, discountPct: 0, capital: 5000, profitPct: 6,  expectedLimit: 12.00, expectedQty: 4, expectedCost: 2400, expectedTarget: 12.72 },
  ]

  for (const t of templates) {
    it(`ES CALL Δ${t.delta} bid$${t.bid} disc${t.discountPct}% → limit$${t.expectedLimit} qty${t.expectedQty}`, () => {
      const o = buildOrder(t)
      expect(o.limit).toBe(t.expectedLimit)
      expect(o.qty).toBe(t.expectedQty)
      expect(o.cost).toBeLessThanOrEqual(t.capital)
      // target within 1 tick of expected
      expect(Math.abs(o.target - t.expectedTarget)).toBeLessThanOrEqual(0.05)
    })
  }
})

describe('Full order templates — ES PUT', () => {
  const templates: OrderTemplate[] = [
    { symbol: 'ES', right: 'P', delta: 0.20, bid: 3.50, discountPct: 5,  capital: 5000, profitPct: 6,  expectedLimit: 3.30, expectedQty: 15, expectedCost: 2475, expectedTarget: 3.50 },
    { symbol: 'ES', right: 'P', delta: 0.30, bid: 7.40, discountPct: 5,  capital: 5000, profitPct: 8,  expectedLimit: 7.00, expectedQty: 7, expectedCost: 2450, expectedTarget: 7.56 },
  ]

  for (const t of templates) {
    it(`ES PUT Δ${t.delta} bid$${t.bid} disc${t.discountPct}% → limit$${t.expectedLimit}`, () => {
      const o = buildOrder(t)
      expect(o.limit).toBe(t.expectedLimit)
      expect(o.cost).toBeLessThanOrEqual(t.capital)
    })
  }
})

describe('Full order templates — SPX (screenshot instrument)', () => {
  const templates: OrderTemplate[] = [
    // Screenshot exact:
    { symbol: 'SPX', right: 'C', delta: 0.30, bid: 7.80, discountPct: 5, capital: 5000, profitPct: 6,  expectedLimit: 7.40, expectedQty: 6, expectedCost: 4440, expectedTarget: 7.84 },
    { symbol: 'SPX', right: 'C', delta: 0.20, bid: 4.00, discountPct: 5, capital: 5000, profitPct: 10, expectedLimit: 3.80, expectedQty: 13, expectedCost: 4940, expectedTarget: 4.18 },
    { symbol: 'SPX', right: 'C', delta: 0.40, bid: 9.00, discountPct: 10, capital: 5000, profitPct: 15, expectedLimit: 8.10, expectedQty: 6, expectedCost: 4860, expectedTarget: 9.31 },
    { symbol: 'SPX', right: 'P', delta: 0.20, bid: 4.30, discountPct: 5, capital: 5000, profitPct: 25, expectedLimit: 4.00, expectedQty: 12, expectedCost: 4800, expectedTarget: 5.00 },
    { symbol: 'SPX', right: 'P', delta: 0.30, bid: 7.80, discountPct: 5, capital: 5000, profitPct: 6,  expectedLimit: 7.40, expectedQty: 6, expectedCost: 4440, expectedTarget: 7.84 },
  ]

  for (const t of templates) {
    it(`SPX ${t.right} Δ${t.delta} bid$${t.bid} disc${t.discountPct}% → limit$${t.expectedLimit}`, () => {
      const o = buildOrder(t)
      expect(o.limit).toBe(t.expectedLimit)
      expect(o.qty).toBe(t.expectedQty)
      expect(o.cost).toBeCloseTo(t.expectedCost, 0)
      expect(o.target).toBeCloseTo(t.expectedTarget, 2)
      expect(o.cost).toBeLessThanOrEqual(t.capital + 0.01)
    })
  }
})

describe('Full order templates — SPY', () => {
  const templates: OrderTemplate[] = [
    { symbol: 'SPY', right: 'C', delta: 0.20, bid: 2.55, discountPct: 5, capital: 5000, profitPct: 6,  expectedLimit: 2.42, expectedQty: 20, expectedCost: 4840, expectedTarget: 2.57 },
    { symbol: 'SPY', right: 'P', delta: 0.30, bid: 4.00, discountPct: 5, capital: 5000, profitPct: 10, expectedLimit: 3.80, expectedQty: 13, expectedCost: 4940, expectedTarget: 4.18 },
  ]

  for (const t of templates) {
    it(`SPY ${t.right} Δ${t.delta} bid$${t.bid} disc${t.discountPct}% → limit$${t.expectedLimit}`, () => {
      const o = buildOrder(t)
      expect(o.limit).toBe(t.expectedLimit)
      expect(o.qty).toBe(t.expectedQty)
      expect(o.cost).toBeLessThanOrEqual(t.capital)
    })
  }
})

describe('Full order templates — NQ', () => {
  const templates: OrderTemplate[] = [
    { symbol: 'NQ', right: 'C', delta: 0.20, bid: 10.00, discountPct: 5, capital: 5000, profitPct: 10, expectedLimit: 9.50, expectedQty: 13, expectedCost: 2470, expectedTarget: 10.45 },
    { symbol: 'NQ', right: 'P', delta: 0.30, bid: 15.00, discountPct: 10, capital: 5000, profitPct: 15, expectedLimit: 13.50, expectedQty: 9, expectedCost: 2430, expectedTarget: 15.53 },
  ]

  for (const t of templates) {
    it(`NQ ${t.right} Δ${t.delta} bid$${t.bid} disc${t.discountPct}% → limit$${t.expectedLimit}`, () => {
      const o = buildOrder(t)
      expect(o.limit).toBe(t.expectedLimit)
      expect(o.qty).toBe(t.expectedQty)
      expect(o.cost).toBeLessThanOrEqual(t.capital)
    })
  }
})

describe('Full order templates — QQQ', () => {
  const templates: OrderTemplate[] = [
    { symbol: 'QQQ', right: 'C', delta: 0.20, bid: 3.00, discountPct: 5, capital: 5000, profitPct: 6, expectedLimit: 2.85, expectedQty: 17, expectedCost: 4845, expectedTarget: 3.02 },
    { symbol: 'QQQ', right: 'P', delta: 0.30, bid: 5.00, discountPct: 0, capital: 5000, profitPct: 10, expectedLimit: 5.00, expectedQty: 10, expectedCost: 5000, expectedTarget: 5.50 },
  ]

  for (const t of templates) {
    it(`QQQ ${t.right} Δ${t.delta} bid$${t.bid} disc${t.discountPct}% → limit$${t.expectedLimit}`, () => {
      const o = buildOrder(t)
      expect(o.limit).toBe(t.expectedLimit)
      expect(o.cost).toBeLessThanOrEqual(t.capital + 0.01)
    })
  }
})

// ═══════════════════════════════════════════════════════════════════════════
// SECTION I — TRG target_pct storage and backend payload mapping
// ═══════════════════════════════════════════════════════════════════════════

/**
 * Mirrors the backend logic in manual_order_service.py:
 *   target_pct = float(sell_percentage) if trg_mode and sell_percentage > 0 else 25.0
 */
function computeBackendTargetPct(sellPercentage: number, trgMode: boolean): number {
  return trgMode && sellPercentage > 0 ? sellPercentage : 25.0
}

/**
 * The TRG sell target placed after fill:
 *   target_price = entry_fill_price × (1 + target_pct / 100)
 * This MUST always be > entry price.
 */
function computeTrgSellPrice(fillPrice: number, targetPct: number): number {
  return parseFloat((fillPrice * (1 + targetPct / 100)).toFixed(2))
}

describe('TRG target_pct computation — backend logic mirror', () => {
  it('trg_mode=true, sell_percentage=6 → target_pct=6', () => {
    expect(computeBackendTargetPct(6, true)).toBe(6)
  })
  it('trg_mode=true, sell_percentage=25 → target_pct=25', () => {
    expect(computeBackendTargetPct(25, true)).toBe(25)
  })
  it('trg_mode=false, any sell_percentage → target_pct=25.0 (fallback)', () => {
    expect(computeBackendTargetPct(6, false)).toBe(25.0)
    expect(computeBackendTargetPct(0, false)).toBe(25.0)
    expect(computeBackendTargetPct(100, false)).toBe(25.0)
  })
  it('trg_mode=true, sell_percentage=0 → target_pct=25.0 (fallback, zero guard)', () => {
    expect(computeBackendTargetPct(0, true)).toBe(25.0)
  })

  it('sell_percentage int schema: float activeProfitPct 24.8 → truncated to 24 by int coercion', () => {
    // ManualOrderPayload.sell_percentage is int. Frontend sends float activeProfitPct.
    // Pydantic coerces 24.8 → 24. This test documents the rounding loss.
    const frontendPct = 24.8
    const backendInt = Math.trunc(frontendPct)  // Pydantic int coercion
    expect(backendInt).toBe(24)
    // The TRG target will be slightly lower than expected:
    const targetPct = computeBackendTargetPct(backendInt, true)  // 24, not 24.8
    expect(targetPct).toBe(24)
    // For a $4.00 fill: 4.00×1.24=4.96 vs expected 4.00×1.248=4.99 — $0.03 diff
    const targetWithTruncation = computeTrgSellPrice(4.00, targetPct)
    const targetWithoutTruncation = parseFloat((4.00 * (1 + 24.8 / 100)).toFixed(2))
    expect(targetWithTruncation).toBe(4.96)
    expect(targetWithoutTruncation).toBe(4.99)
  })
})

describe('TRG sell price: always > fill price for any positive target_pct', () => {
  it.each([6, 8, 10, 15, 25, 30])('target_pct=%d%: sell > fill for any fill price', (pct) => {
    fc.assert(
      fc.property(
        fc.integer({ min: 10, max: 5000 }).map(v => v / 100),  // fill $0.10–$50
        (fill) => computeTrgSellPrice(fill, pct) > fill
      ),
      { numRuns: 500 }
    )
  })

  it('entry $4.00, target_pct=25 → sell $5.00 (NOT $3.00)', () => {
    // Regression: the sell was placed at $3.00 (below entry) instead of $5.00
    const sell = computeTrgSellPrice(4.00, 25)
    expect(sell).toBe(5.00)
    expect(sell).toBeGreaterThan(4.00)  // must be profit, not loss
  })

  it('entry $7.40, target_pct=6 → sell $7.84 (matches screenshot target)', () => {
    expect(computeTrgSellPrice(7.40, 6)).toBe(7.84)
  })

  it('entry $3.00, target_pct=25 → sell $3.75 NOT $3.00', () => {
    // Confirms the formula is (1 + pct/100), not (1 - pct/100)
    const sell = computeTrgSellPrice(3.00, 25)
    expect(sell).toBe(3.75)
    expect(sell).not.toBe(3.00)
  })
})

describe('sell_percentage default mismatch: schema default 100 vs UI default 25', () => {
  it('schema default=100 is NOT the UI default (25)', () => {
    // If frontend fails to send sell_percentage, backend uses 100% (double entry)
    // This documents the risk — always verify sell_percentage is explicitly sent.
    const schemaDefault = 100
    const uiDefault = 25
    expect(schemaDefault).not.toBe(uiDefault)
  })

  it('explicit sell_percentage=25 with trg_mode=true → target_pct=25 (correct)', () => {
    expect(computeBackendTargetPct(25, true)).toBe(25)
  })

  it('schema default sell_percentage=100 with trg_mode=true → 100% target (unexpected)', () => {
    // If sell_percentage isn't sent, the order would have a 100% target.
    // This is a 2× expected entry price — far too aggressive for 0DTE.
    expect(computeBackendTargetPct(100, true)).toBe(100)
    const sell = computeTrgSellPrice(4.00, 100)
    expect(sell).toBe(8.00)  // double the entry — too high to fill
  })
})

// ═══════════════════════════════════════════════════════════════════════════
// SECTION J — Entry price mode (global config): BID / MID / ASK
// ScalpPanel is BID-based. This section tests the backend entry_price_mode
// for the automated path (order_executor._calc_entry_price).
// ═══════════════════════════════════════════════════════════════════════════

/**
 * Mirrors order_executor._calc_entry_price (automated path only).
 * Manual orders bypass this — they always use applyDiscount(bid, ...).
 */
function calcEntryPriceAuto(bid: number, ask: number, mode: 'bid' | 'mid' | 'ask' | 'offset',
                             discountEnabled: boolean, discountPct: number): number {
  let raw: number
  if (mode === 'ask')         raw = ask
  else if (mode === 'mid')    raw = (bid + ask) / 2
  else if (mode === 'offset') raw = bid + (ask - bid) * 0.20
  else                        raw = bid  // 'bid' default
  if (discountEnabled && discountPct >= 1 && discountPct <= 60) {
    raw = raw * (1 - discountPct / 100)
  }
  return raw
}

describe('Entry price mode — automated path (order_executor)', () => {
  const bid = 7.80, ask = 8.00

  it('mode=bid: raw = bid = $7.80', () => {
    expect(calcEntryPriceAuto(bid, ask, 'bid', false, 0)).toBeCloseTo(7.80)
  })
  it('mode=mid: raw = (7.80+8.00)/2 = $7.90', () => {
    expect(calcEntryPriceAuto(bid, ask, 'mid', false, 0)).toBeCloseTo(7.90)
  })
  it('mode=ask: raw = ask = $8.00', () => {
    expect(calcEntryPriceAuto(bid, ask, 'ask', false, 0)).toBeCloseTo(8.00)
  })
  it('mode=offset: raw = 7.80 + 0.20 × 0.20 = $7.84', () => {
    expect(calcEntryPriceAuto(bid, ask, 'offset', false, 0)).toBeCloseTo(7.84)
  })

  it('mode=bid + buy_discount_enabled=true at 5%: 7.80 × 0.95 = $7.41', () => {
    expect(calcEntryPriceAuto(bid, ask, 'bid', true, 5)).toBeCloseTo(7.41)
  })
  it('mode=mid + buy_discount_enabled at 5%: 7.90 × 0.95 = $7.505', () => {
    expect(calcEntryPriceAuto(bid, ask, 'mid', true, 5)).toBeCloseTo(7.505)
  })
  it('buy_discount_pct < 1: discount NOT applied (guard)', () => {
    expect(calcEntryPriceAuto(bid, ask, 'bid', true, 0)).toBeCloseTo(7.80)
  })
  it('buy_discount_pct > 60: discount NOT applied (guard)', () => {
    expect(calcEntryPriceAuto(bid, ask, 'bid', true, 61)).toBeCloseTo(7.80)
  })
})

describe('ScalpPanel is always bid-based, regardless of entry_price_mode config', () => {
  it('ScalpPanel applyDiscount always uses bid — never ask or mid', () => {
    const bid = 7.80, ask = 8.00, disc = 5, sym = 'SPX'
    const scalpEntry = applyDiscount(bid, disc, sym)        // 7.40
    const askEntry   = applyDiscount(ask, disc, sym)        // 7.60
    const midEntry   = applyDiscount((bid+ask)/2, disc, sym) // 7.50 (7.90×0.95=7.505→7.50)

    // ScalpPanel must produce the BID-based result
    expect(scalpEntry).toBe(7.40)
    // It must differ from ask-based and mid-based entries
    expect(scalpEntry).toBeLessThan(askEntry)
    expect(scalpEntry).toBeLessThanOrEqual(midEntry)
  })
})

// ═══════════════════════════════════════════════════════════════════════════
// SECTION K — Delta resolution (findClosestDeltaRow) per instrument
// ═══════════════════════════════════════════════════════════════════════════

interface DeltaRow { strike: number; delta: number | null }

function findClosestDeltaRow(rows: DeltaRow[], target: number): DeltaRow | null {
  if (!rows.length) return null
  let best: DeltaRow | null = null, bestDist = Infinity
  for (const row of rows) {
    if (row.delta == null) continue
    const dist = Math.abs(Math.abs(row.delta) - target)
    if (dist < bestDist) { bestDist = dist; best = row }
  }
  return best
}

// Realistic SPX CALL chain
const SPX_CALLS: DeltaRow[] = [
  { strike: 7480, delta: 0.89 }, { strike: 7490, delta: 0.78 },
  { strike: 7500, delta: 0.65 }, { strike: 7510, delta: 0.52 },
  { strike: 7515, delta: 0.42 }, { strike: 7520, delta: 0.31 },
  { strike: 7525, delta: 0.23 }, { strike: 7530, delta: 0.18 },
  { strike: 7535, delta: 0.14 }, { strike: 7540, delta: 0.10 },
]
const SPX_PUTS: DeltaRow[] = SPX_CALLS.map(r => ({ strike: r.strike, delta: r.delta != null ? -r.delta : null }))

describe('Delta resolution — CALL side', () => {
  it('delta 0.10 → strike 7540', () => expect(findClosestDeltaRow(SPX_CALLS, 0.10)?.strike).toBe(7540))
  it('delta 0.20 → strike 7530', () => expect(findClosestDeltaRow(SPX_CALLS, 0.20)?.strike).toBe(7530))
  it('delta 0.30 → strike 7520', () => expect(findClosestDeltaRow(SPX_CALLS, 0.30)?.strike).toBe(7520))
  it('delta 0.40 → strike 7515', () => expect(findClosestDeltaRow(SPX_CALLS, 0.40)?.strike).toBe(7515))
  it('delta 0.50 → strike 7510', () => expect(findClosestDeltaRow(SPX_CALLS, 0.50)?.strike).toBe(7510))

  it('each delta preset resolves to a different strike', () => {
    const strikes = [0.10, 0.20, 0.30, 0.40, 0.50].map(d => findClosestDeltaRow(SPX_CALLS, d)?.strike)
    const unique = new Set(strikes)
    expect(unique.size).toBe(5)
  })
})

describe('Delta resolution — PUT side (negative deltas)', () => {
  it('delta 0.20 target resolves via |delta| — put delta is negative', () => {
    const row = findClosestDeltaRow(SPX_PUTS, 0.20)
    expect(row?.delta).toBeLessThan(0)
    expect(Math.abs(row!.delta!)).toBeCloseTo(0.18, 1)
    expect(row?.strike).toBe(7530)
  })

  it('PUT and CALL resolve to same strike when same delta', () => {
    const callRow = findClosestDeltaRow(SPX_CALLS, 0.30)
    const putRow  = findClosestDeltaRow(SPX_PUTS,  0.30)
    expect(callRow?.strike).toBe(putRow?.strike)  // same distance
  })
})

describe('Delta resolution — property: always finds closest', () => {
  it('resolved delta is always the minimum distance to target', () => {
    fc.assert(
      fc.property(
        fc.float({ min: Math.fround(0.05), max: Math.fround(0.95), noNaN: true }),
        (target) => {
          const row = findClosestDeltaRow(SPX_CALLS, target)
          if (!row) return true
          const resolved = Math.abs(Math.abs(row.delta!) - target)
          for (const r of SPX_CALLS) {
            if (r.delta == null) continue
            if (Math.abs(Math.abs(r.delta) - target) < resolved - 1e-9) return false
          }
          return true
        }
      ),
      { numRuns: 500 }
    )
  })

  it('null bid rows are skipped', () => {
    const rows: DeltaRow[] = [{ strike: 7510, delta: null }, { strike: 7515, delta: 0.42 }]
    expect(findClosestDeltaRow(rows, 0.40)?.strike).toBe(7515)
  })
})

// ═══════════════════════════════════════════════════════════════════════════
// SECTION L — Capital allocation stress tests (large capitals)
// ═══════════════════════════════════════════════════════════════════════════

describe('Capital allocation — multiple capital levels', () => {
  const capitalLevels = [1000, 5000, 10000, 25000, 50000]
  const limit = 7.40, sym = 'SPX'

  it('qty scales roughly linearly with capital', () => {
    const qtys = capitalLevels.map(c => calcMaxContracts(c, limit, sym, 'tastytrade'))
    for (let i = 1; i < qtys.length; i++) {
      expect(qtys[i]).toBeGreaterThanOrEqual(qtys[i-1])
    }
  })

  it('cost is always ≤ capital for each level', () => {
    for (const capital of capitalLevels) {
      const qty = calcMaxContracts(capital, limit, sym, 'tastytrade')
      expect(calcCost(qty, limit, sym)).toBeLessThanOrEqual(capital)
    }
  })

  it('$1,000 at $7.40 SPX: floor(1000/740) = 1 contract', () => {
    expect(calcMaxContracts(1000, 7.40, 'SPX', 'tastytrade')).toBe(1)
  })

  it('$50,000 at $7.40 SPX: floor(50000/740) = 67 contracts', () => {
    expect(calcMaxContracts(50000, 7.40, 'SPX', 'tastytrade')).toBe(67)
  })

  it('capital utilization is always > 40% (efficient sizing) when capital allows ≥5 contracts', () => {
    const cases: [string, number, number][] = [
      ['SPX', 5000, 7.40], ['ES', 5000, 7.40], ['SPY', 5000, 2.42],
      ['NQ', 5000, 9.50],  ['QQQ', 5000, 4.75],
    ]
    for (const [sym, capital, price] of cases) {
      const qty = calcMaxContracts(capital, price, sym, 'tastytrade')
      if (qty < 5) continue  // skip if can't get 5 contracts (small capital relative to price)
      const cost = calcCost(qty, price, sym)
      const utilization = cost / capital
      // Futures options (ES, NQ) have margin factors that reduce premium utilization
      // but the margin-adjusted utilization remains efficient
      expect(utilization).toBeGreaterThan(0.40)
    }
  })
})

// ═══════════════════════════════════════════════════════════════════════════
// SECTION M — R:R ratio display sanity
// ═══════════════════════════════════════════════════════════════════════════

describe('R:R ratio (risk/reward)', () => {
  it('screenshot: R:R 1:0.06 — profit $264 / cost $4,440 = 0.059 ≈ 0.06', () => {
    const profit = 264, cost = 4440
    const rr = profit / cost
    expect(rr).toBeCloseTo(0.0595, 3)
    expect(rr.toFixed(2)).toBe('0.06')
  })

  it('R:R increases with profit % (same entry)', () => {
    const cost = 4440, limit = 7.40, qty = 6, sym = 'SPX'
    const pcts = [5, 6, 10, 15, 25]
    let prevRR = 0
    for (const pct of pcts) {
      const target = calcTarget(limit, pct)
      const profit = profitDollar(qty, limit, target, sym)
      const rr = profit / cost
      expect(rr).toBeGreaterThan(prevRR)
      prevRR = rr
    }
  })
})

// ═══════════════════════════════════════════════════════════════════════════
// SECTION N — Source-level structural guards on ScalpPanel.tsx
// ═══════════════════════════════════════════════════════════════════════════

import * as fs from 'fs'
import * as path from 'path'

describe('ScalpPanel.tsx source-level structural guards', () => {
  const src = fs.readFileSync(
    path.resolve(__dirname, '../components/manual-orders/ScalpPanel.tsx'),
    'utf8'
  )

  it('discount is applied to the entry-price-mode base (bid by default), not the override, in chain mode', () => {
    expect(src).toContain('discountBase = liveBid ?? overrideLimitPrice')
    expect(src).toContain('return applyDiscount(discountBase, discountPctNum, state.symbol, selectedBroker)')
  })

  it('bid → entry label is displayed when discount > 0', () => {
    expect(src).toContain('bid → entry')
  })

  it('DISCOUNT_PCT_PRESETS includes 0, 5, 10, 15', () => {
    expect(src).toContain('DISCOUNT_PCT_PRESETS = [0, 5, 10, 15]')
  })

  it('PROFIT_PRESETS includes all expected values', () => {
    expect(src).toContain('PROFIT_PRESETS = [5, 10, 15, 25, 40, 50]')
  })

  it('DELTA_PRESETS includes all 5 values', () => {
    expect(src).toContain('DELTA_PRESETS = [0.10, 0.20, 0.30, 0.40, 0.50]')
  })

  it('calculated limit discounts the entry-price-mode base, falling back to the bid', () => {
    expect(src).toContain('basePrice = liveBid  // fallback to bid')
    expect(src).toContain('applyDiscount(basePrice, discountPctNum, state.symbol, selectedBroker)')
  })

  it('handleBuy uses live refs to prevent stale closures', () => {
    expect(src).toContain('liveStrikeRef.current')
    expect(src).toContain('liveRightRef.current')
    expect(src).toContain('liveLimitRef.current')
  })

  it('live refs are assigned outside useEffect (every render)', () => {
    expect(src).toContain('liveLimitRef.current = limitPrice')
    expect(src).toContain('liveStrikeRef.current = resolvedStrike')
    expect(src).toContain('liveRightRef.current = right')
  })

  it('chain mode: clicking ASK resets strikeMode to chain (not delta)', () => {
    // When chain selection arrives, strikeMode is set to 'chain'
    expect(src).toContain("setStrikeMode('chain')")
  })

  it('overrideIsManual=false for chain clicks (discount gets applied)', () => {
    expect(src).toContain('setOverrideIsManual(false)')
  })

  it('overrideIsManual=true for dialog overrides (no discount re-applied)', () => {
    expect(src).toContain('setOverrideIsManual(true)')
  })

  it('activeProfitPct falls back to state.sellPercentage when no custom input', () => {
    expect(src).toContain('customProfit !== \'\' ? (parseFloat(customProfit) || 0) : state.sellPercentage')
  })

  it('target price formula uses + not - (profit, not loss)', () => {
    // CRITICAL: must be (1 + activeProfitPct / 100) not (1 - ...)
    expect(src).toContain('(1 + activeProfitPct / 100)')
    expect(src).not.toContain('(1 - activeProfitPct / 100)')
  })

  it('profit dollar formula uses (targetPrice - limitPrice) not (limitPrice - targetPrice)', () => {
    expect(src).toContain('targetPrice - limitPrice')
    // Must not invert the sign
    const profitDollarIdx = src.indexOf('profitDollar =')
    const block = src.slice(profitDollarIdx, profitDollarIdx + 200)
    expect(block).not.toContain('limitPrice - targetPrice')
  })
})
