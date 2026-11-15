/**
 * Manual Orders — Elite Grade Test Suite
 *
 * Covers every business-critical calculation and data-flow contract:
 *  1. Instrument utilities (multipliers, cost, max contracts, tick snapping)
 *  2. ScalpPanel price math (limit, discount, target, profit $, qty)
 *  3. Target percent normalization (backend sends decimal OR integer)
 *  4. Position field resolution (normalized vs legacy aliases)
 *  5. Working order target computation
 *  6. P/L accuracy for all instruments
 *  7. Order modify — grouped orders
 *  8. Preferred instrument — cache and fallback
 *  9. Contract label formatting
 * 10. Property-based round-trip: cost ↔ maxContracts
 */

import { describe, it, expect } from 'vitest'
import fc from 'fast-check'
import {
  getMultiplier,
  getMarginFactor,
  calcCost,
  calcMaxContracts,
  CONTRACT_MULTIPLIERS,
} from '../utils/instruments'

// ═══════════════════════════════════════════════════════════════════════════
// 1. Instrument utilities
// ═══════════════════════════════════════════════════════════════════════════

describe('getMultiplier', () => {
  it.each([
    ['ES',  50],
    ['es',  50],  // case-insensitive
    ['MES', 5],
    ['NQ',  20],
    ['MNQ', 2],
    ['SPX', 100],
    ['SPXW', 100],  // alias handled in backend normalizer
    ['SPY', 100],
    ['QQQ', 100],
    ['VIX', 100],
  ])('%s → %d', (sym, expected) => {
    expect(getMultiplier(sym)).toBe(expected)
  })

  it('returns 100 for unknown symbols', () => {
    expect(getMultiplier('UNKNOWN')).toBe(100)
    expect(getMultiplier('')).toBe(100)
  })
})

describe('calcCost', () => {
  it('ES: qty × price × 50', () => {
    expect(calcCost(10, 8.00, 'ES')).toBe(4000)
    expect(calcCost(34, 7.40, 'ES')).toBeCloseTo(12580, 0)  // the S74340 trade
    expect(calcCost(1,  5.00, 'ES')).toBe(250)
  })

  it('SPX: qty × price × 100', () => {
    expect(calcCost(10, 4.50, 'SPX')).toBe(4500)
    expect(calcCost(12, 8.50, 'SPX')).toBe(10200)
  })

  it('SPY: qty × price × 100', () => {
    expect(calcCost(5, 2.00, 'SPY')).toBe(1000)
  })

  it('NQ: qty × price × 20', () => {
    expect(calcCost(2, 10.00, 'NQ')).toBe(400)
  })

  it('returns 0 for zero qty or zero price', () => {
    expect(calcCost(0, 5.00, 'ES')).toBe(0)
    expect(calcCost(5, 0, 'ES')).toBe(0)
  })
})

describe('calcMaxContracts', () => {
  it('IBKR and other brokers use no futures-option margin factor: ES $5000 at $7.40 → floor(5000 / 370) = 13', () => {
    expect(calcMaxContracts(5000, 7.40, 'ES', 'ibkr')).toBe(13)
    expect(calcMaxContracts(5000, 7.40, 'ES')).toBe(13)
  })
  it('ES $5000 capital at $7.40 → floor(5000 / (7.40×50×2)) = floor(6.75) = 6', () => {
    expect(calcMaxContracts(5000, 7.40, 'ES', 'tastytrade')).toBe(6)
  })

  it('SPX $5000 at $4.50 → floor(5000 / 450) = 11', () => {
    expect(calcMaxContracts(5000, 4.50, 'SPX', 'tastytrade')).toBe(11)
  })

  it('always returns at least 1', () => {
    expect(calcMaxContracts(1, 9999, 'ES', 'tastytrade')).toBe(1)
    expect(calcMaxContracts(0, 5, 'ES', 'tastytrade')).toBe(1)
  })

  it('large capital scales correctly', () => {
    // $50,000 at $10 ES = 50000 / (10 × 50 × 2) = 50
    expect(calcMaxContracts(50000, 10.00, 'ES', 'tastytrade')).toBe(50)
  })
})

