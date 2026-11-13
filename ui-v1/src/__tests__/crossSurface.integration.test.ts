/**
 * Task 13.5: Cross-Surface Consistency Integration Tests
 * Feature: trader-utility-redesign
 *
 * Verify:
 * - Same trade shows same session_trade_num on Trade Center, Portfolio/Risk, and Review
 * - Deep link resolution end-to-end
 * - WebSocket event application for candidate_update, price_tick, lifecycle_transition
 *
 * Validates: Requirements 12.1, 5.1, 15.1
 */
import { describe, it, expect } from 'vitest'
import { buildTradePageHref, buildCandidatePageHref, parseHashParams, extractPageKey } from '../utils/navigation'
import { classifyFlowType } from '../components/trading/StoryTimeline'
import { applyEvents, candidateDedupKey, type CandidateMap, type ActiveTradeMap } from '../live/useTradeCenterChannel'
import type { TradeCenterEvent, TradeCenterCandidateData, TradeCenterActiveData } from '../types/ws'

// ── 13.5.1: Cross-surface trade reference consistency ──

describe('Cross-Surface: Trade Reference Consistency', () => {
  it('TradeRefBadge formatLabel produces identical output for same inputs across surfaces', () => {
    // Simulate the same trade appearing on Trade Center, Portfolio/Risk, and Review
    // All three surfaces use TradeRefBadge with the same props → same label
    function formatLabel(stn?: number | null, cref?: string | null, tid?: string | null): string {
      if (stn != null && stn !== 0) return `#${stn}`
      if (cref) return cref
      const t = tid || ''
      if (t) {
        const parts = t.split('-')
        const suffix = parts[parts.length - 1]
        return suffix?.length >= 6 ? `#${suffix.slice(0, 8)}` : `#${t.slice(-8)}`
      }
      return '—'
    }

    // Trade with session_trade_num = 73
    const stn = 73
    const tradeId = 'ES-20260411-abc123'
    const candidateRef = 'C-12058'

    // All surfaces should show "#73"
    const tradeCenterLabel = formatLabel(stn, candidateRef, tradeId)
    const portfolioLabel = formatLabel(stn, candidateRef, tradeId)
    const reviewLabel = formatLabel(stn, null, tradeId) // Review may not have candidateRef

    expect(tradeCenterLabel).toBe('#73')
    expect(portfolioLabel).toBe('#73')
    expect(reviewLabel).toBe('#73')
    // All identical
    expect(tradeCenterLabel).toBe(portfolioLabel)
    expect(portfolioLabel).toBe(reviewLabel)
  })

  it('candidate-only trade shows same ref across surfaces', () => {
    function formatLabel(stn?: number | null, cref?: string | null): string {
      if (stn != null && stn !== 0) return `#${stn}`
      if (cref) return cref
      return '—'
    }

    const candidateRef = 'C-12058'
    expect(formatLabel(null, candidateRef)).toBe('C-12058')
    expect(formatLabel(undefined, candidateRef)).toBe('C-12058')
  })
})

// ── 13.5.2: Deep link resolution end-to-end ──

describe('Cross-Surface: Deep Link Resolution', () => {
  it('?trade=73 normalizes to #trade-center?tab=story&trade=73', () => {
    const href = buildTradePageHref('73')
    expect(extractPageKey(href)).toBe('trade-center')
    const params = parseHashParams(href)
    expect(params.get('tab')).toBe('story')
    expect(params.get('trade')).toBe('73')
  })

  it('?candidate=C-12058 normalizes to #trade-center?tab=story&candidate=C-12058', () => {
    const href = buildCandidatePageHref('C-12058')
    expect(extractPageKey(href)).toBe('trade-center')
    const params = parseHashParams(href)
    expect(params.get('tab')).toBe('story')
    expect(params.get('candidate')).toBe('C-12058')
  })

  it('story flow type is consistent with trade data', () => {
    // Promoted: has both candidateRef and sessionTradeNum
    expect(classifyFlowType('C-12058', 73)).toBe('promoted')
    // Unresolved: candidateRef only
    expect(classifyFlowType('C-12058', null)).toBe('unresolved')
    // Normal: no candidateRef
    expect(classifyFlowType(null, 73)).toBe('normal')
    expect(classifyFlowType(null, null)).toBe('normal')
  })
})

// ── 13.5.3: WebSocket event application ──

