/**
 * TypeScript interfaces for the Trade Story API.
 * Maps to backend/app/core/trade_story_schemas.py
 */

export interface TimelineEntry {
  stage: string
  stage_label: string
  icon: string
  timestamp_utc: string
  duration_ms: number | null
  latency_to_next_ms: number | null
  latency_color: string | null
  details: Record<string, unknown>
  has_decision_panel: boolean
}

export interface LatencyWaterfallStage {
  stage_name: string
  stage_key: string
  duration_ms: number
  color: string
  fast_threshold_ms: number
  slow_threshold_ms: number
}

export interface LatencyWaterfall {
  stages: LatencyWaterfallStage[]
  total_signal_to_fill_ms: number
  is_v2: boolean
}

export interface DecisionPanel {
  stage: string
  stage_label: string
  // Strategy
  strategy_rules_passed: string[] | null
  strategy_rules_failed: string[] | null
  strategy_selected: string | null
  prefilter_results: Record<string, unknown> | null
  cooling_status: Record<string, unknown> | null
  // Strategy confirmation (formerly Hunter) — fields kept for legacy historical display
  hunter_score: number | null
  hunter_indicators: Record<string, unknown> | null
  hunter_sections: Record<string, unknown> | null
  hunter_mode: string | null
  hunter_profile: string | null
  hunter_pattern: string | null
  hunter_engine: string | null
  // Option
  target_delta: number | null
  actual_delta: number | null
  strike_price: number | null
  strike_distance_from_atm: number | null
  data_freshness_ms: number | null
  recenter_attempts: number | null
  // Wealth
  available_capital: number | null
  allocation_pct: number | null
  contracts: number | null
  wealth_model: string | null
  target_price: number | null
  stop_price: number | null
  // Order
  limit_price: number | null
  fill_price: number | null
  slippage: number | null
  retry_count: number | null
  // V2 market snapshot
  market_snapshot: Record<string, unknown> | null
  // Veera Moxy equity decision — full "LABEL(reason)" strings
  veera_moxy_passed: string[] | null
  veera_moxy_failed: string[] | null
  // VOG (Veera Option Gate) — option chart decision
  vog_outcome: string | null        // "GO" | "NO_GO" | "INSUFFICIENT_DATA" | "BYPASSED"
  vog_reason: string | null
  vog_bar_count: number | null
  vog_moxy_mom_bull: boolean | null
  vog_moxy_accel_up: boolean | null
  vog_ema_fan_aligned: boolean | null
  vog_ha_direction: string | null
  vog_sma18_value: number | null
  vog_ema8: number | null
  vog_ema21: number | null
  vog_ema50: number | null
  // Fallback
  no_data_message: string | null
}

export interface MarketContext {
  es_price_at_signal: number | null
  es_price_at_fill: number | null
  es_price_movement: number | null
  spx_price_at_signal: number | null
  vix_at_signal: number | null
  option_bid: number | null
  option_ask: number | null
  option_spread: number | null
  freshness_at_strategy_ms: number | null
  freshness_at_hunter_ms: number | null  // LEGACY: kept for historical records (HunterLoop retired)
  freshness_at_option_ms: number | null
  freshness_at_sizing_ms: number | null
  freshness_at_order_ms: number | null
}

export interface TradeSummary {
  trade_id: string
  session_trade_num: number | null
  direction: string
  direction_color: string
  underlying_symbol: string
  strategy_name: string
  scanner_name: string
  hunter_profile: string | null
  entry_price: number | null
  exit_price: number | null
  realized_pnl: number | null
  realized_pnl_pct: number | null
  pnl_color: string | null
  hold_time_display: string | null
  wealth_model: string | null
  contracts: number | null
  position_value: number | null
  close_reason_label: string | null
}

export interface DataCompleteness {
  lifecycle: boolean
  v2_context: boolean
  signal_log: boolean
  decision_log: boolean
  hunter_log: boolean
  exit_analysis: boolean
}

export interface TradeStoryResponse {
  summary: TradeSummary
  timeline: TimelineEntry[]
  latency_waterfall: LatencyWaterfall | null
  decision_panels: DecisionPanel[]
  market_context: MarketContext
  data_completeness: DataCompleteness
  signal_to_fill_ms: number | null
  is_v2: boolean
  is_active: boolean
}