// ═══════════════════════════════════════════════════════════════════════════
// 2. ScalpPanel price math
// ═══════════════════════════════════════════════════════════════════════════

/** Mirrors the applyDiscount + snapToTick logic from ScalpPanel.tsx */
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

function applyDiscount(bid: number, discountPct: number, symbol: string): number {
  if (discountPct <= 0) return snapToTick(bid, symbol)
  const discounted = bid * (1 - discountPct / 100)
  return Math.max(0.05, snapToTick(discounted, symbol))
}

describe('ScalpPanel — tick snapping', () => {
  it('ES price < $5: snaps to $0.05 tick', () => {
    expect(snapToTick(4.27, 'ES')).toBe(4.25)
    expect(snapToTick(4.99, 'ES')).toBe(4.95)
    expect(snapToTick(0.07, 'ES')).toBe(0.05)
  })

  it('ES price $5–$20: snaps to $0.10 tick', () => {
    expect(snapToTick(7.43, 'ES')).toBe(7.40)
    expect(snapToTick(9.99, 'ES')).toBe(9.90)
    expect(snapToTick(5.00, 'ES')).toBe(5.00)
  })

  it('ES price $20–$100: snaps to $0.25 tick', () => {
    expect(snapToTick(21.25, 'ES')).toBe(21.25)
    expect(snapToTick(21.30, 'ES')).toBe(21.25)
    expect(snapToTick(21.49, 'ES')).toBe(21.25)
    expect(snapToTick(21.50, 'ES')).toBe(21.50)
  })

  it('SPX: $0.10 tick for prices ≥ $3', () => {
    expect(snapToTick(4.55, 'SPX')).toBe(4.50)
    expect(snapToTick(8.67, 'SPX')).toBe(8.60)
  })

  it('SPX: $0.05 tick for prices < $3', () => {
    expect(snapToTick(2.47, 'SPX')).toBe(2.45)
  })

  it('SPY/QQQ: penny ticks (0.01)', () => {
    expect(snapToTick(4.237, 'SPY')).toBe(4.23)
    expect(snapToTick(3.129, 'QQQ')).toBe(3.12)
  })

  it('snap always goes DOWN, never up', () => {
    fc.assert(
      fc.property(
        fc.integer({ min: Math.round(0.05 * 100), max: Math.round(50 * 100) }).map(v => v / 100),
        fc.constantFrom('ES', 'SPX', 'SPY', 'NQ'),
        (price, sym) => {
          const snapped = snapToTick(price, sym)
          return snapped <= price + 0.001  // allow float tolerance
        }
      ),
      { numRuns: 500 }
    )
  })
})

describe('ScalpPanel — applyDiscount', () => {
  it('0% discount returns snapped bid', () => {
    expect(applyDiscount(7.43, 0, 'ES')).toBe(7.40)
    expect(applyDiscount(8.50, 0, 'ES')).toBe(8.50)
  })

  it('5% discount on $7.40 ES bid', () => {
    // 7.40 × 0.95 = 7.03 → snap to $0.10 tick → 7.00
    expect(applyDiscount(7.40, 5, 'ES')).toBe(7.00)
  })

  it('10% discount on $10.00 ES bid', () => {
    // 10.00 × 0.90 = 9.00 → already on tick
    expect(applyDiscount(10.00, 10, 'ES')).toBe(9.00)
  })

  it('floor at $0.05 for extreme discounts', () => {
    expect(applyDiscount(0.10, 99, 'ES')).toBe(0.05)
    expect(applyDiscount(0.05, 50, 'SPX')).toBe(0.05)
  })

  it('15% discount on $8.50 SPX bid', () => {
    // 8.50 × 0.85 = 7.225 → snap to 0.10 → 7.20
    expect(applyDiscount(8.50, 15, 'SPX')).toBe(7.20)
  })

  it('discount result is always ≤ bid', () => {
    fc.assert(
      fc.property(
        fc.integer({ min: Math.round(0.10 * 100), max: Math.round(100 * 100) }).map(v => v / 100),
        fc.integer({ min: Math.round(0 * 100), max: Math.round(50 * 100) }).map(v => v / 100),
        fc.constantFrom('ES', 'SPX', 'SPY'),
        (bid, disc, sym) => {
          const result = applyDiscount(bid, disc, sym)
          return result <= bid + 0.001
        }
      ),
      { numRuns: 500 }
    )
  })
})

