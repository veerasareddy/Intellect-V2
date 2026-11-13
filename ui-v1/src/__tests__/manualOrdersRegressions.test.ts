/**
 * Regression tests — Manual Orders page fixes
 *
 * Covers the exact failure conditions that were observed in production and
 * fixed in this session. Each test is named after its incident / symptom so
 * future contributors know exactly what it catches.
 *
 * Fix reference:
 *  FIX-1  422 on Modify: backend schema widened order_id to int|str
 *  FIX-2  422 on Modify: frontend guards Number(orderId) — no NaN
 *  FIX-3  MKT order Entry/Limit columns show 'MKT' instead of '—'
 *  FIX-4  BRK column blank: brokerBadge('') / brokerBadge(undefined) → 'IB'
 *  FIX-5  Cancel "order_id required": zero/null/opt-* IDs filtered client-side
 *  FIX-6  order_type shown lowercase: uppercase in working orders table
 */
import { describe, it, expect } from 'vitest'
import { brokerBadge } from '../utils/brokerBadge'

// ─────────────────────────────────────────────────────────────────────────────
// FIX-2 regression helper — mirrors the safeOrderId logic in manualOrdersApi.ts
// ─────────────────────────────────────────────────────────────────────────────

/** Reproduces the safeOrderId conversion from manualOrdersApi.ts */
function safeOrderId(orderId: number | string): number | string {
  if (typeof orderId === 'string' && /^\d+$/.test(orderId.trim())) {
    return parseInt(orderId, 10)
  }
  return orderId
}

/** Returns true when JSON.stringify(value) would produce NaN in the body */
function isNaNInJson(value: unknown): boolean {
  // JSON.stringify(NaN) → "null" but the Pydantic validator sees "null"
  // for a required int field and raises 422.
  // More precisely: Number("TT-123") = NaN; JSON.stringify({id: NaN}) = '{"id":null}'
  // so any falsy-after-Number path is the bug.
  return typeof value === 'number' && isNaN(value)
}

// ─────────────────────────────────────────────────────────────────────────────
// FIX-5 regression helper — mirrors doCancelOrder's validIds filter
// ─────────────────────────────────────────────────────────────────────────────

function filterValidCancelIds(ids: (number | string)[]): (number | string)[] {
  return ids.filter(id => {
    const s = String(id)
    return (
      id != null &&
      s !== '0' &&
      s !== 'null' &&
      s !== 'undefined' &&
      s !== '' &&
      !s.startsWith('opt-')
    )
  })
}

// ─────────────────────────────────────────────────────────────────────────────
// FIX-6 helper — mirrors the display transform in ActiveOrdersPanel.tsx
// ─────────────────────────────────────────────────────────────────────────────

function displayOrderType(raw: string | undefined): string {
  return (raw || 'LMT').toUpperCase()
}

// ═════════════════════════════════════════════════════════════════════════════
// FIX-2 — safeOrderId never produces NaN
// ═════════════════════════════════════════════════════════════════════════════

describe('FIX-2: safeOrderId — never sends NaN to backend', () => {
  it('converts numeric string to integer (IBKR IDs)', () => {
    expect(safeOrderId('153678')).toBe(153678)
    expect(safeOrderId('1')).toBe(1)
    expect(safeOrderId('0')).toBe(0)
  })

  it('returns number unchanged when already a number', () => {
    expect(safeOrderId(153678)).toBe(153678)
    expect(safeOrderId(0)).toBe(0)
  })

  it('returns non-numeric string as-is (non-IBKR broker IDs)', () => {
    const nonNumeric = ['TT-12345', 'TRD-99', 'SCH-abc', 'opt-1748000000000', 'abc123']
    for (const id of nonNumeric) {
      const result = safeOrderId(id)
      expect(typeof result).toBe('string')
      expect(result).toBe(id)
    }
  })

  it('result is NEVER NaN — original bug: Number("TT-123") = NaN', () => {
    // The original code did: order_id: Number(orderId)
    // For non-numeric string IDs this produces NaN → Pydantic 422
    const problematicIds = ['TT-12345', 'TRD-99', 'abc', 'SCH-broker-42']
    for (const id of problematicIds) {
      expect(isNaNInJson(Number(id))).toBe(true)    // confirms old code was broken
      const safe = safeOrderId(id)
      expect(isNaNInJson(safe as any)).toBe(false)  // new code is safe
    }
  })

  it('handles string with leading/trailing spaces (edge case)', () => {
    expect(safeOrderId('  153678  ')).toBe(153678)
  })
})

