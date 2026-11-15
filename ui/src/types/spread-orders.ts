/**
 * TypeScript types for the Manual Spread Orders feature.
 *
 * @product Intellect Fin Lab
 */

// ═══════════════════════════════════════════════════════════════════════════════
// STRATEGY TYPES
// ═══════════════════════════════════════════════════════════════════════════════

export type SpreadStrategy = 'credit_spread' | 'iron_condor' | 'straddle' | 'strangle'
export type SpreadDirection = 'PUT' | 'CALL' | 'BOTH' | 'STRADDLE' | 'STRANGLE'
export type SpreadStatus =
  | 'submitted' | 'pending_fill' | 'filled' | 'closing'
  | 'closed' | 'rejected' | 'cancelled' | 'close_failed' | 'orphan'
export type PriceMode = 'natural' | 'mid' | 'aggressive'
export type ExitReason =
  | 'profit_target' | 'stop_loss' | 'gamma_shield' | 'breach_shield'
  | 'eod_shield' | 'time_stop' | 'daily_limit' | 'manual' | 'expired'

// ═══════════════════════════════════════════════════════════════════════════════
// RESOLVED LEG
// ═══════════════════════════════════════════════════════════════════════════════

export interface ResolvedLeg {
  strike: number
  right: 'C' | 'P'
  action: 'BUY' | 'SELL'
  delta?: number | null
  bid?: number | null
  ask?: number | null
  mid?: number | null
  con_id?: string | null
}

// ═══════════════════════════════════════════════════════════════════════════════
// CALCULATIONS
// ═══════════════════════════════════════════════════════════════════════════════

export interface SpreadCalculations {
  netCredit: number       // Positive = credit, negative = debit
  maxLoss: number         // Total max loss in dollars
  maxProfit: number       // Total max profit in dollars
  breakeven?: number      // Single breakeven (vertical spread)
  breakevenUpper?: number // IC/straddle/strangle upper breakeven
  breakevenLower?: number // IC/straddle/strangle lower breakeven
  probabilityOtm?: number // Approximate probability of profit
  creditWidthPct?: number // net credit / width in dollars (for credit spreads)
  widthDollars?: number   // Width in dollar terms
  quantity: number
  multiplier: number
}

// ═══════════════════════════════════════════════════════════════════════════════
// API PAYLOADS & RESPONSES
// ═══════════════════════════════════════════════════════════════════════════════

export interface SpreadPreflightPayload {
  symbol: string
  strategy_type: SpreadStrategy
  direction: SpreadDirection
  delta_target?: number
  width?: number
  short_strike?: number
  long_strike?: number
  quantity: number
  limit_price?: number
  price_mode?: PriceMode
}

export interface SpreadPreflightResult {
  can_submit: boolean
  preflight_token: string | null
  blocking_reasons: string[]
  warnings: string[]
  checks: Array<{ category: string; status: string; message: string }>
  spread_details: any | null
}

export interface SpreadQuickOrderPayload {
  symbol: string
  strategy_type: SpreadStrategy
  direction: SpreadDirection
  short_strike?: number | null
  long_strike?: number | null
  call_short_strike?: number | null
  call_long_strike?: number | null
  straddle_strike?: number | null
  strangle_call_strike?: number | null
  strangle_put_strike?: number | null
  delta_target?: number | null
  width?: number | null
  quantity: number
  limit_price?: number | null
  order_type?: string
  price_mode?: PriceMode
  take_profit_pct?: number
  stop_loss_pct?: number
  broker?: string
  template_id?: string | null
}

export interface SpreadOrderResult {
  trade_id: string
  order_id: string | null
  status: string
  message: string
  latency_ms: number | null
  strategy_type?: string
  legs_count?: number
  simulated?: boolean
}

export interface SpreadClosePayload {
  trade_id: string
  price?: number | null
  confirm: boolean
}

export interface SpreadModifyPayload {
  trade_id: string
  new_price: number
  confirm: boolean
}

// ═══════════════════════════════════════════════════════════════════════════════
// POSITION DATA (from WebSocket / API)
// ═══════════════════════════════════════════════════════════════════════════════

export interface SpreadPosition {
  trade_id: string
  strategy_type: SpreadStrategy
  symbol: string
  direction: string
  status: SpreadStatus
  execution_broker: string
  legs_json: string
  quantity: number
  multiplier: number

  net_price: number
  max_loss: number
  max_profit: number
  width_strikes?: number | null

  // Origin / management policy (new — from management_policy column)
  management_policy?: string | null   // USER_MANAGED | SYSTEM_MANAGED
  execution_type?: string | null      // manual | multi
  strategy_name?: string | null

  // Live P&L (calculated by monitor or frontend)
  current_value?: number | null
  pnl_dollars?: number | null
  pnl_percent?: number | null

  // Exit rules
  take_profit_pct: number
  stop_loss_pct: number

  // Close order state
  close_order_id?: string | null
  close_order_price?: number | null

  // Timestamps
  created_at: string
  open_fill_time?: string | null
  open_fill_price?: number | null

  // Shield warnings
  shield_warnings?: string[]
}

// ═══════════════════════════════════════════════════════════════════════════════
// SHIELD CONFIG
// ═══════════════════════════════════════════════════════════════════════════════

export interface SpreadShieldConfig {
  take_profit_pct: number
  stop_loss_pct: number
  time_gate_enabled: boolean
  time_gate_start: string
  time_gate_end: string
  gamma_shield_enabled: boolean
  gamma_shield_minutes: number
  breach_shield_enabled: boolean
  breach_auto_close: boolean
  breach_warning_strikes: number
  eod_close_time: string
  daily_loss_limit: number
  max_concurrent_spreads: number
  poll_interval_seconds: number
  default_delta: number
  default_width: number
  price_mode: string
}

export interface VolatilityShieldConfig {
  take_profit_pct: number
  stop_loss_pct: number
  time_stop: string
  time_stop_enabled: boolean
  max_hold_minutes: number
  leg_exit_enabled: boolean
  time_gate_enabled: boolean
  time_gate_start: string
  time_gate_end: string
  daily_loss_limit: number
  max_concurrent: number
  poll_interval_seconds: number
  default_delta: number
  price_mode: string
}