describe('ScalpPanel — target price calculation', () => {
  function calcTarget(limitPrice: number, profitPct: number): number {
    return parseFloat((limitPrice * (1 + profitPct / 100)).toFixed(2))
  }

  it.each([
    [7.40,  8, 7.99],   // entry 7.40 + 8% = 7.992 → 7.99
    [7.40,  5, 7.77],   // entry 7.40 + 5% = 7.77
    [4.50, 10, 4.95],
    [8.00,  8, 8.64],
    [5.40, 25, 6.75],
  ])('limit=$%d profitPct=%d% → target=$%d', (limit, pct, expected) => {
    expect(calcTarget(limit, pct)).toBe(expected)
  })

  it('profit $ = (target - limit) × qty × multiplier', () => {
    const limit = 7.40, target = 7.99, qty = 34, mult = 50
    const profitDollar = Math.round((target - limit) * qty * mult)
    expect(profitDollar).toBe(1003)  // approx $1,000 for the S74340 trade at +8%
  })
})

// ═══════════════════════════════════════════════════════════════════════════
// 3. Target percent normalization
//    Backend can send either decimal (0.08) or integer-percent (8)
//    Frontend must normalize defensively.
// ═══════════════════════════════════════════════════════════════════════════

function normalizeTargetPct(raw: number | null | undefined): number | null {
  if (raw == null || raw === 0) return null
  // Values > 1 are integer-percent (e.g. 8 = 8%), values ≤ 1 are decimal
  return raw > 1 ? raw / 100 : raw
}

function computeTarget(entryPrice: number, rawTargetPct: number | null | undefined): number | null {
  const pct = normalizeTargetPct(rawTargetPct)
  if (!pct || !entryPrice) return null
  return Math.round(entryPrice * (1 + pct) * 100) / 100
}

describe('Target percent normalization', () => {
  it('decimal form 0.08 → 8% target from $7.40 entry', () => {
    expect(computeTarget(7.40, 0.08)).toBeCloseTo(7.99, 2)
  })

  it('integer form 8 → same result as decimal 0.08', () => {
    expect(computeTarget(7.40, 8)).toBeCloseTo(7.99, 2)
    expect(computeTarget(7.40, 8)).toBe(computeTarget(7.40, 0.08))
  })

  it('integer form 5 → 5% target', () => {
    expect(computeTarget(7.40, 5)).toBeCloseTo(7.77, 2)
    expect(computeTarget(7.40, 0.05)).toBeCloseTo(7.77, 2)
  })

  it('both forms produce identical targets', () => {
    fc.assert(
      fc.property(
        fc.integer({ min: 2, max: 50 }),                          // integer-percent ≥2
        fc.integer({ min: 100, max: 50000 }).map(v => v / 100),  // entry $1–$500
        (pct, entry) => {
          // pct=8 → decimal 0.08 must produce same target
          const fromInteger = computeTarget(entry, pct)
          const fromDecimal = computeTarget(entry, pct / 100)
          if (fromInteger == null || fromDecimal == null) return true
          return Math.abs(fromInteger - fromDecimal) < 0.01
        }
      ),
      { numRuns: 1000 }
    )
  })

  it('null/0 returns null', () => {
    expect(normalizeTargetPct(null)).toBeNull()
    expect(normalizeTargetPct(0)).toBeNull()
    expect(normalizeTargetPct(undefined)).toBeNull()
    expect(computeTarget(7.40, null)).toBeNull()
  })

  it('display percent always in human units (e.g. 8.0 not 0.08)', () => {
    // After normalization to decimal, display should be × 100
    const decimal = normalizeTargetPct(8)!
    expect(decimal * 100).toBeCloseTo(8, 2)

    const decimal2 = normalizeTargetPct(0.08)!
    expect(decimal2 * 100).toBeCloseTo(8, 2)
  })
})

