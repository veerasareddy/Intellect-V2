/**
 * Property 15: Deep Link Parameter Parsing
 * Feature: trader-utility-redesign
 *
 * Verify constructing URL and parsing back extracts correct reference value and type.
 * - session_trade_num (positive int) → ?trade={value}
 * - trade_id (pattern XXX-YYYYMMDD-XXXXXX) → ?trade={value}
 * - candidate_ref (pattern C-XXXXX) → ?candidate={value}
 *
 * Validates: Requirements 5.1, 5.3
 */
import { describe, it, expect } from 'vitest'
import fc from 'fast-check'
import { buildTradePageHref, buildCandidatePageHref, parseHashParams, extractPageKey } from '../utils/navigation'

/** Classify a reference string into its type */
function classifyRef(ref: string): 'session_trade_num' | 'candidate_ref' | 'trade_id' {
  if (/^\d+$/.test(ref)) return 'session_trade_num'
  if (/^C-\d+$/.test(ref)) return 'candidate_ref'
  return 'trade_id'
}

describe('Property 15: Deep Link Parameter Parsing', () => {
  it('session_trade_num round-trips through trade href', () => {
    fc.assert(
      fc.property(
        fc.integer({ min: 1, max: 99999 }),
        (stn) => {
          const href = buildTradePageHref(String(stn))
          const params = parseHashParams(href)
          expect(params.get('trade')).toBe(String(stn))
          expect(extractPageKey(href)).toBe('trade-center')
          expect(params.get('tab')).toBe('story')
        },
      ),
      { numRuns: 200 },
    )
  })

  it('trade_id round-trips through trade href', () => {
    fc.assert(
      fc.property(
        fc.stringMatching(/^[A-Z]{2,4}-\d{8}-[a-f0-9]{6}$/),
        (tradeId) => {
          const href = buildTradePageHref(tradeId)
          const params = parseHashParams(href)
          expect(params.get('trade')).toBe(tradeId)
          expect(extractPageKey(href)).toBe('trade-center')
        },
      ),
      { numRuns: 200 },
    )
  })

  it('candidate_ref round-trips through candidate href', () => {
    fc.assert(
      fc.property(
        fc.stringMatching(/^C-\d{3,6}$/),
        (candidateRef) => {
          const href = buildCandidatePageHref(candidateRef)
          const params = parseHashParams(href)
          expect(params.get('candidate')).toBe(candidateRef)
          expect(extractPageKey(href)).toBe('trade-center')
          expect(params.get('tab')).toBe('story')
        },
      ),
      { numRuns: 200 },
    )
  })

  it('reference type classification is deterministic', () => {
    fc.assert(
      fc.property(
        fc.oneof(
          fc.integer({ min: 1, max: 99999 }).map(String),
          fc.stringMatching(/^C-\d{3,6}$/),
          fc.stringMatching(/^[A-Z]{2,4}-\d{8}-[a-f0-9]{6}$/),
        ),
        (ref) => {
          const a = classifyRef(ref)
          const b = classifyRef(ref)
          expect(a).toBe(b)
          expect(['session_trade_num', 'candidate_ref', 'trade_id']).toContain(a)
        },
      ),
      { numRuns: 200 },
    )
  })

  it('candidate refs always classified as candidate_ref', () => {
    fc.assert(
      fc.property(
        fc.stringMatching(/^C-\d{3,6}$/),
        (ref) => {
          expect(classifyRef(ref)).toBe('candidate_ref')
        },
      ),
      { numRuns: 100 },
    )
  })

  it('numeric strings always classified as session_trade_num', () => {
    fc.assert(
      fc.property(
        fc.integer({ min: 1, max: 99999 }).map(String),
        (ref) => {
          expect(classifyRef(ref)).toBe('session_trade_num')
        },
      ),
      { numRuns: 100 },
    )
  })
})
