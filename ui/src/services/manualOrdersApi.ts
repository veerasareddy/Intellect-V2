import type {
  DeltaLadderSnapshot,
  ContractQuote,
  ManualPreflightPayload,
  ManualPreflightResult,
  ManualOrderPayload,
  ManualOrderResult,
} from '../types/manual-orders'

const BASE = '' // same origin

/**
 * Returns null when the backend could not answer. Callers keep the instrument
 * they already show: a hard-coded 'ES' here used to be cached by pages as the
 * user's choice whenever the backend was briefly unreachable (e.g. a restart).
 */
export async function fetchPreferredInstrument(): Promise<{ instrument: string; active_instrument: string } | null> {
  try {
    const res = await fetch(`${BASE}/api/v2/manual/preferred-instrument`)
    if (res.ok) {
      const data = await res.json()
      const instrument = typeof data?.instrument === 'string' ? data.instrument : ''
      if (!instrument) return null
      // active_instrument may differ from instrument when after_hours_es_only
      // redirects the engine to ES outside RTH.  Falls back to instrument when
      // the server is an older build that doesn't send this field.
      const active_instrument = (data.active_instrument || instrument) as string
      return { instrument, active_instrument }
    }
  } catch { /* backend unreachable */ }
  return null
}

/**
 * Set the system's preferred trading instrument.  This is THE switch — it
 * persists to the config DB and fires the engine hot-reload, exactly like
 * Config → Options does.  Greeks for the old instrument are cancelled and
 * the new instrument is subscribed (~20-30s warmup).
 *
 * Returns:
 *   - { status: 'switched', instrument, previous, warmup_seconds_estimate }
 *   - { status: 'noop', ... }                  when already on that instrument
 *   - { status: 'confirm_required', conflicts, message }  when there are open
 *     positions / working orders.  Re-submit with confirm=true to proceed.
 *   - { status: 'error', message }             for backend errors
 */
export interface SwitchPreferredResult {
  status: 'switched' | 'noop' | 'confirm_required' | 'error'
  instrument: string
  previous?: string
  warmup_seconds_estimate?: number
  conflicts?: {
    positions: Array<{ con_id?: number; symbol?: string; strike?: number; right?: string; quantity?: number }>
    working_orders: Array<{ order_id?: number | string; symbol?: string; action?: string; qty?: number; limit_price?: number }>
  }
  message?: string
}

export async function setPreferredInstrument(
  instrument: string,
  confirm: boolean = false,
): Promise<SwitchPreferredResult> {
  try {
    const res = await fetch(`${BASE}/api/v2/manual/preferred-instrument`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ instrument, confirm }),
    })
    const body = await res.json().catch(() => null)

    // 409 → confirm dialog.  FastAPI wraps in {detail: {...}}
    if (res.status === 409 && body?.detail) {
      const d = typeof body.detail === 'object' ? body.detail : { message: String(body.detail) }
      return {
        status: 'confirm_required',
        instrument,
        previous: d.previous,
        conflicts: d.conflicts,
        message: d.message,
      }
    }

    if (!res.ok) {
      const msg = body?.detail
        ? (typeof body.detail === 'string' ? body.detail : body.detail?.message || 'Switch failed')
        : `HTTP ${res.status}`
      return { status: 'error', instrument, message: msg }
    }

    return body as SwitchPreferredResult
  } catch (err: any) {
    return { status: 'error', instrument, message: err?.message || 'Network error' }
  }
}

export async function fetchDeltaLadder(symbol: string): Promise<DeltaLadderSnapshot> {
  const res = await fetch(`${BASE}/api/v2/options/delta-ladder/${symbol}`)
  if (!res.ok) throw new Error(`HTTP ${res.status}`)
  return res.json()
}

export async function fetchContractQuote(
  symbol: string,
  strike: number,
  right: string,
): Promise<ContractQuote> {
  const res = await fetch(
    `${BASE}/api/v2/options/contract-quote?symbol=${symbol}&strike=${strike}&right=${right}`,
  )
  if (!res.ok) throw new Error(`HTTP ${res.status}`)
  return res.json()
}