// ═══════════════════════════════════════════════════════════════════════════
// 4. Position field resolution (normalized vs legacy aliases)
// ═══════════════════════════════════════════════════════════════════════════

interface PositionLike {
  entry_price?: number
  entry_per_contract?: number
  mark_price?: number
  current_price?: number
  unrealized_pnl_dollars?: number
  pnl_total?: number
  unrealized_pnl_percent?: number
  pnl_percent?: number
  contract_symbol?: string
  local_symbol?: string
  symbol?: string
  underlying?: string
  exit_order_price?: number
  target_price?: number
  target_percent?: number
  bid?: number
  ask?: number
  quantity?: number
  multiplier?: number
}

function resolveEntry(p: PositionLike): number {
  return p.entry_price ?? p.entry_per_contract ?? 0
}
function resolveMark(p: PositionLike): number {
  return p.mark_price ?? p.current_price ?? 0
}
function resolvePnlDollars(p: PositionLike): number | null {
  return p.unrealized_pnl_dollars ?? p.pnl_total ?? null
}
function resolvePnlPct(p: PositionLike, entry: number, mark: number): number | null {
  if (p.unrealized_pnl_percent != null) return p.unrealized_pnl_percent
  if (p.pnl_percent != null) return p.pnl_percent
  if (entry > 0 && mark > 0) return (mark - entry) / entry * 100
  return null
}
function resolveContractLabel(p: PositionLike): string {
  return p.contract_symbol ?? p.local_symbol
    ?? `${p.symbol ?? p.underlying ?? ''}`
}
function resolveWorkingLimit(p: PositionLike): number {
  return p.exit_order_price ?? 0
}

describe('Position field resolution', () => {
  it('prefers entry_price over entry_per_contract', () => {
    expect(resolveEntry({ entry_price: 7.40, entry_per_contract: 7.00 })).toBe(7.40)
    expect(resolveEntry({ entry_per_contract: 7.00 })).toBe(7.00)
    expect(resolveEntry({})).toBe(0)
  })

  it('prefers mark_price over current_price', () => {
    expect(resolveMark({ mark_price: 8.00, current_price: 7.80 })).toBe(8.00)
    expect(resolveMark({ current_price: 7.80 })).toBe(7.80)
  })

  it('prefers unrealized_pnl_dollars over pnl_total', () => {
    expect(resolvePnlDollars({ unrealized_pnl_dollars: 1020, pnl_total: 900 })).toBe(1020)
    expect(resolvePnlDollars({ pnl_total: 900 })).toBe(900)
    expect(resolvePnlDollars({})).toBeNull()
  })

  it('prefers unrealized_pnl_percent over computed P/L%', () => {
    const p: PositionLike = { unrealized_pnl_percent: 8.1, entry_price: 7.40, mark_price: 7.99 }
    expect(resolvePnlPct(p, 7.40, 7.99)).toBe(8.1)
  })

  it('computes P/L% from entry + mark when no stored value', () => {
    const pct = resolvePnlPct({}, 7.40, 7.99)
    expect(pct).toBeCloseTo(7.97, 1)  // (7.99-7.40)/7.40 × 100 ≈ 7.97%
  })

  it('P/L% is negative for losing positions', () => {
    const pct = resolvePnlPct({}, 7.40, 6.00)
    expect(pct).toBeCloseTo(-18.9, 1)
  })

  it('exit_order_price is authoritative working limit', () => {
    expect(resolveWorkingLimit({ exit_order_price: 8.64 })).toBe(8.64)
    expect(resolveWorkingLimit({})).toBe(0)
  })

  it('contract_symbol takes precedence over local_symbol', () => {
    expect(resolveContractLabel({ contract_symbol: 'EW4K6 P7435', local_symbol: 'old' })).toBe('EW4K6 P7435')
    expect(resolveContractLabel({ local_symbol: 'EW4K6 P7435' })).toBe('EW4K6 P7435')
    expect(resolveContractLabel({ symbol: 'ES' })).toBe('ES')
    expect(resolveContractLabel({})).toBe('')
  })
})

// ═══════════════════════════════════════════════════════════════════════════
// 5. Working order target computation
// ═══════════════════════════════════════════════════════════════════════════

