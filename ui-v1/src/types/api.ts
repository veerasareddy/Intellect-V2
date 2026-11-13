export interface MOCImbalanceData {
  symbol: string
  timestamp: string | null
  side: 'BUY' | 'SELL' | null
  shares: number | null
  notional_usd: number | null
  price: number | null
  five_min_delta: number | null
  velocity: 'accelerating' | 'decelerating' | 'stable' | null
  risk_state: 'calm' | 'elevated' | 'extreme' | null
  in_moc_window: boolean
  stale: boolean
  error: string | null
}

export interface Envelope<T> {
  status: string
  reason?: string | null
  freshness_sec?: number | null
  timestamp?: string | null
  data: T
}

export interface PriceRow {
  symbol: string
  last: number | null
  bid: number | null
  ask: number | null
  timestamp?: string | null
  freshness_sec?: number | null
  status: string
}

export interface FlowSnapshot {
  symbol: string
  expiry?: string | null
  call_premium: number
  put_premium: number
  net_premium: number
  cp_ratio?: number | null
  delta_1m: number
  delta_5m: number
  trend: string
  contracts_expected: number
  contracts_live: number
  sample_count: number
  basis: string
}

export interface FlowPoint {
  ts: string
  calls: number
  puts: number
  net: number
}

export interface HealthDelta50Contract {
  strike: number | null
  delta: number | null
  age_sec: number | null
  bid: number | null
  ask: number | null
  status: string
}

export interface HealthSymbolInfo {
  chain_loaded: boolean
  greeks_count: number
  delta50: {
    C: HealthDelta50Contract
    P: HealthDelta50Contract
  }
  expiry?: string | null
  trading_class?: string | null
  front_month?: string | null
  option_underlying?: string | null
  strikes: number
  strike_range?: string | null
  greeks_range?: string | null
  atm_band?: {
    atm: number | null
    required?: number[] | null
    ready: boolean
  } | null
  session_active?: boolean
  chain_age_ms?: number | null
  greeks_age_ms?: number | null
  contracts_expected?: number
  contracts_live?: number
  degraded?: boolean
  degraded_reason?: string
}

export interface HealthFullSnapshot {
  status: string
  timestamp: string
  seq: number
  data_source?: 'runtime_store' | 'legacy_fallback' | 'degraded'
  runtime_info?: {
    data_source: string
    bootstrap_source: string
    runtime_link_status: string
    runtime_event_mode: string
    modules_wired: Record<string, boolean>
    event_counters: Record<string, number>
    sync_ages: Record<string, number | null>
  }
  degraded_reason?: string
  // V2 execution engine status
  v2_engine?: {
    running: boolean
    shadow_mode: boolean
    active_trade_count: number
    migration_percentage: number
  } | null
  // Runtime sync worker health (prices/options/positions/portfolio sync heartbeat)
  sync_worker?: {
    heartbeat_alive: boolean
    heartbeat_age_ms: number | null
    all_healthy: boolean
    continuous_running: boolean
    restart_count: number
    types: Record<string, {
      healthy: boolean
      age_ms: number | null
      consecutive_errors: number
    }>
  } | null
  // Pipeline monitor (V2 component health — same as /api/health/pipeline)
  pipeline_monitor?: {
    components: Record<string, { status: string; details: string; last_check: number }>
    trading_safe: boolean
    failed: string[]
  } | null
  // Configured market-data source + execution broker (from config_broker).
  // null/undefined means UNKNOWN — render it as unknown, never as a default.
  broker_routing?: {
    data_broker: string
    execution_broker: string
    same_broker: boolean
    environment: string
  } | null
  // Process metrics (CPU/Memory from psutil)
  process_metrics?: {
    memory_mb?: number
    memory_source?: 'phys_footprint' | 'rss'
    footprint_mb?: number | null
    warn_mb?: number
    restart_mb?: number
    rss_mb: number
    vms_mb: number
    cpu_percent: number
    uptime_seconds: number
    memory_status: 'healthy' | 'warning' | 'critical'
    threads: number
    open_fds: number | null
    gc_collections: number
    db_size_mb: number | null
  } | null
  // Broker connection metrics
  broker_metrics?: {
    latency_ms: number | null
    reconnects: number
    last_ping_age_s: number | null   // seconds since the last successful IBKR ping
  } | null
  // Market data metrics (slots breakdown, tick rate, bar cache)
  market_data_metrics?: {
    slots_by_type: { prices: number; greeks: number; other: number }
    tick_rate: number | null
    greek_events: number
    chain_contracts_expected: number
    chain_contracts_live: number
    timeframes_active: number
    total_bars_cached: number
  } | null
  data: {
    system: {
      running: boolean
      pid: number | null
      broker_connected: boolean
      tastytrade_connected?: boolean
      tradier_connected?: boolean
      schwab_connected?: boolean
      dxfeed_connected?: boolean
      broker_config?: {
        data_broker: string
        execution_broker: string
        same_broker: boolean
      }
      shutdown: boolean
      environment: string
      dry_run: boolean
      controls: {
        start: boolean
        stop: boolean
        restart: boolean
      }
      degraded?: boolean
      degraded_reason?: string
    }
    prices: Record<string, number | null>
    symbols: Record<string, HealthSymbolInfo>
    instrument: {
      primary_trade: string
      configured_trade?: string
    }
    mdm: {
      total: number
      limit: number
      available?: number
      by_owner: Record<string, number>
    }
    es_gate: { open: boolean; label: string }
    candles: Array<{ symbol: string; timeframe: string; bars: number; ok: boolean; age_sec?: number | null; status?: 'ok' | 'stale' | 'no_data' }>
    es_2m_closes: number[]
    es_2m_timestamps: string[]
    greek_streaming: Record<string, number>
    strategy_scanners: string[]
    freshness: any
  }
}