export async function submitPreflight(
  payload: ManualPreflightPayload,
): Promise<ManualPreflightResult> {
  const res = await fetch(`${BASE}/api/v2/manual/preflight`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(payload),
  })
  if (!res.ok) throw new Error(`HTTP ${res.status}`)
  return res.json()
}

export async function submitOrder(
  payload: ManualOrderPayload,
): Promise<ManualOrderResult> {
  const res = await fetch(`${BASE}/api/v2/manual/order`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(payload),
  })
  const body = await res.json()
  // On 400/503, FastAPI wraps in {detail: {...}} — unwrap for caller
  if (!res.ok && body?.detail) {
    const detail = typeof body.detail === 'object' ? body.detail : { message: body.detail }
    return { ...detail, _httpError: true } as any
  }
  return body
}

/**
 * Quick Buy — single-POST atomic order (REQ-1 Scalper UX Spec).
 *
 * Preflight checks run inline on the backend and order submits immediately
 * if all pass. One network round trip, no token, no confirm dialog.
 * Same safety as the 2-step flow, just faster.
 */
export interface QuickOrderPayload {
  symbol: string
  right: string
  strike: number
  action: string
  quantity: number
  order_type: string
  limit_price: number | null
  sell_percentage: number
  trg_mode: boolean
  broker?: string
}

export async function submitQuickOrder(
  payload: QuickOrderPayload,
): Promise<ManualOrderResult> {
  const res = await fetch(`${BASE}/api/v2/manual/quick-order`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(payload),
  })
  const body = await res.json()
  if (!res.ok) {
    // Extract the most useful human-readable message from any error shape:
    //   400 rejection:  body.detail.message  (ManualOrderResult wrapped in detail)
    //   422 validation: body.detail is an array of Pydantic errors
    //   503 error:      body.detail.message
    let message = 'Order rejected'
    if (body?.detail) {
      if (typeof body.detail === 'string') {
        message = body.detail
      } else if (Array.isArray(body.detail)) {
        // Pydantic validation errors — extract field + msg from each
        message = body.detail
          .map((e: any) => {
            const field = Array.isArray(e.loc) ? e.loc.slice(1).join('.') : String(e.loc ?? '')
            const msg = e.msg || String(e)
            return field ? `${field}: ${msg}` : msg
          })
          .join('; ')
      } else if (typeof body.detail === 'object') {
        message = body.detail.message || body.detail.status || JSON.stringify(body.detail)
      }
    } else if (body?.message) {
      message = body.message
    }
    return { trade_id: '', order_id: null, status: 'rejected', message, latency_ms: null } as any
  }
  return body
}

export async function cancelOrder(
  orderId: number | string,
  confirm: boolean,
): Promise<any> {
  const res = await fetch(`${BASE}/api/trade/cancel-order`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ order_id: orderId, confirm }),
  })
  if (!res.ok) {
    const detail = await res.json().catch(() => ({ detail: `HTTP ${res.status}` }))
    throw new Error(typeof detail?.detail === 'string' ? detail.detail : detail?.message || `HTTP ${res.status}`)
  }
  return res.json()
}

export async function emergencySell(
  conIdOrTradeId: string,
  confirm: boolean,
): Promise<any> {
  // Send as con_id for reliable position matching
  const isNumeric = /^\d+$/.test(conIdOrTradeId)
  const body = isNumeric
    ? { con_id: Number(conIdOrTradeId), confirm }
    : { trade_id: conIdOrTradeId, confirm }
  const res = await fetch(`${BASE}/api/trade/emergency-sell`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
  })
  if (!res.ok) {
    const detail = await res.json().catch(() => ({ detail: `HTTP ${res.status}` }))
    throw new Error(typeof detail?.detail === 'string' ? detail.detail : JSON.stringify(detail?.detail) || `HTTP ${res.status}`)
  }
  return res.json()
}

export async function limitSell(
  conId: number | string,
  price: number,
  confirm: boolean,
): Promise<any> {
  const res = await fetch(`${BASE}/api/trade/limit-sell`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ con_id: conId, price, confirm }),
  })
  if (!res.ok) {
    const detail = await res.json().catch(() => ({ detail: `HTTP ${res.status}` }))
    throw new Error(typeof detail?.detail === 'string' ? detail.detail : detail?.message || `HTTP ${res.status}`)
  }
  return res.json()
}

