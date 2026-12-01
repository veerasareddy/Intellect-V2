// What became of an order the owner just placed (REQ-UI-020): sent, working, partly or fully filled, and what protects it.
// It reads only what the engine reports. An order is FILLED when a position exists for the trade, never on the ack alone.
import type { PositionRow, WorkingOrder } from '@/data/positions'
import { orderStatus } from '@/shared/orderStatus'
import { protectionBadge } from '@/shared/protection'
export interface Placed { readonly orderId: string; readonly tradeId: string | null; readonly ackMs: number; readonly summary: string }
export interface Followed { readonly label: string; readonly tone: 'info' | 'good' | 'warn' | 'bad' | 'muted'; readonly detail: string }
export function followOrder(placed: Placed, orders: readonly WorkingOrder[], positions: readonly PositionRow[]): Followed {
  const order = orders.find((o) => o.order_id === placed.orderId)
  if (order) {
    const s = orderStatus(order.state, order.filled_qty, order.qty)
    return { label: s.label, tone: s.tone, detail: s.detail }
  }
  const position = placed.tradeId === null ? undefined : positions.find((p) => p.trade_id === placed.tradeId)
  if (position) {
    const badge = protectionBadge(position)
    return { label: 'FILLED', tone: 'good', detail: `${String(position.qty)} filled at ${position.avg_cost.toFixed(2)}. Protection: ${badge.text}. ${badge.detail}` }
  }
  return { label: 'NOT WORKING', tone: 'warn', detail: 'The order is no longer working and no position exists for it: it was cancelled, rejected or expired. Check Positions.' }
}
