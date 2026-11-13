export interface DeltaLadderRow {
  delta_target: number
  strike: number
  contract_symbol: string
  delta: number
  bid: number | null
  ask: number | null
  mid: number | null
  spread: number | null
  iv: number | null
  gamma?: number | null               // rate of delta change per 1pt underlying move
  theta?: number | null               // daily time-decay in premium dollars
  vega?: number | null                // premium change per 1% IV move
  greeks_age_ms: number | null
  stale: boolean
  is_atm: boolean
}

export type DataHealth = 'live' | 'delayed' | 'stale' | 'frozen'
export type UnderlyingSource = 'price_feed' | 'parity_implied' | 'chain_atm'

export interface DeltaLadderSnapshot {
  symbol: string
  underlying_price: number | null
  calls: DeltaLadderRow[]
  puts: DeltaLadderRow[]
  data_version: number
  timestamp: string
  all_stale: boolean
  // ── Elite-grade chain health (optional for backwards compat) ──
  effective_underlying?: number | null
  underlying_source?: UnderlyingSource
  parity_implied_underlying?: number | null
  parity_drift_points?: number | null
  max_greeks_age_ms?: number | null
  data_health?: DataHealth
  // How ATM was selected. "delta" — strike with |Δ| closest to 0.50
  // (preferred). "distance" — strike with min |strike - effective_underlying|;
  // a fallback used when greeks haven't loaded yet.
  atm_source?: 'delta' | 'distance'
  // Chain expiry (YYYYMMDD) — which expiry is currently displayed
  chain_expiry?: string
}

export interface ContractQuote {
  contract_key: string
  symbol: string
  strike: number
  right: string
  bid: number | null
  ask: number | null
  mid: number | null
  spread: number | null
  last: number | null
  iv: number | null
  delta: number | null
  greeks_age_ms: number | null
  stale: boolean
  data_version: number
}

export interface ManualPreflightPayload {
  symbol: string
  right: string
  strike: number
  action: string
  quantity: number
  order_type: string
  limit_price: number | null
  broker?: string
}

export interface ManualPreflightResult {
  can_submit: boolean
  preflight_token: string | null
  blocking_reasons: string[]
  warnings: string[]
  checks: Array<{ category: string; status: string; message: string }>
}

export interface ManualOrderPayload {
  preflight_token: string
  confirm: boolean
  symbol: string
  right: string
  strike: number
  action: string
  quantity: number
  order_type: string
  limit_price: number | null
  sell_percentage: number
  trg_mode: boolean
}

export interface ManualOrderResult {
  trade_id: string
  order_id: number | null
  status: string
  message: string
  latency_ms: number | null
}

export interface ManualOrderState {
  symbol: 'ES' | 'SPX' | 'SPY' | 'QQQ' | 'NQ' | 'IWM' | 'TQQQ' | 'GLD'
  selectedStrike: number | null
  selectedRight: 'C' | 'P' | null
  quantity: number
  orderType: 'limit' | 'market'
  limitPrice: number | null
  sellPercentage: number
  trgMode: boolean
  confirmDialogOpen: boolean
  preflightResult: ManualPreflightResult | null
}

export interface SafetyStatus {
  killSwitch: boolean
  brokerConnected: boolean
  dryRun: boolean
  ready: boolean
  /** Active environment ("paper" / "live") sourced from RuntimeStore.system_summary
   *  via /ws/positions safety_status payload.  Default: 'paper'. */
  environment: string
}
