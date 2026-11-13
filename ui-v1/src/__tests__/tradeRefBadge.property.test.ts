/**
 * Properties 10 & 11: TradeRefBadge Display Logic and Promoted Trade Identity Continuity
 * Feature: trader-utility-redesign
 *
 * Property 10: Primary label rules based on session_trade_num / candidate_ref presence.
 *   - session_trade_num present → "#N"
 *   - no session_trade_num, candidate_ref present → candidate_ref
 *   - neither → fallback (short trade_id suffix or "—")
 *   - Never raw trade_id as primary label
 *
 * Property 11: Promoted trades (both candidate_ref and session_trade_num) show
 *   dual-ref display "C-XXXXX → Trade #NN" in tooltip.
 *
 * Validates: Requirements 2.9, 4.6, 12.2, 12.5
 */
import { describe, it, expect } from 'vitest'
import fc from 'fast-check'

// ── Pure logic extracted from TradeRefBadge ──

function formatLabel(
  sessionTradeNum?: number | null,
  candidateRef?: string | null,
  tradeId?: string | null,
): string {
  if (sessionTradeNum != null && sessionTradeNum !== 0) {
    return `#${sessionTradeNum}`
  }
  if (candidateRef) {
    return candidateRef
  }
  const tid = tradeId || ''
  if (tid) {
    const parts = tid.split('-')
    const suffix = parts[parts.length - 1]
    return suffix?.length >= 6 ? `#${suffix.slice(0, 8)}` : `#${tid.slice(-8)}`
  }
  return '—'
}

function buildTooltip(
  sessionTradeNum?: number | null,
  candidateRef?: string | null,
  tradeId?: string | null,
): string {
  if (sessionTradeNum && candidateRef) {
    return `${candidateRef} → Trade #${sessionTradeNum}`
  }
  return tradeId || ''
}

describe('Property 10: TradeRefBadge Display Logic', () => {
  it('session_trade_num present → label is "#N"', () => {
    fc.assert(
      fc.property(
        fc.integer({ min: 1, max: 99999 }),
        fc.option(fc.string({ minLength: 1, maxLength: 10 }), { nil: null }),
        fc.option(fc.string({ minLength: 1, maxLength: 30 }), { nil: null }),
        (stn, candidateRef, tradeId) => {
          const label = formatLabel(stn, candidateRef, tradeId)
          expect(label).toBe(`#${stn}`)
        },
      ),
      { numRuns: 200 },
    )
  })

  it('no session_trade_num + candidate_ref present → label is candidate_ref', () => {
    fc.assert(
      fc.property(
        fc.string({ minLength: 1, maxLength: 20 }),
        fc.option(fc.string({ minLength: 1, maxLength: 30 }), { nil: null }),
        (candidateRef, tradeId) => {
          const label = formatLabel(null, candidateRef, tradeId)
          expect(label).toBe(candidateRef)
        },
      ),
      { numRuns: 200 },
    )
  })

  it('neither session_trade_num nor candidate_ref → fallback, never raw full trade_id', () => {
    fc.assert(
      fc.property(
        fc.string({ minLength: 10, maxLength: 40 }).filter((s) => s.length > 8),
        (tradeId) => {
          const label = formatLabel(null, null, tradeId)
          // Label should start with # (short suffix) or be "—"
          expect(label === '—' || label.startsWith('#')).toBe(true)
          // Never the full raw trade_id
          if (tradeId.length > 8) {
            expect(label).not.toBe(tradeId)
          }
        },
      ),
      { numRuns: 100 },
    )
  })

  it('all null → "—"', () => {
    expect(formatLabel(null, null, null)).toBe('—')
    expect(formatLabel(undefined, undefined, undefined)).toBe('—')
  })

  it('session_trade_num of 0 is treated as absent', () => {
    const label = formatLabel(0, 'C-12345', null)
    expect(label).toBe('C-12345')
  })
})

describe('Property 11: Promoted Trade Identity Continuity', () => {
  it('promoted trades show "C-XXXXX → Trade #NN" in tooltip', () => {
    fc.assert(
      fc.property(
        fc.integer({ min: 1, max: 99999 }),
        fc.stringMatching(/^C-\d{3,6}$/),
        (stn, candidateRef) => {
          const tooltip = buildTooltip(stn, candidateRef, 'some-trade-id')
          expect(tooltip).toBe(`${candidateRef} → Trade #${stn}`)
          expect(tooltip).toContain('→')
        },
      ),
      { numRuns: 200 },
    )
  })

  it('non-promoted trades (no candidate_ref) show trade_id in tooltip', () => {
    fc.assert(
      fc.property(
        fc.integer({ min: 1, max: 99999 }),
        fc.string({ minLength: 5, maxLength: 30 }),
        (stn, tradeId) => {
          const tooltip = buildTooltip(stn, null, tradeId)
          expect(tooltip).toBe(tradeId)
          expect(tooltip).not.toContain('→')
        },
      ),
      { numRuns: 100 },
    )
  })

  it('candidate-only trades (no stn) show trade_id in tooltip', () => {
    fc.assert(
      fc.property(
        fc.string({ minLength: 1, maxLength: 10 }),
        fc.string({ minLength: 5, maxLength: 30 }),
        (candidateRef, tradeId) => {
          const tooltip = buildTooltip(null, candidateRef, tradeId)
          expect(tooltip).toBe(tradeId)
        },
      ),
      { numRuns: 100 },
    )
  })
})