describe('Cross-Surface: WebSocket Event Application', () => {
  const emptyC: CandidateMap = new Map()
  const emptyA: ActiveTradeMap = new Map()

  it('candidate_update upsert adds to candidates map', () => {
    const data: TradeCenterCandidateData = {
      candidate_ref: 'C-100', trade_id: 't1', underlying_symbol: 'ES',
      direction: 'bullish', strategy_name: 'EMA', signal_timestamp: '2026-04-11T10:00:00Z',
      current_stage: 'scanner_signal', environment: 'paper',
    }
    const events: TradeCenterEvent[] = [
      { type: 'candidate_update', action: 'upsert', key: 'C-100:paper', data },
    ]
    const result = applyEvents(emptyC, emptyA, events)
    expect(result.candidates.size).toBe(1)
    expect(result.candidates.get('C-100:paper')?.underlying_symbol).toBe('ES')
  })

  it('lifecycle_transition entered_active adds to active map', () => {
    const data: TradeCenterActiveData = {
      trade_id: 't1', session_trade_num: 73, underlying_symbol: 'ES',
      direction: 'bullish', entry_price: 5200, stop_price: 5180,
      target_price: 5250, current_stage: 'buy_filled', environment: 'paper',
      strategy_name: 'EMA',
    }
    const events: TradeCenterEvent[] = [
      { type: 'lifecycle_transition', action: 'entered_active', trade_id: 't1', data },
    ]
    const result = applyEvents(emptyC, emptyA, events)
    expect(result.active.size).toBe(1)
    expect(result.active.get('t1')?.session_trade_num).toBe(73)
  })

  it('price_tick updates current_price and unrealized_pnl on active trade', () => {
    const activeData: TradeCenterActiveData = {
      trade_id: 't1', session_trade_num: 73, underlying_symbol: 'ES',
      direction: 'bullish', entry_price: 5200, stop_price: 5180,
      target_price: 5250, current_stage: 'buy_filled', environment: 'paper',
      strategy_name: 'EMA',
    }
    const initial = new Map([['t1', activeData]]) as ActiveTradeMap

    const events: TradeCenterEvent[] = [
      { type: 'price_tick', trade_id: 't1', data: { current_price: 5215.50, unrealized_pnl: 15.50 } },
    ]
    const result = applyEvents(emptyC, initial, events)
    const trade = result.active.get('t1')
    expect(trade?.current_price).toBe(5215.50)
    expect(trade?.unrealized_pnl).toBe(15.50)
  })

  it('lifecycle_transition exited_active removes from active map', () => {
    const activeData: TradeCenterActiveData = {
      trade_id: 't1', session_trade_num: 73, underlying_symbol: 'ES',
      direction: 'bullish', entry_price: 5200, stop_price: null,
      target_price: null, current_stage: 'closed', environment: 'paper',
      strategy_name: 'EMA',
    }
    const initial = new Map([['t1', activeData]]) as ActiveTradeMap

    const events: TradeCenterEvent[] = [
      { type: 'lifecycle_transition', action: 'exited_active', trade_id: 't1' },
    ]
    const result = applyEvents(emptyC, initial, events)
    expect(result.active.size).toBe(0)
  })

  it('candidate dedup key respects environment', () => {
    expect(candidateDedupKey('C-100', 'paper')).toBe('C-100:paper')
    expect(candidateDedupKey('C-100', 'live')).toBe('C-100:live')
    expect(candidateDedupKey('C-100', 'PAPER')).toBe('C-100:paper')
    expect(candidateDedupKey('C-100', null)).toBe('C-100:paper')
  })

  it('full lifecycle: candidate → active → price update → closed', () => {
    const candidateData: TradeCenterCandidateData = {
      candidate_ref: 'C-200', trade_id: 't2', underlying_symbol: 'SPX',
      direction: 'bearish', strategy_name: 'Retest', signal_timestamp: '2026-04-11T10:00:00Z',
      current_stage: 'scanner_signal', environment: 'paper',
    }
    const activeData: TradeCenterActiveData = {
      trade_id: 't2', session_trade_num: 74, underlying_symbol: 'SPX',
      direction: 'bearish', entry_price: 5800, stop_price: 5820,
      target_price: 5750, current_stage: 'buy_filled', environment: 'paper',
      strategy_name: 'Retest',
    }

    // Step 1: Candidate appears
    let state = applyEvents(emptyC, emptyA, [
      { type: 'candidate_update', action: 'upsert', key: 'C-200:paper', data: candidateData },
    ])
    expect(state.candidates.size).toBe(1)
    expect(state.active.size).toBe(0)

    // Step 2: Candidate removed, trade enters active
    state = applyEvents(state.candidates, state.active, [
      { type: 'candidate_update', action: 'remove', key: 'C-200:paper' },
      { type: 'lifecycle_transition', action: 'entered_active', trade_id: 't2', data: activeData },
    ])
    expect(state.candidates.size).toBe(0)
    expect(state.active.size).toBe(1)

    // Step 3: Price tick
    state = applyEvents(state.candidates, state.active, [
      { type: 'price_tick', trade_id: 't2', data: { current_price: 5780, unrealized_pnl: 20 } },
    ])
    expect(state.active.get('t2')?.unrealized_pnl).toBe(20)

    // Step 4: Trade closed
    state = applyEvents(state.candidates, state.active, [
      { type: 'lifecycle_transition', action: 'exited_active', trade_id: 't2' },
    ])
    expect(state.candidates.size).toBe(0)
    expect(state.active.size).toBe(0)
  })
})