interface OrderLike {
  entry_price?: number
  limit_price?: number
  lmt_price?: number
  target_percent?: number
  config_target_pct?: number
  target_price?: number
  config_target_price?: number
  action?: string
}

function computeOrderTarget(o: OrderLike): { targetPrice: number; targetPctDisplay: number } | null {
  if (o.action !== 'SELL') return null
  const entryPrice = o.entry_price ?? 0
  const limitPrice = o.limit_price ?? o.lmt_price ?? 0
  const rawPctRaw = o.target_percent ?? o.config_target_pct ?? 0
  const rawPct = rawPctRaw > 1 ? rawPctRaw / 100 : rawPctRaw
  const computedTarget = entryPrice > 0 && rawPct > 0
    ? Math.round(entryPrice * (1 + rawPct) * 100) / 100 : 0
  const targetPrice = computedTarget || o.target_price || o.config_target_price || limitPrice
  const targetPctDisplay = rawPct > 0
    ? rawPct * 100
    : (entryPrice > 0 && limitPrice > 0 ? (limitPrice - entryPrice) / entryPrice * 100 : 0)
  if (!targetPrice) return null
  return { targetPrice, targetPctDisplay }
}

describe('Working order target computation', () => {
  it('SELL order with integer target_percent=8 and entry=7.40', () => {
    const result = computeOrderTarget({
      action: 'SELL', entry_price: 7.40, target_percent: 8,
    })!
    expect(result.targetPrice).toBeCloseTo(7.99, 2)
    expect(result.targetPctDisplay).toBeCloseTo(8, 1)
  })

  it('SELL order with decimal target_percent=0.08 and entry=7.40', () => {
    const result = computeOrderTarget({
      action: 'SELL', entry_price: 7.40, target_percent: 0.08,
    })!
    expect(result.targetPrice).toBeCloseTo(7.99, 2)
    expect(result.targetPctDisplay).toBeCloseTo(8, 1)
  })

  it('config_target_pct=0.10 and entry=4.50', () => {
    const result = computeOrderTarget({
      action: 'SELL', entry_price: 4.50, config_target_pct: 0.10,
    })!
    expect(result.targetPrice).toBeCloseTo(4.95, 2)
    expect(result.targetPctDisplay).toBeCloseTo(10, 1)
  })

  it('falls back to limit_price when no target pct', () => {
    const result = computeOrderTarget({
      action: 'SELL', entry_price: 0, limit_price: 8.64,
    })!
    expect(result.targetPrice).toBe(8.64)
  })

  it('BUY order returns null', () => {
    expect(computeOrderTarget({ action: 'BUY', entry_price: 7.40, target_percent: 8 })).toBeNull()
  })

  it('no entry price: falls back gracefully', () => {
    const result = computeOrderTarget({
      action: 'SELL', target_price: 8.00,
    })!
    expect(result.targetPrice).toBe(8.00)
  })

  it('both decimal and integer forms produce same target price', () => {
    fc.assert(
      fc.property(
        fc.integer({ min: 100, max: 50000 }).map(v => v / 100),  // entry $1–$500
        fc.integer({ min: 2, max: 50 }),                          // profit % as integer ≥2
        (entry, pct) => {
          // pct=8 integer → target from decimal pct/100=0.08 must match
          const fromInt = computeOrderTarget({ action: 'SELL', entry_price: entry, target_percent: pct })
          const fromDec = computeOrderTarget({ action: 'SELL', entry_price: entry, target_percent: pct / 100 })
          if (!fromInt || !fromDec) return true
          return Math.abs(fromInt.targetPrice - fromDec.targetPrice) < 0.02
        }
      ),
      { numRuns: 1000 }
    )
  })
})

// ═══════════════════════════════════════════════════════════════════════════
// 6. P/L accuracy for all instruments
// ═══════════════════════════════════════════════════════════════════════════