export interface PortfolioSystemState {
  running: boolean
  pid: number | null
  broker_connected: boolean
  shutdown: boolean
  environment: string
  dry_run: boolean
  controls: {
    start: boolean
    stop: boolean
    restart: boolean
  }
}

export interface PortfolioAccountSnapshot {
  net_liq?: number | null
  cash?: number | null
  pos_val?: number | null
  margin?: number | null
  margin_pct?: number | null
  buying_power?: number | null
  available?: number | null
  excess?: number | null
  day_trades_remaining?: number | null
}

export interface PortfolioPnLSnapshot {
  unrealized?: number | null
  realized?: number | null
  combined?: number | null
  daily?: number | null
  today_trades?: number | null
}

export interface PortfolioPositionsSummary {
  open?: number | null
  total_contracts?: number | null
  winners?: number | null
  losers?: number | null
  best?: string | null
  worst?: string | null
}

export interface PortfolioTradeAnalytics {
  total?: number | null
  wins?: number | null
  losses?: number | null
  open?: number | null
  win_rate?: number | null
  gross_pnl?: number | null
  avg_win?: number | null
  avg_loss?: number | null
  avg_hold?: string | null
  roi?: number | null
}

export interface PortfolioTradeRow {
  num?: number | string | null
  trade_id?: string | null
  session_trade_num?: number | null
  symbol?: string | null
  contract?: string | null
  direction?: string | null
  strategy?: string | null
  qty?: number | string | null
  entry_price?: number | null
  exit_price?: number | null
  duration?: string | null
  pnl?: number | null
  pct?: number | null
  outcome?: string | null
  entry_time?: string | null
  hold_seconds?: number | null
  environment?: string | null
}

export interface PortfolioFullSnapshot {
  status: string
  reason?: string | null
  freshness_sec?: number | null
  timestamp?: string | null
  data: {
    source: string
    system: PortfolioSystemState
    portfolio: {
      generated_at?: string | null
      seq: number
      timestamp?: string | null
      account: PortfolioAccountSnapshot
      pnl: PortfolioPnLSnapshot
      positions_summary: PortfolioPositionsSummary
      trade_analytics: PortfolioTradeAnalytics
      trades: PortfolioTradeRow[]
    }
  }
}

export type WatchdogDetail =
  | string
  | {
      label?: string | null
      value?: string | number | boolean | null
      status?: string | null
      [key: string]: unknown
    }

export interface WatchdogEvent {
  ts?: string | null
  phase?: string | null
  status?: string | null
  title: string
  details?: WatchdogDetail[]
  trade_id?: string | null
}

