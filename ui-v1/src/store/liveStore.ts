/**
 * Global live store using Zustand.
 * Holds all real-time data from WebSocket streams.
 * Pages subscribe via selectors, never own sockets directly.
 */

import { create } from 'zustand'
import type { ConnectionState, Freshness, FlowMessage, OrdersMessage, SystemEventMessage, TradeCenterCandidateData, TradeCenterActiveData } from '../types/ws'

// === Slice Types ===

interface FlowData {
  symbol: string
  call_premium: number
  put_premium: number
  net_premium: number
  cp_ratio: number | null
  delta_1m: number
  delta_5m: number
  trend: string
  contracts_expected: number
  contracts_live: number
  basis: string
  expiry: string | null
}

interface OrdersData {
  open_orders: any[]
  positions: any[]
  recent_fills: any[]
  open_order_count: number
  position_count: number
  event_sequence: number
}

interface PriceRow {
  symbol: string
  last: number | null
  bid: number | null
  ask: number | null
  status: string
}

// === Store Shape ===

interface LiveStore {
  // Connection states
  connections: Record<string, ConnectionState>
  setConnection: (channel: string, state: ConnectionState) => void

  // Flow data (keyed by symbol)
  flow: Record<string, FlowData>
  flowFreshness: Record<string, Freshness>
  flowLastUpdate: Record<string, number>
  setFlow: (symbol: string, data: FlowMessage) => void

  // Orders data
  orders: OrdersData | null
  ordersFreshness: Freshness
  ordersLastUpdate: number
  setOrders: (data: OrdersMessage) => void

  // System events (ring buffer, last 50)
  systemEvents: SystemEventMessage[]
  addSystemEvent: (event: SystemEventMessage) => void

  // Prices (from polling until /ws/prices exists)
  prices: PriceRow[]
  pricesFreshness: Freshness
  pricesLastUpdate: number
  setPrices: (rows: PriceRow[], status: string) => void

  // Trade Center live data
  tradeCenterCandidates: Map<string, TradeCenterCandidateData>
  tradeCenterActive: Map<string, TradeCenterActiveData & { current_price?: number | null; unrealized_pnl?: number | null }>
  tradeCenterLastUpdate: number
  setTradeCenterData: (candidates: Map<string, TradeCenterCandidateData>, active: Map<string, TradeCenterActiveData & { current_price?: number | null; unrealized_pnl?: number | null }>) => void

  // Freshness helper
  computeFreshness: (lastUpdate: number, status: string) => Freshness
}

const STALE_THRESHOLD_MS = 3000 // 3 seconds (REQ-L7)

function computeFreshness(lastUpdate: number, status: string): Freshness {
  if (status === 'error') return 'error'
  if (status === 'warming') return 'warming'
  if (lastUpdate === 0) return 'disconnected'
  const age = Date.now() - lastUpdate
  if (age > STALE_THRESHOLD_MS) return 'stale'
  return 'live'
}

export const useLiveStore = create<LiveStore>((set, get) => ({
  // Connections
  connections: {},
  setConnection: (channel, state) =>
    set((s) => ({ connections: { ...s.connections, [channel]: state } })),

  // Flow
  flow: {},
  flowFreshness: {},
  flowLastUpdate: {},
  setFlow: (symbol, msg) => {
    const now = Date.now()
    const data: FlowData = {
      symbol: msg.data.symbol,
      call_premium: msg.data.call_premium,
      put_premium: msg.data.put_premium,
      net_premium: msg.data.net_premium,
      cp_ratio: msg.data.cp_ratio ?? null,
      delta_1m: msg.data.delta_1m,
      delta_5m: msg.data.delta_5m,
      trend: msg.data.trend,
      contracts_expected: msg.data.contracts_expected,
      contracts_live: msg.data.contracts_live,
      basis: msg.data.basis,
      expiry: msg.data.expiry ?? null,
    }
    set((s) => ({
      flow: { ...s.flow, [symbol]: data },
      flowFreshness: { ...s.flowFreshness, [symbol]: computeFreshness(now, msg.status) },
      flowLastUpdate: { ...s.flowLastUpdate, [symbol]: now },
    }))
  },

  // Orders
  orders: null,
  ordersFreshness: 'disconnected',
  ordersLastUpdate: 0,
  setOrders: (msg) => {
    const now = Date.now()
    set({
      orders: {
        open_orders: msg.data.open_orders,
        positions: msg.data.positions,
        recent_fills: msg.data.recent_fills,
        open_order_count: msg.data.open_order_count,
        position_count: msg.data.position_count,
        event_sequence: msg.data.event_sequence,
      },
      ordersFreshness: computeFreshness(now, msg.status),
      ordersLastUpdate: now,
    })
  },

  // System events
  systemEvents: [],
  addSystemEvent: (event) =>
    set((s) => ({
      systemEvents: [...s.systemEvents.slice(-49), event],
    })),

  // Prices
  prices: [],
  pricesFreshness: 'disconnected',
  pricesLastUpdate: 0,
  setPrices: (rows, status) => {
    const now = Date.now()
    set({
      prices: rows,
      pricesFreshness: computeFreshness(now, status),
      pricesLastUpdate: now,
    })
  },

  // Trade Center
  tradeCenterCandidates: new Map(),
  tradeCenterActive: new Map(),
  tradeCenterLastUpdate: 0,
  setTradeCenterData: (candidates, active) => {
    set({
      tradeCenterCandidates: candidates,
      tradeCenterActive: active,
      tradeCenterLastUpdate: Date.now(),
    })
  },

  computeFreshness,
}))

// === Selectors ===

export const selectFlowBySymbol = (symbol: string) => (s: LiveStore) => s.flow[symbol]
export const selectFlowFreshness = (symbol: string) => (s: LiveStore) => s.flowFreshness[symbol] ?? 'disconnected'
export const selectOrders = (s: LiveStore) => s.orders
export const selectOrdersFreshness = (s: LiveStore) => s.ordersFreshness
export const selectPrices = (s: LiveStore) => s.prices
export const selectPricesFreshness = (s: LiveStore) => s.pricesFreshness
export const selectSystemEvents = (s: LiveStore) => s.systemEvents
export const selectConnection = (channel: string) => (s: LiveStore) => s.connections[channel] ?? 'disconnected'
