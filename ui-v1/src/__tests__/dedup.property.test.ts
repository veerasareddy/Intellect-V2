/**
 * Property 6: Candidate Deduplication
 * Feature: trader-utility-redesign
 *
 * Dedup key is composite: candidate_ref + environment (e.g., "C-12058:paper").
 * Each unique composite key appears exactly once in final state, reflecting last update.
 * Same candidate_ref in different environments can coexist as separate entries.
 *
 * Validates: Requirements 2.8
 */
import { describe, it, expect } from 'vitest'
import fc from 'fast-check'
import { applyEvents, candidateDedupKey, type CandidateMap, type ActiveTradeMap } from '../live/useTradeCenterChannel'
import type { TradeCenterEvent, TradeCenterCandidateData } from '../types/ws'

const envArb = fc.constantFrom('paper', 'live')
const candidateRefArb = fc.stringMatching(/^C-\d{3,6}$/)

function makeCandidateData(ref: string, env: string, symbol?: string): TradeCenterCandidateData {
  return {
    candidate_ref: ref,
    trade_id: `trade-${ref}-${env}`,
    underlying_symbol: symbol || 'ES',
    direction: 'bullish',
    strategy_name: 'EMA Retest',
    signal_timestamp: new Date().toISOString(),
    current_stage: 'scanner_signal',
    environment: env,
  }
}

describe('Property 6: Candidate Deduplication', () => {
  it('each unique composite key appears exactly once after multiple upserts', () => {
    fc.assert(
      fc.property(
        fc.array(
          fc.tuple(candidateRefArb, envArb),
          { minLength: 2, maxLength: 30 },
        ),
        (updates) => {
          const candidates: CandidateMap = new Map()
          const active: ActiveTradeMap = new Map()

          const events: TradeCenterEvent[] = updates.map(([ref, env]) => ({
            type: 'candidate_update' as const,
            action: 'upsert' as const,
            key: candidateDedupKey(ref, env),
            data: makeCandidateData(ref, env),
          }))

          const result = applyEvents(candidates, active, events)

          // Count unique keys
          const expectedKeys = new Set(updates.map(([ref, env]) => candidateDedupKey(ref, env)))
          expect(result.candidates.size).toBe(expectedKeys.size)

          // Each key appears exactly once
          for (const key of expectedKeys) {
            expect(result.candidates.has(key)).toBe(true)
          }
        },
      ),
      { numRuns: 200 },
    )
  })

  it('last update wins for same composite key', () => {
    fc.assert(
      fc.property(
        candidateRefArb,
        envArb,
        fc.array(fc.constantFrom('SPX', 'ES', 'NQ', 'QQQ'), { minLength: 2, maxLength: 10 }),
        (ref, env, symbols) => {
          const candidates: CandidateMap = new Map()
          const active: ActiveTradeMap = new Map()
          const key = candidateDedupKey(ref, env)

          const events: TradeCenterEvent[] = symbols.map((sym) => ({
            type: 'candidate_update' as const,
            action: 'upsert' as const,
            key,
            data: makeCandidateData(ref, env, sym),
          }))

          const result = applyEvents(candidates, active, events)
          expect(result.candidates.size).toBe(1)
          // Last symbol wins
          const lastSymbol = symbols[symbols.length - 1]
          expect(result.candidates.get(key)?.underlying_symbol).toBe(lastSymbol)
        },
      ),
      { numRuns: 100 },
    )
  })

  it('same candidate_ref in different environments coexist', () => {
    fc.assert(
      fc.property(
        candidateRefArb,
        (ref) => {
          const candidates: CandidateMap = new Map()
          const active: ActiveTradeMap = new Map()

          const events: TradeCenterEvent[] = [
            { type: 'candidate_update', action: 'upsert', key: candidateDedupKey(ref, 'paper'), data: makeCandidateData(ref, 'paper') },
            { type: 'candidate_update', action: 'upsert', key: candidateDedupKey(ref, 'live'), data: makeCandidateData(ref, 'live') },
          ]

          const result = applyEvents(candidates, active, events)
          // Both should exist
          expect(result.candidates.size).toBe(2)
          expect(result.candidates.has(candidateDedupKey(ref, 'paper'))).toBe(true)
          expect(result.candidates.has(candidateDedupKey(ref, 'live'))).toBe(true)
        },
      ),
      { numRuns: 100 },
    )
  })

  it('remove deletes the correct composite key only', () => {
    fc.assert(
      fc.property(
        candidateRefArb,
        (ref) => {
          const candidates: CandidateMap = new Map()
          const active: ActiveTradeMap = new Map()

          const paperKey = candidateDedupKey(ref, 'paper')
          const liveKey = candidateDedupKey(ref, 'live')

          const setupEvents: TradeCenterEvent[] = [
            { type: 'candidate_update', action: 'upsert', key: paperKey, data: makeCandidateData(ref, 'paper') },
            { type: 'candidate_update', action: 'upsert', key: liveKey, data: makeCandidateData(ref, 'live') },
          ]
          const afterSetup = applyEvents(candidates, active, setupEvents)
          expect(afterSetup.candidates.size).toBe(2)

          // Remove paper only
          const removeEvents: TradeCenterEvent[] = [
            { type: 'candidate_update', action: 'remove', key: paperKey },
          ]
          const afterRemove = applyEvents(afterSetup.candidates, afterSetup.active, removeEvents)
          expect(afterRemove.candidates.size).toBe(1)
          expect(afterRemove.candidates.has(paperKey)).toBe(false)
          expect(afterRemove.candidates.has(liveKey)).toBe(true)
        },
      ),
      { numRuns: 100 },
    )
  })
})
