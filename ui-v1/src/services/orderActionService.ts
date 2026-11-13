/**
 * Order Action Service — Broker-agnostic action routing.
 *
 * This is the SINGLE point where broker routing decisions are made.
 * UI components call these functions without knowing which broker
 * handles the action. Routing is determined by the `broker` field
 * on the position or order object.
 *
 * Architecture:
 *   ActiveOrdersPanel → orderActionService.cancel(order) → routes internally
 *   ActiveOrdersPanel → orderActionService.sell(pos)     → routes internally
 *
 * Broker routing:
 *   broker undefined / "ibkr" → existing IBKR endpoints (ZERO change)
 *   broker "tradier" / "tastytrade" → multi-order / cancel endpoints
 *
 * IBKR paths are the EXACT same function calls that existed before this
 * service was created. They are not modified, wrapped, or intercepted.
 */

import {
  cancelOrder as ibkrCancelOrder,
  emergencySell as ibkrEmergencySell,
  limitSell as ibkrLimitSell,
  modifyOrder as ibkrModifyOrder,
  cancelBrokerOrder,
  submitMultiBrokerOrder,
} from './manualOrdersApi'

// ══════════════════════════════════════════════════════════════════════════════
// Types
// ══════════════════════════════════════════════════════════════════════════════

interface BrokerPosition {
  broker?: string
  con_id: number
  symbol?: string
  underlying?: string
  strike?: number
  right?: string
  option_right?: string
  quantity: number
  expiry?: string
}

interface BrokerOrder {
  broker?: string
  order_id: number | string
  con_id?: number
  symbol?: string
  underlying?: string
  strike?: number
  right?: string
  action?: string
  quantity?: number
  limit_price?: number
  lmt_price?: number
  expiry?: string
}

// ══════════════════════════════════════════════════════════════════════════════
// Cancel Order
// ══════════════════════════════════════════════════════════════════════════════

/**
 * Cancel a working order. Routes to correct broker automatically.
 *
 * IBKR: uses existing /api/trade/cancel-order endpoint
 * Others: uses /api/v2/manual/cancel endpoint
 */
export async function cancelOrderAction(order: BrokerOrder): Promise<any> {
  const broker = order.broker || 'ibkr'

  if (broker === 'ibkr') {
    // EXACT same call as before — zero change
    return ibkrCancelOrder(order.order_id, true)
  }

  // Non-IBKR: use the multi-broker cancel endpoint
  return cancelBrokerOrder(broker, String(order.order_id))
}

// ══════════════════════════════════════════════════════════════════════════════
// Emergency Sell (Market)
// ══════════════════════════════════════════════════════════════════════════════

/**
 * Emergency sell a position at market. Routes to correct broker.
 *
 * IBKR: uses existing /api/trade/emergency-sell endpoint
 * Others: places SELL MARKET via multi-order endpoint
 */
export async function emergencySellAction(pos: BrokerPosition): Promise<any> {
  const broker = pos.broker || 'ibkr'

  if (broker === 'ibkr') {
    // EXACT same call as before — zero change
    return ibkrEmergencySell(String(pos.con_id), true)
  }

  // Non-IBKR: place a SELL MARKET order via multi-order
  const symbol = pos.underlying || pos.symbol || ''
  const right = pos.right || pos.option_right || 'C'
  const expiry = pos.expiry || ''

  return submitMultiBrokerOrder({
    broker,
    symbol,
    expiry,
    strike: pos.strike || 0,
    right,
    side: 'sell',
    quantity: Math.abs(pos.quantity),
    price: null,  // MARKET
    order_type: 'market',
    duration: 'DAY',
    target_pct: 0,
    confirm: true,
  })
}

// ══════════════════════════════════════════════════════════════════════════════
// Limit Sell
// ══════════════════════════════════════════════════════════════════════════════

/**
 * Place a limit sell on a position. Routes to correct broker.
 *
 * IBKR: uses existing /api/trade/limit-sell endpoint
 * Others: places SELL LIMIT via multi-order endpoint
 */
export async function limitSellAction(
  pos: BrokerPosition,
  price: number,
): Promise<any> {
  const broker = pos.broker || 'ibkr'

  if (broker === 'ibkr') {
    // EXACT same call as before — zero change
    return ibkrLimitSell(pos.con_id, price, true)
  }

  // Non-IBKR: place a SELL LIMIT order via multi-order
  const symbol = pos.underlying || pos.symbol || ''
  const right = pos.right || pos.option_right || 'C'
  const expiry = pos.expiry || ''

  return submitMultiBrokerOrder({
    broker,
    symbol,
    expiry,
    strike: pos.strike || 0,
    right,
    side: 'sell',
    quantity: Math.abs(pos.quantity),
    price,
    order_type: 'limit',
    duration: 'GTC',
    target_pct: 0,
    confirm: true,
  })
}

// ══════════════════════════════════════════════════════════════════════════════
// Modify Order
// ══════════════════════════════════════════════════════════════════════════════

/**
 * Modify a working order's price (and optionally quantity/target).
 * Routes to correct broker.
 *
 * IBKR: uses existing /api/v2/manual/modify-order endpoint
 * Others: uses adapter.orders.modify_order via REST
 */
export async function modifyOrderAction(
  order: BrokerOrder,
  newPrice: number,
  newQuantity?: number,
  newTargetPct?: number,
): Promise<any> {
  const broker = order.broker || 'ibkr'

  if (broker === 'ibkr') {
    // EXACT same call as before — zero change
    return ibkrModifyOrder(order.order_id, newPrice, true, newQuantity, newTargetPct)
  }

  // Non-IBKR: call the broker-specific modify endpoint
  // newQuantity=undefined means "no change" → send null so backend uses simple PUT
  let res: Response
  try {
    res = await fetch('/api/v2/manual/modify-broker-order', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        broker,
        order_id: String(order.order_id),
        new_price: newPrice,
        new_quantity: newQuantity ?? null,
      }),
    })
  } catch (e: any) {
    throw new Error(`Network error: ${e?.message || 'Failed to reach backend'}`)
  }
  if (!res.ok) {
    const detail = await res.json().catch(() => ({ detail: `HTTP ${res.status}` }))
    throw new Error(typeof detail?.detail === 'string' ? detail.detail : `HTTP ${res.status}`)
  }
  return res.json()
}