export interface WatchdogFullSnapshot {
  status: string
  reason?: string | null
  freshness_sec?: number | null
  timestamp?: string | null
  data: {
    source: string
    system: PortfolioSystemState
    watchdog: {
      generated_at?: string | null
      seq: number
      active_trade?: string | null
      event_count: number
      trade_ids: string[]
      events: WatchdogEvent[]
    }
    orders: {
      source: string
      open_orders: Record<string, unknown>[]
      positions: Record<string, unknown>[]
      recent_fills: Record<string, unknown>[]
      timestamp?: string | null
    }
  }
}

export interface AlertItem {
  ts?: string | null
  level?: string | null
  title?: string | null
  message?: string | null
  source?: string | null
  direction?: string | null
  strike?: number | string | null
  symbol?: string | null
  details?: Array<string | number | boolean | null>
  delta?: number | null
  trade_id?: string | null
}

export interface TradeDiarySnapshot {
  found: boolean
  trade_id?: string | null
  model_name?: string | null
  week?: number | null
  trade_num?: number | null
  strategy_name?: string | null
  instrument?: string | null
  direction?: string | null
  option_desc?: string | null
  contracts?: number | null
  entry_price?: number | null
  entry_time?: string | null
  target_price?: number | null
  exit_price?: number | null
  exit_time?: string | null
  time_in_trade?: string | null
  gross_pnl?: number | null
  outcome?: string | null
  chart_2m?: string | null
  chart_5m_spy?: string | null
  vix_view?: string | null
  cpr_view?: string | null
  notes?: string | null
  strike?: number | null
  profit_pct?: number | null
  actual_pct?: number | null
  status?: string | null
  performance_outcome?: string | null
  close_source?: string | null
}

export interface AlertsTradeContext {
  trade_id: string
  selected: boolean
  strategy_name?: string | null
  direction?: string | null
  latest_alert_title?: string | null
  latest_watchdog_title?: string | null
  alerts: {
    count: number
    levels: Record<string, number>
    items: AlertItem[]
  }
  diary: TradeDiarySnapshot
  positions: OrderPositionRow[]
  orders: WorkingOrderRow[]
  watchdog: {
    event_count: number
    events: WatchdogEvent[]
  }
}

export interface AlertsFullSnapshot {
  status: string
  reason?: string | null
  freshness_sec?: number | null
  timestamp?: string | null
  data: {
    source: string
    system: PortfolioSystemState
    alerts: {
      generated_at?: string | null
      seq: number
      items: AlertItem[]
      count: number
      trade_ids: string[]
      strategy_scanners: string[]
      bucket_counts: Record<string, number>
      selected_trade?: string | null
      focus_trade?: string | null
    }
    orders: {
      source: string
      open_orders: WorkingOrderRow[]
      positions: OrderPositionRow[]
      recent_fills: OrderFillRow[]
      timestamp?: string | null
    }
    watchdog: {
      generated_at?: string | null
      active_trade?: string | null
      event_count: number
      events: WatchdogEvent[]
    }
    trade_context?: AlertsTradeContext | null
  }
}

export interface AnalyticsSourceInfo {
  db_path: string
  db_label: string
  requested_environment: string
  selected_environment: string
  total_trades: number
  closed_trades: number
  open_pending: number
  daily_rows: number
  history_start?: string | null
  history_end?: string | null
  history_days: number
  wealth_seed?: number | null
}

export interface AnalyticsSummary {
  closed_trades: number
  open_pending: number
  abandoned: number
  wins: number
  losses: number
  realized_pnl: number
  expectancy: number
  avg_winner: number
  avg_loser: number
  avg_pct: number
  best_trade: number
  worst_trade: number
  avg_hold_minutes: number
  win_rate: number
  profit_factor: number
}

export interface AnalyticsTodaySummary {
  date: string
  closed_trades: number
  wins: number
  losses: number
  realized_pnl: number
  expectancy: number
  win_rate: number
}

export interface AnalyticsRecentSummary {
  window: string
  closed_trades: number
  wins: number
  losses: number
  realized_pnl: number
  expectancy: number
  win_rate: number
}

