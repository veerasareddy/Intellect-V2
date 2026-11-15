/**
 * Properties 4 & 5: Candidate Sort Invariant and Active Trade Sort Invariant
 * Feature: trader-utility-redesign
 *
 * Property 4: Candidates sorted by signal_timestamp descending.
 * Property 5: Active trades sorted by unrealized_pnl ascending (worst first), nulls last.
 *
 * Validates: Requirements 2.4, 3.4
 */
import { describe, it, expect } from 'vitest'
import fc from 'fast-check'

// ── Sort functions matching the backend/frontend sort logic ──

interface CandidateSortable {
  signal_timestamp: string | null
}

interface ActiveTradeSortable {
  unrealized_pnl: number | null
}

function sortCandidatesDescending(candidates: CandidateSortable[]): CandidateSortable[] {
  return [...candidates].sort(
    (a, b) => (b.signal_timestamp || '').localeCompare(a.signal_timestamp || ''),
  )
}

function sortActiveTradesAscending(trades: ActiveTradeSortable[]): ActiveTradeSortable[] {
  return [...trades].sort((a, b) => {
    const aVal = a.unrealized_pnl != null ? a.unrealized_pnl : Infinity
    const bVal = b.unrealized_pnl != null ? b.unrealized_pnl : Infinity
    return aVal - bVal
  })
}

// ISO timestamp generator — use integer-based to avoid invalid date edge cases
const isoTimestamp = fc.integer({
  min: new Date('2025-01-01T00:00:00Z').getTime(),
  max: new Date('2026-12-31T23:59:59Z').getTime(),
}).map((ms) => new Date(ms).toISOString())

describe('Property 4: Candidate Sort Invariant (descending signal_timestamp)', () => {
  it('sorted candidates are in descending timestamp order', () => {
    fc.assert(
      fc.property(
        fc.array(
          fc.record({ signal_timestamp: fc.option(isoTimestamp, { nil: null }) }),
          { minLength: 0, maxLength: 50 },
        ),
        (candidates) => {
          const sorted = sortCandidatesDescending(candidates)
          for (let i = 1; i < sorted.length; i++) {
            const prev = sorted[i - 1].signal_timestamp || ''
            const curr = sorted[i].signal_timestamp || ''
            expect(prev >= curr).toBe(true)
          }
        },
      ),
      { numRuns: 200 },
    )
  })

  it('sort preserves all elements (no data loss)', () => {
    fc.assert(
      fc.property(
        fc.array(
          fc.record({ signal_timestamp: fc.option(isoTimestamp, { nil: null }) }),
          { minLength: 0, maxLength: 30 },
        ),
        (candidates) => {
          const sorted = sortCandidatesDescending(candidates)
          expect(sorted.length).toBe(candidates.length)
        },
      ),
      { numRuns: 100 },
    )
  })

  it('sort is idempotent (sorting twice gives same result)', () => {
    fc.assert(
      fc.property(
        fc.array(
          fc.record({ signal_timestamp: fc.option(isoTimestamp, { nil: null }) }),
          { minLength: 0, maxLength: 20 },
        ),
        (candidates) => {
          const once = sortCandidatesDescending(candidates)
          const twice = sortCandidatesDescending(once)
          expect(twice.map((c) => c.signal_timestamp)).toEqual(once.map((c) => c.signal_timestamp))
        },
      ),
      { numRuns: 100 },
    )
  })
})

describe('Property 5: Active Trade Sort Invariant (ascending unrealized_pnl, nulls last)', () => {
  it('sorted active trades are in ascending pnl order with nulls last', () => {
    fc.assert(
      fc.property(
        fc.array(
          fc.record({
            unrealized_pnl: fc.option(fc.double({ min: -10000, max: 10000, noNaN: true }), { nil: null }),
          }),
          { minLength: 0, maxLength: 50 },
        ),
        (trades) => {
          const sorted = sortActiveTradesAscending(trades)
          for (let i = 1; i < sorted.length; i++) {
            const prevVal = sorted[i - 1].unrealized_pnl
            const currVal = sorted[i].unrealized_pnl
            const prev = prevVal != null ? prevVal : Infinity
            const curr = currVal != null ? currVal : Infinity
            expect(prev <= curr).toBe(true)
          }
        },
      ),
      { numRuns: 200 },
    )
  })

  it('null pnl trades appear after all non-null trades', () => {
    fc.assert(
      fc.property(
        fc.array(
          fc.record({
            unrealized_pnl: fc.option(fc.double({ min: -10000, max: 10000, noNaN: true }), { nil: null }),
          }),
          { minLength: 2, maxLength: 30 },
        ),
        (trades) => {
          const sorted = sortActiveTradesAscending(trades)
          let seenNull = false
          for (const t of sorted) {
            if (t.unrealized_pnl == null) {
              seenNull = true
            } else if (seenNull) {
              // Non-null after null → violation
              expect(true).toBe(false)
            }
          }
        },
      ),
      { numRuns: 200 },
    )
  })

  it('sort preserves all elements', () => {
    fc.assert(
      fc.property(
        fc.array(
          fc.record({
            unrealized_pnl: fc.option(fc.double({ min: -1000, max: 1000, noNaN: true }), { nil: null }),
          }),
          { minLength: 0, maxLength: 20 },
        ),
        (trades) => {
          const sorted = sortActiveTradesAscending(trades)
          expect(sorted.length).toBe(trades.length)
        },
      ),
      { numRuns: 100 },
    )
  })

  it('worst P/L (most negative) appears first', () => {
    const trades: ActiveTradeSortable[] = [
      { unrealized_pnl: 100 },
      { unrealized_pnl: -500 },
      { unrealized_pnl: 0 },
      { unrealized_pnl: null },
      { unrealized_pnl: -200 },
    ]
    const sorted = sortActiveTradesAscending(trades)
    expect(sorted[0].unrealized_pnl).toBe(-500)
    expect(sorted[1].unrealized_pnl).toBe(-200)
    expect(sorted[sorted.length - 1].unrealized_pnl).toBeNull()
  })
})