export async function cancelAllOrders(confirm: boolean): Promise<any> {
  const res = await fetch(`${BASE}/api/trade/cancel-all-orders`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ confirm }),
  })
  if (!res.ok) {
    const detail = await res.json().catch(() => ({ detail: `HTTP ${res.status}` }))
    throw new Error(typeof detail?.detail === 'string' ? detail.detail : detail?.message || `HTTP ${res.status}`)
  }
  return res.json()
}

export async function modifyOrder(
  orderId: number | string,
  newPrice: number,
  confirm: boolean,
  newQuantity?: number,
  newTargetPct?: number,
): Promise<any> {
  // Send order_id as-is: backend now accepts int|str.
  // Never coerce to Number() — non-numeric string IDs (non-IBKR brokers)
  // would silently become NaN and trigger a Pydantic 422 validation error.
  const safeOrderId = typeof orderId === 'string' && /^\d+$/.test(orderId.trim())
    ? parseInt(orderId, 10)   // numeric string → int (IBKR IDs)
    : orderId                 // non-numeric string or already a number → send as-is
  const res = await fetch(`${BASE}/api/v2/manual/modify-order`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({
      order_id: safeOrderId,
      new_price: newPrice,
      new_quantity: newQuantity,
      new_target_pct: newTargetPct,
      confirm,
    }),
  })
  if (!res.ok) {
    const detail = await res.json().catch(() => ({ detail: `HTTP ${res.status}` }))
    throw new Error(typeof detail?.detail === 'string' ? detail.detail : `HTTP ${res.status}`)
  }
  return res.json()
}

export async function sendPreTradeAlert(payload: {
  symbol: string
  strike: number
  right: string
  quantity: number
  entry_price: number
  target_price: number
  profit_pct: number
  cost: number
  capital: number
}): Promise<any> {
  try {
    const res = await fetch(`${BASE}/api/v2/manual/pre-trade-alert`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(payload),
    })
    if (!res.ok) {
      console.warn(`Pre-trade alert HTTP ${res.status}`)
    }
    return res.json()
  } catch (err) {
    console.warn('Pre-trade alert failed:', err)
    return { status: 'ok' }
  }
}


// ════════════════════════════════════════════════════════════════════════════
// MULTI-BROKER MANUAL ORDERS API
// ════════════════════════════════════════════════════════════════════════════

export interface BrokerStatus {
  name: string
  connected: boolean
  /** True when the engine serves this broker from the paper simulator —
   *  balances are simulated, not the linked real account. */
  simulated: boolean
  /** BrokerConnectionService state, e.g. 'not_connected' | 'needs_signin' | 'error'. */
  state?: string
  detail?: string
  buying_power: number
  net_liquidation: number
  currency: string
  account_id: string
  environment: string
}

export interface MultiOrderPayload {
  broker: string
  symbol: string
  expiry: string
  strike: number
  right: string
  side: string
  quantity: number
  price: number | null
  order_type: string
  duration: string
  target_pct: number
  confirm: boolean
}

export interface MultiOrderResult {
  status: string
  order_id: string
  broker: string
  message: string
}

export interface BrokerPosition {
  broker: string
  symbol: string
  strike: number
  right: string
  quantity: number
  avg_cost: number
  market_price: number
  unrealized_pnl: number
  currency: string
  account_id: string
  con_id: string
}

export interface BrokerOrder {
  broker: string
  order_id: string
  symbol: string
  strike: number
  right: string
  side: string
  quantity: number
  price: number
  status: string
  filled_qty: number
}

export interface ChainItem {
  symbol: string
  strike: number
  right: string
  bid: number
  ask: number
  last: number
  volume: number
  open_interest: number
  delta: number | null
  gamma: number | null
  theta: number | null
  vega: number | null
  iv: number | null
  expiry: string
}

/**
 * Fetch connection status + buying power for all configured brokers.
 * Used by BrokerBar component.
 */