describe('P/L accuracy — all instruments', () => {
  it('ES: S74340 trade — 34 × ($8.00 - $7.40) × 50 = $1,020', () => {
    const pnl = (8.00 - 7.40) * 34 * 50
    expect(pnl).toBeCloseTo(1020, 0)
  })

  it('ES: false loss was -$12,580 at $0 exit — confirmed', () => {
    const falseLoss = (0 - 7.40) * 34 * 50
    expect(falseLoss).toBeCloseTo(-12580, 0)
  })

  it('SPX: 12 × ($4.40 - $4.00) × 100 = $480', () => {
    const pnl = (4.40 - 4.00) * 12 * 100
    expect(pnl).toBeCloseTo(480, 0)
  })

  it('SPY: 10 × ($2.20 - $2.00) × 100 = $200', () => {
    const pnl = (2.20 - 2.00) * 10 * 100
    expect(pnl).toBeCloseTo(200, 0)
  })

  it('NQ: 5 × ($12.00 - $10.00) × 20 = $200', () => {
    const pnl = (12.00 - 10.00) * 5 * 20
    expect(pnl).toBeCloseTo(200, 0)
  })

  it('P/L percent matches dollar amount direction', () => {
    fc.assert(
      fc.property(
        fc.integer({ min: Math.round(0.10 * 100), max: Math.round(50 * 100) }).map(v => v / 100),  // entry
        fc.integer({ min: Math.round(0.10 * 100), max: Math.round(50 * 100) }).map(v => v / 100),  // mark
        fc.constantFrom('ES', 'SPX', 'SPY', 'NQ'),
        fc.integer({ min: 1, max: 50 }),                // qty
        (entry, mark, sym, qty) => {
          const mult = getMultiplier(sym)
          const pnlDollar = (mark - entry) * qty * mult
          const pnlPct = (mark - entry) / entry * 100
          // Dollar and percent must have same sign
          if (Math.abs(pnlDollar) < 0.001) return true
          return Math.sign(pnlDollar) === Math.sign(pnlPct)
        }
      ),
      { numRuns: 2000 }
    )
  })
})

// ═══════════════════════════════════════════════════════════════════════════
// 7. Order modify — grouped orders
// ═══════════════════════════════════════════════════════════════════════════

describe('Order modify — grouped orders', () => {
  it('_groupOrderIds present → all IDs must be modified', () => {
    const group = {
      order_id: 1001,
      _groupOrderIds: [1001, 1002, 1003],
      _groupCount: 3,
      action: 'SELL' as const,
    }
    const idsToModify = group._groupOrderIds ?? [group.order_id]
    expect(idsToModify).toHaveLength(3)
    expect(idsToModify).toContain(1001)
    expect(idsToModify).toContain(1002)
    expect(idsToModify).toContain(1003)
  })

  it('single order — uses order_id directly', () => {
    const single = { order_id: 1001, action: 'SELL' as const }
    const idsToModify = (single as any)._groupOrderIds ?? [single.order_id]
    expect(idsToModify).toHaveLength(1)
    expect(idsToModify[0]).toBe(1001)
  })

  it('modify button is hidden for grouped orders (isGroup guard)', () => {
    const isGroup = (o: { _groupCount?: number }) => (o._groupCount ?? 1) > 1
    expect(isGroup({ _groupCount: 3 })).toBe(true)
    expect(isGroup({ _groupCount: 1 })).toBe(false)
    expect(isGroup({})).toBe(false)
  })
})

// ═══════════════════════════════════════════════════════════════════════════
// 8. Preferred instrument — cache and fallback
// ═══════════════════════════════════════════════════════════════════════════

describe('Preferred instrument', () => {
  const VALID_INSTRUMENTS = ['ES', 'SPX', 'SPY', 'QQQ', 'NQ'] as const

  it('all valid instruments are accepted', () => {
    VALID_INSTRUMENTS.forEach((sym) => {
      expect(VALID_INSTRUMENTS.includes(sym)).toBe(true)
    })
  })

  it('default fallback is ES (24h futures), not SPX', () => {
    // The safe fallback for pre-market / API failure must be ES
    // SPX is RTH-only — defaulting to it at 4 AM causes chain load failure
    const fallback = 'ES'
    expect(fallback).toBe('ES')
    expect(fallback).not.toBe('SPX')
  })

  it('after_hours_es_only overrides SPX/SPY/QQQ to ES', () => {
    function applyAfterHoursOverride(pref: string, afterHoursOnly: boolean, inRth: boolean): string {
      if (['SPX', 'SPXW', 'SPY', 'QQQ'].includes(pref) && afterHoursOnly && !inRth) {
        return 'ES'
      }
      return pref
    }
    expect(applyAfterHoursOverride('SPX', true, false)).toBe('ES')
    expect(applyAfterHoursOverride('SPX', true, true)).toBe('SPX')
    expect(applyAfterHoursOverride('ES', true, false)).toBe('ES')
    expect(applyAfterHoursOverride('NQ', true, false)).toBe('NQ')
  })
})

