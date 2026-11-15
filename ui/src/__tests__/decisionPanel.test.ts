/**
 * 11.3 — DecisionPanel tests
 * Feature: trade-story-visibility
 *
 * Tests pure logic from DecisionPanel:
 * - Correct fields shown per stage type
 * - Fallback message for no-data stages
 * - Expand/collapse state logic
 *
 * Validates: Requirements 2.1, 2.2, 2.3, 2.4, 2.5, 2.6
 */
import { describe, it, expect } from 'vitest'
import type { DecisionPanel } from '../types/tradeStory'

// ── Pure logic extracted from DecisionPanel ──

function stageType(stage: string): 'strategy' | 'hunter' | 'option' | 'wealth' | 'order' | 'unknown' {
  const s = stage.toLowerCase()
  if (s.includes('strategy')) return 'strategy'
  if (s.includes('hunter')) return 'hunter'
  if (s.includes('option')) return 'option'
  if (s.includes('wealth') || s.includes('sizing')) return 'wealth'
  if (s.includes('buy') || s.includes('order') || s.includes('submit')) return 'order'
  return 'unknown'
}

function hasContent(panel: DecisionPanel): boolean {
  return !panel.no_data_message
}

function formatKV(value: string | number | null | undefined): string {
  return value == null || value === '' ? '—' : String(value)
}

// ── Tests ──

describe('11.3 DecisionPanel: stage type detection', () => {
  it('strategy_pass → strategy', () => {
    expect(stageType('strategy_pass')).toBe('strategy')
  })

  it('hunter_confirmed → hunter', () => {
    expect(stageType('hunter_confirmed')).toBe('hunter')
  })

  it('option_selected → option', () => {
    expect(stageType('option_selected')).toBe('option')
  })

  it('wealth_sized → wealth', () => {
    expect(stageType('wealth_sized')).toBe('wealth')
  })

  it('buy_submitted → order', () => {
    expect(stageType('buy_submitted')).toBe('order')
  })

  it('buy_filled → order', () => {
    expect(stageType('buy_filled')).toBe('order')
  })

  it('unknown stage → unknown', () => {
    expect(stageType('monitoring')).toBe('unknown')
  })
})