export interface AnalyticsFunnel {
  signals_fired: number
  decisions_passed: number
  decisions_blocked: number
  hunts_started: number
  hunts_matched: number
  hunts_timeout: number
  hunts_aborted: number
  trades_opened: number
  trades_closed: number
  closed_winners: number
  closed_losers: number
  abandoned: number
  decision_pass_rate: number
  signal_to_trade_rate: number
  hunt_to_trade_rate: number
  trade_to_win_rate: number
}

export interface AnalyticsInsight {
  tone: 'positive' | 'negative' | 'warning' | 'info'
  title: string
  value?: string | null
  detail: string
}

export interface AnalyticsBlockerRow {
  rule_name: string
  blocked_count: number
  strategies?: string | null
}

export interface AnalyticsStrategyRow {
  strategy_name: string
  closed_trades: number
  wins: number
  losses: number
  realized_pnl: number
  expectancy: number
  avg_pct: number
  avg_hold_minutes: number
  directions?: string | null
  win_rate: number
  grade: 'repeat' | 'watch' | 'review'
}

export interface AnalyticsHourRow {
  entry_hour: number
  label: string
  closed_trades: number
  wins: number
  losses: number
  realized_pnl: number
  expectancy: number
  win_rate: number
}

export interface AnalyticsStrategyHourRow {
  strategy_name: string
  entry_hour: number
  label: string
  closed_trades: number
  wins: number
  losses: number
  realized_pnl: number
  expectancy: number
  win_rate: number
}

export interface AnalyticsDirectionRow {
  direction: string
  closed_trades: number
  wins: number
  losses: number
  realized_pnl: number
  expectancy: number
  win_rate: number
}

export interface AnalyticsMonthRow {
  month: string
  closed_trades: number
  wins: number
  losses: number
  realized_pnl: number
  expectancy: number
  win_rate: number
}

export interface AnalyticsDailyRow {
  date: string
  trades: number
  wins: number
  losses: number
  win_rate: number
  realized_pnl: number
  signals_fired: number
  hunts_started: number
  avg_hold_seconds: number
  decision_pass_rate: number
  hunter_hit_rate: number  // kept for backward compat — always 0 after HunterLoop retirement
}

// AnalyticsHunterRow kept for backward compat — always empty after HunterLoop retirement
export interface AnalyticsHunterRow {
  strategy_name: string
  hunts_started: number
  matched_count: number
  timeout_count: number
  aborted_count: number
  avg_duration_seconds: number
  realized_pnl: number
  hit_rate: number
}

export interface AnalyticsEquityPoint {
  label: string
  trade_id?: string | null
  cumulative_pnl: number
  capital?: number | null
}

export interface AnalyticsTradeRow {
  id: number
  trade_id?: string | null
  session_trade_num?: number | null
  trade_num?: number | null
  strategy_name?: string | null
  instrument?: string | null
  direction?: string | null
  option_desc?: string | null
  contracts?: number | null
  entry_price?: number | null
  entry_time?: string | null
  created_at?: string | null
  target_price?: number | null
  exit_price?: number | null
  exit_time?: string | null
  gross_pnl?: number | null
  actual_pct?: number | null
  status?: string | null
  performance_outcome?: string | null
  close_source?: string | null
  close_reason?: string | null
  notes?: string | null
  hold_seconds?: number | null
}

export interface AnalyticsSnapshot {
  generated_at: string
  seq: number
  source_info?: AnalyticsSourceInfo | null
  summary: AnalyticsSummary
  today: AnalyticsTodaySummary
  recent: AnalyticsRecentSummary
  funnel: AnalyticsFunnel
  insights: AnalyticsInsight[]
  blockers: AnalyticsBlockerRow[]
  strategies: AnalyticsStrategyRow[]
  hours: AnalyticsHourRow[]
  strategy_hours: AnalyticsStrategyHourRow[]
  directions: AnalyticsDirectionRow[]
  months: AnalyticsMonthRow[]
  daily_history: AnalyticsDailyRow[]
  hunter_summary: AnalyticsHunterRow[]
  equity_curve: AnalyticsEquityPoint[]
  trade_history: AnalyticsTradeRow[]
  wealth_seed?: number | null
}

