/** WebSocket message types matching verified backend contracts */

export type ConnectionState = 'connecting' | 'connected' | 'disconnected' | 'error'
export type Freshness = 'live' | 'warming' | 'stale' | 'disconnected' | 'error'

/** /ws/flow/{symbol} */
export interface FlowMessage {
  status: string
  reason?: string | null
  timestamp?: string
  data: {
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
}

/** /ws/orders */
export interface OrdersMessage {
  status: string
  reason?: string | null
  timestamp?: string
  data: {
    open_orders: any[]
    positions: any[]
    recent_fills: any[]
    open_order_count: number
    position_count: number
    recent_events: any[]
    event_sequence: number
  }
}

/** /ws/system/events */
export interface SystemEventMessage {
  type: string
  message: string
  timestamp: string
  severity?: 'info' | 'warning' | 'error'
}


/** /ws/trade-center event types */
export interface TradeCenterCandidateData {
  candidate_ref: string | null
  trade_id: string
  underlying_symbol: string | null
  direction: string | null
  strategy_name: string | null
  signal_timestamp: string | null
  current_stage: string | null
  environment: string | null
}

export interface TradeCenterActiveData {
  trade_id: string
  session_trade_num: number | null
  underlying_symbol: string | null
  direction: string | null
  entry_price: number | null
  stop_price: number | null
  target_price: number | null
  current_stage: string | null
  environment: string | null
  strategy_name: string | null
}

export interface TradeCenterPriceTickData {
  current_price: number | null
  unrealized_pnl: number | null
}

export type TradeCenterEvent =
  | { type: 'candidate_update'; action: 'upsert'; key: string; data: TradeCenterCandidateData }
  | { type: 'candidate_update'; action: 'remove'; key: string }
  | { type: 'active_update'; action: 'upsert'; trade_id: string; data: TradeCenterActiveData }
  | { type: 'lifecycle_transition'; action: 'entered_active'; trade_id: string; data: TradeCenterActiveData }
  | { type: 'lifecycle_transition'; action: 'exited_active'; trade_id: string }
  | { type: 'price_tick'; trade_id: string; data: TradeCenterPriceTickData }

export interface TradeCenterBatchMessage {
  type: 'trade_center_batch'
  events: TradeCenterEvent[]
  timestamp: string
  seq: number
}