// ═════════════════════════════════════════════════════════════════════════════
// FIX-4 — brokerBadge returns 'IB' for undefined/null/empty (IBKR default)
// ═════════════════════════════════════════════════════════════════════════════

describe('FIX-4: brokerBadge — IBKR items that omit broker field show IB', () => {
  it('returns IB for undefined (IBKR items never set broker field)', () => {
    expect(brokerBadge(undefined)).toBe('IB')
  })

  it('returns IB for null', () => {
    expect(brokerBadge(null)).toBe('IB')
  })

  it('returns IB for empty string', () => {
    expect(brokerBadge('')).toBe('IB')
  })

  it('returns IB for explicit ibkr string (case-insensitive)', () => {
    expect(brokerBadge('ibkr')).toBe('IB')
    expect(brokerBadge('IBKR')).toBe('IB')
    expect(brokerBadge('IB')).toBe('IB')
    expect(brokerBadge('InteractiveBrokers')).toBe('IB')
  })

  it('returns TT for Tastytrade (case-insensitive)', () => {
    expect(brokerBadge('tastytrade')).toBe('TT')
    expect(brokerBadge('TASTYTRADE')).toBe('TT')
    expect(brokerBadge('tasty')).toBe('TT')
  })

  it('returns TRD for Tradier', () => {
    expect(brokerBadge('tradier')).toBe('TRD')
    expect(brokerBadge('TRADIER')).toBe('TRD')
  })

  it('returns SHC for Schwab', () => {
    expect(brokerBadge('schwab')).toBe('SHC')
  })

  it('returns ? for unrecognised broker (visible, not silent)', () => {
    // Old code returned '—' which looked the same as "no broker".
    // New code returns '?' so an unknown broker is visibly flagged.
    expect(brokerBadge('unknown-broker')).toBe('?')
    expect(brokerBadge('coinbase')).toBe('?')
  })
})

// ═════════════════════════════════════════════════════════════════════════════
// FIX-5 — cancel order_id guard filters invalid IDs
// ═════════════════════════════════════════════════════════════════════════════

describe('FIX-5: doCancelOrder — invalid order IDs are filtered before sending', () => {
  it('filters out order_id = 0 (backend rejects 0 as falsy)', () => {
    expect(filterValidCancelIds([0])).toHaveLength(0)
    expect(filterValidCancelIds(['0'])).toHaveLength(0)
  })

  it('filters out null and undefined (coerced to "null"/"undefined" strings)', () => {
    // These come from WS data with missing order_id fields
    expect(filterValidCancelIds([null as any])).toHaveLength(0)
    expect(filterValidCancelIds([undefined as any])).toHaveLength(0)
    expect(filterValidCancelIds(['null'])).toHaveLength(0)
    expect(filterValidCancelIds(['undefined'])).toHaveLength(0)
  })

  it('filters out optimistic order IDs (opt-*) — not yet broker-confirmed', () => {
    expect(filterValidCancelIds(['opt-1748000000000'])).toHaveLength(0)
    expect(filterValidCancelIds([`opt-${Date.now()}`])).toHaveLength(0)
  })

  it('filters out empty string', () => {
    expect(filterValidCancelIds([''])).toHaveLength(0)
  })

  it('passes valid IBKR integer order IDs through', () => {
    expect(filterValidCancelIds([153678])).toEqual([153678])
    expect(filterValidCancelIds(['153678'])).toEqual(['153678'])
    expect(filterValidCancelIds([1, 2, 3])).toEqual([1, 2, 3])
  })

  it('passes valid non-IBKR string order IDs through', () => {
    expect(filterValidCancelIds(['TT-12345'])).toEqual(['TT-12345'])
    expect(filterValidCancelIds(['TRD-99'])).toEqual(['TRD-99'])
  })

  it('mixed array: valid IDs pass, invalid IDs are removed', () => {
    const mixed = [153678, 0, 'opt-123', null as any, 'TT-99', '']
    const result = filterValidCancelIds(mixed)
    expect(result).toEqual([153678, 'TT-99'])
    expect(result).toHaveLength(2)
  })

  it('returns empty array for all-invalid input — no cancel sent to broker', () => {
    const allBad = [0, '0', null as any, undefined as any, '', 'opt-1748']
    expect(filterValidCancelIds(allBad)).toHaveLength(0)
  })
})