export interface AnalyticsFullSnapshot {
  status: string
  reason?: string | null
  freshness_sec?: number | null
  timestamp?: string | null
  data: {
    source: string
    system: PortfolioSystemState
    analytics: AnalyticsSnapshot
  }
}

export interface RejectionInsight {
  tone: 'positive' | 'negative' | 'warning' | 'info'
  title: string
  value?: string | null
  detail: string
}

export interface RejectionStatisticSummary {
  total_failures: number
  rejected: number
  canceled: number
  timeout: number
  validation: number
  cleanup_completed: number
  cleanup_pending: number
  cleanup_failed: number
  active_issues: number
  broker_events: number
  unique_trades: number
}

export interface RejectionCodeRow {
  error_code: number
  count: number
  sample_message?: string | null
}

export interface RejectionSourceRow {
  source: string
  cause: string
  count: number
}

export interface RejectionCleanupRow {
  cleanup_status: string
  count: number
}

export interface RejectionIssueRow {
  order_id?: number | string | null
  trade_id?: string | null
  trade_linkable: boolean
  issue_class: string
  severity: string
  symbol: string
  action?: string | null
  status?: string | null
  raw_status?: string | null
  detail?: string | null
  limit_price?: number | null
  quote_age?: number | null
  crossed_duration?: number | null
}

export interface RejectionCommunicationRow {
  sequence?: number | null
  event_type: string
  timestamp?: string | null
  trade_id?: string | null
  trade_linkable: boolean
  order_id?: number | string | null
  summary: string
  detail?: string | null
  tone: string
  payload?: Record<string, unknown> | null
}

export interface RejectionFailureRow {
  order_id: number
  trade_id?: string | null
  trade_linkable: boolean
  timestamp?: string | null
  failure_type: string
  category: 'rejected' | 'canceled' | 'timeout' | 'validation'
  severity: string
  error_code?: number | null
  error_label?: string | null
  error_message?: string | null
  symbol?: string | null
  strike?: number | null
  right?: string | null
  expiry?: string | null
  contract_label: string
  trading_class?: string | null
  submitted_price?: number | null
  cleanup_status: string
  cleanup_timestamp?: string | null
  notes?: string | null
  root_cause?: number | null
  derived_errors: Array<string | number>
  cancel_cause?: string | null
  cancel_source?: string | null
  state_before?: Record<string, unknown> | null
  state_after?: Record<string, unknown> | null
  age_minutes?: number | null
}

export interface RejectionsSnapshot {
  generated_at: string
  seq: number
  trade_ids: string[]
  statistics: RejectionStatisticSummary
  by_code: RejectionCodeRow[]
  by_source: RejectionSourceRow[]
  by_cleanup: RejectionCleanupRow[]
  insights: RejectionInsight[]
  active_issues: RejectionIssueRow[]
  communications: RejectionCommunicationRow[]
  failures: RejectionFailureRow[]
}

export interface RejectionsFullSnapshot {
  status: string
  reason?: string | null
  freshness_sec?: number | null
  timestamp?: string | null
  data: {
    source: string
    system: PortfolioSystemState
    rejections: RejectionsSnapshot
  }
}

export interface WealthSnapshot {
  generated_at?: string | null
  seq: number
  model_name: string
  current_week: number
  current_capital: number
  /** wealth_state.sizing_credit — Σ PLAN_FLOOR_CREDIT (sizing allowance, not money). Absent/null = unknown. */
  sizing_credit?: number | null
  trade_cap?: number | null
  phase?: string | null
  trades_this_week?: number | null
  week_realized_pnl?: number | null
  week_target?: number | null
  trade_start?: number | null
  t1?: number | null
  t2?: number | null
  t3?: number | null
  start_capital?: number | null
  held_amt?: number | null
  cum_withdraw?: number | null
  total?: number | null
  progress_pct?: number | null
  status?: string | null
}

export interface WealthPlanRow {
  week: number
  start_capital?: number | null
  trade_start?: number | null
  t1?: number | null
  t2?: number | null
  t3?: number | null
  held_pct?: number | null
  held_amt?: number | null
  profit?: number | null
  end_week?: number | null
  withdraw_pct?: number | null
  withdraw_amt?: number | null
  roll?: number | null
  cum_withdraw?: number | null
  total?: number | null
  phase?: string | null
  trade_cap?: number | null
  notes?: string | null
}