export async function fetchBrokerStatus(): Promise<{
  brokers: BrokerStatus[]
  config: { data_broker: string; execution_broker: string; same_broker: boolean; environment: string }
}> {
  try {
    const res = await fetch(`${BASE}/api/v2/manual/broker-status`)
    if (!res.ok) return { brokers: [], config: { data_broker: 'ibkr', execution_broker: 'ibkr', same_broker: true, environment: 'paper' } }
    const data = await res.json()
    return {
      brokers: data.brokers || [],
      config: data.config || { data_broker: 'ibkr', execution_broker: 'ibkr', same_broker: true, environment: 'paper' },
    }
  } catch {
    return { brokers: [], config: { data_broker: 'ibkr', execution_broker: 'ibkr', same_broker: true, environment: 'paper' } }
  }
}

/**
 * Place a manual order on ANY connected broker.
 * For IBKR: routes through existing proven order path.
 * For Tradier/Tastytrade: routes through their adapter directly.
 */
export async function submitMultiBrokerOrder(
  payload: MultiOrderPayload,
): Promise<MultiOrderResult> {
  const res = await fetch(`${BASE}/api/v2/manual/multi-order`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(payload),
  })
  const body = await res.json()
  if (!res.ok && body?.detail) {
    const detail = typeof body.detail === 'object' ? body.detail : { message: body.detail }
    return {
      status: detail.status || 'error',
      order_id: detail.order_id || '',
      broker: detail.broker || payload.broker,
      message: detail.message || `HTTP ${res.status}`,
    }
  }
  return body
}

/**
 * Fetch positions from ALL connected brokers.
 */
export async function fetchAllPositions(): Promise<{
  positions: BrokerPosition[]
  brokers: string[]
}> {
  try {
    const res = await fetch(`${BASE}/api/v2/manual/all-positions`)
    if (!res.ok) return { positions: [], brokers: [] }
    return res.json()
  } catch {
    return { positions: [], brokers: [] }
  }
}

/**
 * Fetch working orders from ALL connected brokers.
 */
export async function fetchAllOrders(): Promise<{
  orders: BrokerOrder[]
  brokers: string[]
}> {
  try {
    const res = await fetch(`${BASE}/api/v2/manual/all-orders`)
    if (!res.ok) return { orders: [], brokers: [] }
    return res.json()
  } catch {
    return { orders: [], brokers: [] }
  }
}

/**
 * Cancel an order on a specific broker.
 */
export async function cancelBrokerOrder(
  broker: string,
  orderId: string,
): Promise<{ status: string; broker: string; order_id: string }> {
  const res = await fetch(`${BASE}/api/v2/manual/cancel`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ broker, order_id: orderId }),
  })
  if (!res.ok) {
    const detail = await res.json().catch(() => ({ detail: `HTTP ${res.status}` }))
    throw new Error(typeof detail?.detail === 'string' ? detail.detail : `HTTP ${res.status}`)
  }
  return res.json()
}

/**
 * Fetch available expiration dates for a symbol from a broker.
 */
export async function fetchExpirations(
  broker: string,
  symbol: string,
): Promise<string[]> {
  try {
    const res = await fetch(`${BASE}/api/v2/manual/expirations/${broker}/${symbol}`)
    if (!res.ok) return []
    const data = await res.json()
    return data.expirations || []
  } catch {
    return []
  }
}

/**
 * Fetch option chain (strikes + bid/ask/greeks) from a broker.
 */
export async function fetchOptionChain(
  broker: string,
  symbol: string,
  expiry?: string,
): Promise<ChainItem[]> {
  try {
    const url = expiry
      ? `${BASE}/api/v2/manual/chains/${broker}/${symbol}?expiry=${expiry}`
      : `${BASE}/api/v2/manual/chains/${broker}/${symbol}`
    const res = await fetch(url)
    if (!res.ok) return []
    const data = await res.json()
    return data.chain || []
  } catch {
    return []
  }
}

/**
 * Fetch live quote for a single option contract.
 */
export async function fetchBrokerQuote(
  broker: string,
  occSymbol: string,
): Promise<{
  bid: number | null
  ask: number | null
  last: number | null
  delta?: number | null
  iv?: number | null
}> {
  try {
    const res = await fetch(`${BASE}/api/v2/manual/quote/${broker}/${occSymbol}`)
    if (!res.ok) return { bid: null, ask: null, last: null }
    return res.json()
  } catch {
    return { bid: null, ask: null, last: null }
  }
}
