/**
 * Property 12: Flow Type Classification
 * Feature: trader-utility-redesign
 *
 * For all combinations of candidate_ref and session_trade_num presence,
 * the classifier returns exactly one of: "unresolved", "promoted", "normal"
 * — deterministic and exhaustive.
 *
 * Validates: Requirements 4.7
 */
import { describe, it, expect } from 'vitest'
import fc from 'fast-check'
import { classifyFlowType, type FlowType } from '../components/trading/StoryTimeline'

const VALID_FLOW_TYPES = new Set<FlowType>(['unresolved', 'promoted', 'normal'])

describe('Property 12: Flow Type Classification', () => {
  it('always returns exactly one valid flow type', () => {
    fc.assert(
      fc.property(
        fc.option(fc.stringMatching(/^C-\d{3,6}$/), { nil: null }),
        fc.option(fc.integer({ min: 1, max: 99999 }), { nil: null }),
        (candidateRef, sessionTradeNum) => {
          const result = classifyFlowType(candidateRef, sessionTradeNum)
          expect(VALID_FLOW_TYPES.has(result)).toBe(true)
        },
      ),
      { numRuns: 200 },
    )
  })

  it('candidate_ref + session_trade_num → "promoted"', () => {
    fc.assert(
      fc.property(
        fc.stringMatching(/^C-\d{3,6}$/),
        fc.integer({ min: 1, max: 99999 }),
        (candidateRef, stn) => {
          expect(classifyFlowType(candidateRef, stn)).toBe('promoted')
        },
      ),
      { numRuns: 100 },
    )
  })

  it('candidate_ref only (no stn) → "unresolved"', () => {
    fc.assert(
      fc.property(
        fc.stringMatching(/^C-\d{3,6}$/),
        (candidateRef) => {
          expect(classifyFlowType(candidateRef, null)).toBe('unresolved')
          expect(classifyFlowType(candidateRef, undefined)).toBe('unresolved')
        },
      ),
      { numRuns: 100 },
    )
  })

  it('no candidate_ref → "normal" regardless of stn', () => {
    fc.assert(
      fc.property(
        fc.option(fc.integer({ min: 1, max: 99999 }), { nil: null }),
        (stn) => {
          expect(classifyFlowType(null, stn)).toBe('normal')
          expect(classifyFlowType(undefined, stn)).toBe('normal')
        },
      ),
      { numRuns: 100 },
    )
  })

  it('classification is deterministic (same input → same output)', () => {
    fc.assert(
      fc.property(
        fc.option(fc.string({ minLength: 1, maxLength: 10 }), { nil: null }),
        fc.option(fc.integer({ min: 0, max: 99999 }), { nil: null }),
        (candidateRef, stn) => {
          const a = classifyFlowType(candidateRef, stn)
          const b = classifyFlowType(candidateRef, stn)
          expect(a).toBe(b)
        },
      ),
      { numRuns: 100 },
    )
  })
})