export interface WealthFullSnapshot {
  status: string
  reason?: string | null
  freshness_sec?: number | null
  /** Freshness rule from the backend (derived from the publish interval). */
  stale_after_sec?: number | null
  offline_after_sec?: number | null
  timestamp?: string | null
  data: {
    source: string
    system: PortfolioSystemState
    wealth: WealthSnapshot
    plan: {
      model_name: string
      row_count: number
      current_row?: WealthPlanRow | null
      rows: WealthPlanRow[]
    }
  }
}

export interface WealthModelInfo {
  name: string
  starting_capital: number
  profit_model_pct: number
  is_active: boolean
}

export interface WealthModelsResponse {
  active_model: string
  models: WealthModelInfo[]
}

export interface OrderPositionRow {
  // Identity
  position_id?: string | null
  trade_id?: string | number | null
  con_id?: number | string | null
  broker_position_key?: string | null
  
  // Contract
  underlying?: string | null
  contract?: string | null
  contract_symbol?: string | null
  local_symbol?: string | null
  symbol?: string | null
  option_desc?: string | null
  asset_type?: string | null
  option_right?: string | null
  right?: string | null
  strike?: number | null
  expiry?: string | null
  multiplier?: number | null
  
  // Position state
  quantity?: number | string | null
  quantity_abs?: number | string | null
  side?: string | null
  direction?: string | null
  
  // Prices
  entry?: number | string | null
  entry_per_contract?: number | null
  entry_price?: number | null
  current?: number | string | null
  current_price?: number | null
  mark_price?: number | null
  bid?: number | string | null
  ask?: number | string | null
  mid?: number | string | null
  
  // P/L
  unrealized_pnl_dollars?: number | null
  unrealized_pnl_percent?: number | null
  pnl_pct?: number | string | null
  pnl_dollar?: number | string | null
  pnl_total?: number | null
  
  // Exit capabilities
  exit_action?: string | null
  close_action?: string | null
  can_limit_exit?: boolean | null
  can_market_exit?: boolean | null
  
  // Target/Stop
  target?: number | string | null
  target_price?: number | null
  target_percent?: number | null  // Strategy target % (e.g., 0.06 for 6%)
  stop_price?: number | null
  target_enabled?: boolean | null
  stop_enabled?: boolean | null
  stop_stage?: number | null
  
  // Working exit order (separate from strategy target)
  exit_order_price?: number | null
  exit_order_deviation_reason?: string | null  // Why exit order differs from target (LOSS_PROTECTION, MANUAL_OVERRIDE, MISSING_EXIT_ORDER)
  profit_pct?: number | null  // Alias for target_percent
  
  // Working orders
  has_working_exit_order?: boolean | null
  working_exit_order_ids?: string[] | null
  
  // Metadata
  status?: string | null
  data_source?: string | null
  as_of?: string | null
  quote_age_sec?: number | null
  age_sec?: number | null
  
  // Invariants
  invariants_passed?: boolean | null
  invariant_errors?: string[] | null
  policy_violation?: string | null
  raw_broker_quantity?: number | null
  target_missing_reason?: string | null

  /** Broker's own instrument class: OPT | FOP | FUT | CRYPTO | STK | CASH … */
  sec_type?: string | null
  /**
   * Why can_limit_exit / can_market_exit are false, so the UI can explain a
   * disabled button instead of looking broken.
   * POLICY_VIOLATION | UNSUPPORTED_INSTRUMENT:<secType> | BROKER_DISCONNECTED | NO_QUANTITY
   */
  exit_blocked_reason?: string | null

  // Legacy lifecycle fields
  entry_time?: string | null
  entry_ts?: string | null
  stage?: string | null
  current_stage?: string | null
  session_trade_num?: number | null
}