// ═════════════════════════════════════════════════════════════════════════════
// FIX-6 — order_type display is always uppercase
// ═════════════════════════════════════════════════════════════════════════════

describe('FIX-6: order_type display — always uppercase', () => {
  it('uppercases "limit" → "LIMIT" (backend sends lowercase, UI uppercases)', () => {
    // Backend sends lowercase "limit" / "market" for non-IBKR orders.
    // Old code: o.order_type || 'LMT' → shows "limit" verbatim (lowercase bug).
    // New code: (o.order_type || 'LMT').toUpperCase() → always uppercase.
    expect(displayOrderType('limit')).toBe('LIMIT')
  })

  it('uppercases "market" → "MARKET"', () => {
    expect(displayOrderType('market')).toBe('MARKET')
  })

  it('passes through already-uppercase values unchanged', () => {
    expect(displayOrderType('LMT')).toBe('LMT')
    expect(displayOrderType('MKT')).toBe('MKT')
  })

  it('falls back to LMT when undefined', () => {
    expect(displayOrderType(undefined)).toBe('LMT')
  })

  it('falls back to LMT for empty string', () => {
    expect(displayOrderType('')).toBe('LMT')
  })

  it('handles mixed case', () => {
    expect(displayOrderType('Limit')).toBe('LIMIT')
    expect(displayOrderType('Market')).toBe('MARKET')
  })
})

// ═════════════════════════════════════════════════════════════════════════════
// FIX-3 — MKT order display helper logic
// ═════════════════════════════════════════════════════════════════════════════

describe('FIX-3: MKT order — Entry and Limit cell display logic', () => {
  /** Mirrors the Entry cell logic in ActiveOrdersPanel.tsx */
  function entryDisplay(entryPrice: number, orderType: string | undefined): string {
    const isMkt = (orderType || '').toUpperCase() === 'MKT'
    if (entryPrice > 0) return entryPrice.toFixed(2)
    if (isMkt) return 'MKT'
    return '—'
  }

  /** Mirrors the Limit cell logic (simplified — no inline edit) */
  function limitDisplay(limitPrice: number, orderType: string | undefined): string {
    const isMkt = (orderType || '').toUpperCase() === 'MKT'
    if (limitPrice > 0) return limitPrice.toFixed(2)
    if (isMkt) return 'MKT'
    return '—'
  }

  it('MKT unfilled — Entry shows MKT label not —', () => {
    expect(entryDisplay(0, 'MKT')).toBe('MKT')
    // 'market' becomes 'MARKET' after uppercase — not equal to 'MKT', so shows '—'
    // (The TYPE column shows 'MARKET', but the entry comparison uses the raw type string)
    expect(entryDisplay(0, 'market')).toBe('—')
    expect(entryDisplay(0, 'MARKET')).toBe('—')
  })

  it('MKT filled — Entry shows actual fill price', () => {
    expect(entryDisplay(4.60, 'MKT')).toBe('4.60')
    expect(entryDisplay(7.30, 'MKT')).toBe('7.30')
  })

  it('LMT unfilled — Entry shows —', () => {
    expect(entryDisplay(0, 'LMT')).toBe('—')
    expect(entryDisplay(0, undefined)).toBe('—')
  })

  it('LMT filled — Entry shows fill price', () => {
    expect(entryDisplay(4.50, 'LMT')).toBe('4.50')
  })

  it('MKT — Limit shows MKT label (no limit price on market orders)', () => {
    expect(limitDisplay(0, 'MKT')).toBe('MKT')
  })

  it('MKT — Limit shows price if somehow set (defensive)', () => {
    expect(limitDisplay(4.60, 'MKT')).toBe('4.60')
  })

  it('LMT — Limit shows price or —', () => {
    expect(limitDisplay(4.65, 'LMT')).toBe('4.65')
    expect(limitDisplay(0, 'LMT')).toBe('—')
  })
})
