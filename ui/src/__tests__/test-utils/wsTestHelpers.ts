/**
 * WebSocket test helpers — simulate common backend message patterns.
 *
 * Each helper mirrors the actual message format sent by the FastAPI
 * WebSocket endpoints. Use these to drive component tests without
 * needing to know the raw wire format.
 */

import { MockWebSocket, getInstanceByPath } from './mockWsServer'

// ── Position updates (/ws/positions) ─────────────────────────────────────────

export interface MockPosition {
  symbol: string
  strike: number
  right: 'C' | 'P'
  quantity: number
  avgCost: number
  marketPrice?: number
  unrealizedPnl: number
  conId?: number
}

export function sendPositionUpdate(ws: MockWebSocket, positions: MockPosition[]): void {
  ws.simulateMessage({
    type: 'positions',
    data: positions,
    timestamp: new Date().toISOString(),
  })
}

// ── Order / Fill events (/ws/orders) ─────────────────────────────────────────

export interface MockOrderFill {
  orderId: string
  symbol: string
  strike: number
  right: 'C' | 'P'
  action: 'BUY' | 'SELL'
  quantity: number
  fillPrice: number
  timestamp: string
  orderRef?: string
}

export function sendOrderFill(ws: MockWebSocket, fill: MockOrderFill): void {
  ws.simulateMessage({
    type: 'fill',
    data: fill,
  })
}

export interface MockOrderStatus {
  orderId: string
  status: 'submitted' | 'filled' | 'cancelled' | 'partial'
  filledQty: number
  remaining: number
  avgPrice: number
}

export function sendOrderStatus(ws: MockWebSocket, status: MockOrderStatus): void {
  ws.simulateMessage({
    type: 'order_status',
    data: status,
  })
}

// ── Live price feed (/ws/flow/{symbol}) ──────────────────────────────────────

export interface MockPriceTick {
  symbol: string
  bid: number
  ask: number
  last: number
  volume?: number
}

export function sendPriceTick(ws: MockWebSocket, tick: MockPriceTick): void {
  ws.simulateMessage({
    type: 'price',
    data: tick,
    timestamp: new Date().toISOString(),
  })
}

// ── Trade lifecycle events (/ws/trade-center) ────────────────────────────────

export interface MockLifecycleEvent {
  tradeId: string
  stage: string
  symbol: string
  direction: 'CALL' | 'PUT'
  strike?: number
  entryPrice?: number
  exitPrice?: number
  pnl?: number
  timestamp: string
}

export function sendLifecycleEvent(ws: MockWebSocket, event: MockLifecycleEvent): void {
  ws.simulateMessage({
    type: 'lifecycle',
    data: event,
  })
}

// ── Wealth updates (/ws/wealth) ──────────────────────────────────────────────

export interface MockWealthState {
  modelName: string
  currentCapital: number
  currentWeek: number
  weekTarget: number
  todayPnl: number
  weekPnl: number
}

export function sendWealthUpdate(ws: MockWebSocket, state: MockWealthState): void {
  ws.simulateMessage({
    type: 'wealth_state',
    data: state,
    timestamp: new Date().toISOString(),
  })
}

// ── System / Health (/ws/system) ─────────────────────────────────────────────

export interface MockSystemStatus {
  brokerConnected: boolean
  environment: 'paper' | 'live'
  marketDataFresh: boolean
  greekCacheReady: boolean
  scannerRunning: boolean
}

export function sendSystemStatus(ws: MockWebSocket, status: MockSystemStatus): void {
  ws.simulateMessage({
    type: 'system_status',
    data: status,
  })
}

// ── Helper to get channel instance by path ──────────────────────────────────

/**
 * Convenience: get the mock WS instance for a specific channel path.
 * Returns undefined if the channel hasn't been opened yet.
 */
export function getChannelWs(path: string): MockWebSocket | undefined {
  return getInstanceByPath(path)
}