export interface WorkingOrderRow {
  order_id?: number | string | null
  action?: string | null
  symbol?: string | null
  local_symbol?: string | null
  right?: string | null
  strike?: number | string | null
  qty?: number | string | null
  lmt_price?: number | null
  order_type?: string | null
  status?: string | null
  parent_id?: number | string | null
  trade_id?: string | number | null
  session_trade_num?: number | null
  entry_price?: number | null
  current_price?: number | null
  bid?: number | null
  ask?: number | null
  con_id?: number | string | null
  error_msg?: string | null
  quote_age?: number | null
  crossed_duration?: number | null
  raw_status?: string | null
  // Target model: computed from entry + configured profit %
  target_price?: number | null
  target_percent?: number | null
  // Original config target (from position normalizer, never changes after placement)
  config_target_price?: number | null
  config_target_pct?: number | null
}

export interface OrderFillRow {
  symbol?: string | null
  side?: string | null
  qty?: number | string | null
  price?: number | null
  ts?: string | null
}

export interface OrderEventRow {
  sequence?: number | null
  event_type?: string | null
  payload?: Record<string, unknown> | null
  ts?: string | null
}

export interface OrdersSnapshotData {
  open_orders: WorkingOrderRow[]
  positions: OrderPositionRow[]
  recent_fills: OrderFillRow[]
  open_order_count: number
  position_count: number
  recent_events: OrderEventRow[]
  event_sequence: number
  stream_sequence?: number
  system: PortfolioSystemState
}

export interface OrdersFullSnapshot extends Envelope<OrdersSnapshotData> {}

export interface TradeActionResult {
  success: boolean
  message: string
  trade_id?: string | number | null
  con_id?: number | string | null
  order_id?: number | string | null
  action?: string | null
  price?: number | null
  cancelled?: number | null
  closed?: number | null
  errors?: string[] | null
}

export interface ReadinessRow {
  component: string
  status: string
  reason?: string | null
  timestamp?: string | null
}

export interface ChainData {
  symbol: string
  expiry?: string | null
  atm_strike?: number | null
  width: number
  contracts_expected: number
  contracts_live: number
  contract_keys: string[]
  last_rotation_ts?: string | null
}

export interface InstrumentSummary {
  primary_trade: string
  execution_anchor: string
  spx_last?: number | null
  es_last?: number | null
  regime: string
  confirmations: Record<string, string>
}

export interface SystemStatus {
  running: boolean
  broker_connected: boolean
  reconnect_attempts: number
  last_connect_ts?: string | null
  pid?: number | null
  environment?: string | null
  dry_run?: boolean | null
  portfolio_timestamp?: string | null
}

export type ConfigValue = string | number | boolean | null | Array<string | number | boolean | null>

export interface ConfigField {
  key: string
  label: string
  kind: 'string' | 'boolean' | 'integer' | 'number' | 'json'
  description: string
}

export interface ConfigDomainMeta {
  name: string
  label: string
  fields: ConfigField[]
}

export interface ConfigMeta {
  environment: string
  active_environment?: string
  engine_status?: string
  pending_changes?: string[]
  restart_required_for_changes?: boolean
  source_of_truth?: string
  domains: ConfigDomainMeta[]
  feature_toggle_count: number
  ui_preference_count: number
}

export interface ConfigDomainListItem {
  name: string
  label: string
  updated_at?: string | null
  field_count: number
}

export interface ConfigDomainPayload {
  domain: string
  label: string
  values: Record<string, ConfigValue>
  fields: ConfigField[]
  updated_at?: string | null
}

export interface FeatureToggleRow {
  key: string
  enabled: boolean
  description: string
  updated_at?: string | null
}

export interface FeatureTogglePayload {
  environment: string
  values: FeatureToggleRow[]
}

export interface UiPreferencesPayload {
  environment: string
  values: Record<string, ConfigValue>
  updated_at?: string | null
}

export interface ConfigExportPayload {
  environment: string
  output_dir: string
  summary: Record<string, number>
}

export interface ConfigValidationIssue {
  target: string
  field?: string
  message: string
}

export interface ConfigValidationResult {
  valid: boolean
  environment: string
  checked_at: string
  errors: ConfigValidationIssue[]
  warnings: ConfigValidationIssue[]
  summary: {
    domain_count: number
    feature_toggle_count: number
    ui_preference_count: number
  }
}