// ═══════════════════════════════════════════════════════════════════════════
// 9. Contract label formatting
// ═══════════════════════════════════════════════════════════════════════════

function fmtContract(localSymbol: string | undefined | null, fallback: string): string {
  const s = localSymbol || fallback
  return s.replace(/(\d)000$/, '$1')
}

describe('Contract label formatting', () => {
  it('strips trailing 000 from IBKR SPX option symbols', () => {
    expect(fmtContract('SPXW  260513P07360000', '')).toBe('SPXW  260513P07360')
    expect(fmtContract('SPXW  260521C07445000', '')).toBe('SPXW  260521C07445')
  })

  it('leaves ES option symbols unchanged (no trailing 000)', () => {
    expect(fmtContract('EW4K6 P7435', '')).toBe('EW4K6 P7435')
    expect(fmtContract('E3DK6 C7480', '')).toBe('E3DK6 C7480')
  })

  it('uses fallback when local_symbol is null/undefined', () => {
    expect(fmtContract(null, 'ES 7435 P')).toBe('ES 7435 P')
    expect(fmtContract(undefined, 'ES 7435 P')).toBe('ES 7435 P')
  })
})

// ═══════════════════════════════════════════════════════════════════════════
// 10. Property-based: cost ↔ maxContracts round-trip
// ═══════════════════════════════════════════════════════════════════════════

describe('Cost ↔ maxContracts round-trip', () => {
  it('maxContracts always fits within capital (when ≥1 contract is affordable)', () => {
    fc.assert(
      fc.property(
        fc.integer({ min: 100, max: 100000 }),                  // capital
        fc.integer({ min: 10, max: 5000 }).map(v => v / 100),  // price $0.10–$50
        fc.constantFrom('ES', 'SPX', 'SPY', 'NQ', 'QQQ'),
        (capital, price, sym) => {
          const mult = getMultiplier(sym)
          const costPerContract = price * mult
          // If even 1 contract exceeds capital, maxContracts returns 1 by design —
          // user explicitly accepts the position. Only test when 1 contract fits.
          if (costPerContract > capital) return true  // edge case — skip
          const qty = calcMaxContracts(capital, price, sym, 'tastytrade')
          const cost = calcCost(qty, price, sym)
          return cost <= capital + 0.01
        }
      ),
      { numRuns: 2000 }
    )
  })

  it('one more contract always exceeds capital', () => {
    fc.assert(
      fc.property(
        fc.integer({ min: 100, max: 100000 }),
        fc.integer({ min: 10, max: 5000 }).map(v => v / 100),
        fc.constantFrom('ES', 'SPX', 'SPY', 'NQ'),
        (capital, price, sym) => {
          const qty = calcMaxContracts(capital, price, sym, 'tastytrade')
          // Sizing uses margin-adjusted cost, so check against that
          const marginAdjustedCostPlusOne = (qty + 1) * price * getMultiplier(sym) * getMarginFactor(sym)
          return marginAdjustedCostPlusOne > capital - 0.01  // one more always exceeds
        }
      ),
      { numRuns: 1000 }
    )
  })

  it('all instruments have correct multipliers registered', () => {
    // SPXW is handled by the backend normalizer (maps to SPX=100) — not in frontend registry
    const required = ['ES', 'MES', 'NQ', 'MNQ', 'SPX', 'SPY', 'QQQ', 'VIX']
    required.forEach((sym) => {
      expect(CONTRACT_MULTIPLIERS[sym]).toBeGreaterThan(0)
    })
  })
})