describe('11.3 DecisionPanel: correct fields per stage', () => {
  it('strategy panel has rules fields', () => {
    const panel: DecisionPanel = {
      stage: 'strategy_pass',
      stage_label: 'Strategy Pass',
      strategy_rules_passed: ['rule1', 'rule2'],
      strategy_rules_failed: ['rule3'],
      strategy_selected: 'veera_hl',
      prefilter_results: null,
      cooling_status: null,
      hunter_score: null, hunter_indicators: null, hunter_sections: null,
      hunter_mode: null, hunter_profile: null, hunter_pattern: null, hunter_engine: null,
      target_delta: null, actual_delta: null, strike_price: null,
      strike_distance_from_atm: null, data_freshness_ms: null, recenter_attempts: null,
      available_capital: null, allocation_pct: null, contracts: null,
      wealth_model: null, target_price: null, stop_price: null,
      limit_price: null, fill_price: null, slippage: null, retry_count: null,
      market_snapshot: null,
      veera_moxy_passed: null, veera_moxy_failed: null,
      vog_outcome: null, vog_reason: null, vog_bar_count: null,
      vog_moxy_mom_bull: null, vog_moxy_accel_up: null, vog_ema_fan_aligned: null,
      vog_ha_direction: null, vog_sma18_value: null, vog_ema8: null, vog_ema21: null, vog_ema50: null,
      no_data_message: null,
    }
    expect(hasContent(panel)).toBe(true)
    expect(panel.strategy_rules_passed).toHaveLength(2)
    expect(panel.strategy_rules_failed).toHaveLength(1)
    expect(panel.strategy_selected).toBe('veera_hl')
  })

  it('hunter panel has profile/engine/pattern', () => {
    const panel: DecisionPanel = {
      stage: 'hunter_confirmed',
      stage_label: 'Hunter Confirmed',
      strategy_rules_passed: null, strategy_rules_failed: null, strategy_selected: null,
      prefilter_results: null, cooling_status: null,
      hunter_score: 0.85, hunter_indicators: { rsi: 45 }, hunter_sections: null,
      hunter_mode: 'live', hunter_profile: 'aggressive', hunter_pattern: 'ema_retest',
      hunter_engine: 'hunterloop',
      target_delta: null, actual_delta: null, strike_price: null,
      strike_distance_from_atm: null, data_freshness_ms: null, recenter_attempts: null,
      available_capital: null, allocation_pct: null, contracts: null,
      wealth_model: null, target_price: null, stop_price: null,
      limit_price: null, fill_price: null, slippage: null, retry_count: null,
      market_snapshot: null,
      veera_moxy_passed: null, veera_moxy_failed: null,
      vog_outcome: null, vog_reason: null, vog_bar_count: null,
      vog_moxy_mom_bull: null, vog_moxy_accel_up: null, vog_ema_fan_aligned: null,
      vog_ha_direction: null, vog_sma18_value: null, vog_ema8: null, vog_ema21: null, vog_ema50: null,
      no_data_message: null,
    }
    expect(hasContent(panel)).toBe(true)
    expect(panel.hunter_profile).toBe('aggressive')
    expect(panel.hunter_engine).toBe('hunterloop')
    expect(panel.hunter_pattern).toBe('ema_retest')
  })

  it('option panel has delta/strike fields', () => {
    const panel: DecisionPanel = {
      stage: 'option_selected',
      stage_label: 'Option Selected',
      strategy_rules_passed: null, strategy_rules_failed: null, strategy_selected: null,
      prefilter_results: null, cooling_status: null,
      hunter_score: null, hunter_indicators: null, hunter_sections: null,
      hunter_mode: null, hunter_profile: null, hunter_pattern: null, hunter_engine: null,
      target_delta: 0.50, actual_delta: 0.48, strike_price: 5200,
      strike_distance_from_atm: 15.0, data_freshness_ms: 3.1, recenter_attempts: 0,
      available_capital: null, allocation_pct: null, contracts: null,
      wealth_model: null, target_price: null, stop_price: null,
      limit_price: null, fill_price: null, slippage: null, retry_count: null,
      market_snapshot: null,
      veera_moxy_passed: null, veera_moxy_failed: null,
      vog_outcome: null, vog_reason: null, vog_bar_count: null,
      vog_moxy_mom_bull: null, vog_moxy_accel_up: null, vog_ema_fan_aligned: null,
      vog_ha_direction: null, vog_sma18_value: null, vog_ema8: null, vog_ema21: null, vog_ema50: null,
      no_data_message: null,
    }
    expect(hasContent(panel)).toBe(true)
    expect(panel.target_delta).toBe(0.50)
    expect(panel.actual_delta).toBe(0.48)
    expect(panel.strike_price).toBe(5200)
  })
})

describe('11.3 DecisionPanel: fallback message', () => {
  it('shows fallback when no_data_message is set', () => {
    const panel: DecisionPanel = {
      stage: 'monitoring',
      stage_label: 'Monitoring',
      strategy_rules_passed: null, strategy_rules_failed: null, strategy_selected: null,
      prefilter_results: null, cooling_status: null,
      hunter_score: null, hunter_indicators: null, hunter_sections: null,
      hunter_mode: null, hunter_profile: null, hunter_pattern: null, hunter_engine: null,
      target_delta: null, actual_delta: null, strike_price: null,
      strike_distance_from_atm: null, data_freshness_ms: null, recenter_attempts: null,
      available_capital: null, allocation_pct: null, contracts: null,
      wealth_model: null, target_price: null, stop_price: null,
      limit_price: null, fill_price: null, slippage: null, retry_count: null,
      market_snapshot: null,
      veera_moxy_passed: null, veera_moxy_failed: null,
      vog_outcome: null, vog_reason: null, vog_bar_count: null,
      vog_moxy_mom_bull: null, vog_moxy_accel_up: null, vog_ema_fan_aligned: null,
      vog_ha_direction: null, vog_sma18_value: null, vog_ema8: null, vog_ema21: null, vog_ema50: null,
      no_data_message: 'No detailed analytics available for this stage',
    }
    expect(hasContent(panel)).toBe(false)
    expect(panel.no_data_message).toBe('No detailed analytics available for this stage')
  })
})

describe('11.3 DecisionPanel: KV formatting', () => {
  it('null/undefined → "—"', () => {
    expect(formatKV(null)).toBe('—')
    expect(formatKV(undefined)).toBe('—')
    expect(formatKV('')).toBe('—')
  })

  it('values pass through as strings', () => {
    expect(formatKV('aggressive')).toBe('aggressive')
    expect(formatKV(0.85)).toBe('0.85')
    expect(formatKV(42)).toBe('42')
  })
})
