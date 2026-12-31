// What became of the order the owner just placed (REQ-UI-020, REQ-UI-048). It reads only what the engine
// reports: accepted by Intellect, sent, working at the broker, partly filled and filled are different things.
import type { Order, Position } from '@/contract/types'
import { orderStatus } from '@/shared/orderStatus'
import { price, protectionBadge } from '@/shared/positions/words'

export interface Placed { readonly orderId: string; readonly tradeId: string; readonly ackMs: number; readonly summary: string }
export interface Followed { readonly label: string; readonly tone: 'info' | 'good' | 'warn' | 'bad' | 'muted'; readonly detail: string }

const ACCEPTED: Followed = { label: 'ACCEPTED', tone: 'info', detail: 'Intellect took the order. It has not said more yet.' }

function ofOrder(order: Order): Followed {
  if (order.state === 'CREATED') return ACCEPTED
  if (order.state === 'NOT_SENT') return { label: 'NOT SENT', tone: 'bad', detail: order.not_sent?.message ?? 'The order was not sent.' }
  if (order.state === 'REJECTED') return { label: 'REFUSED', tone: 'bad', detail: order.reject?.message ?? 'The broker refused the order.' }
  return orderStatus(order.state, Number(order.filled_qty), Number(order.qty))
}

/** `old`: what is held or working may not be current. */
export function followOrder(placed: Placed, orders: readonly Order[], positions: readonly Position[], old: boolean): Followed {
  const order = orders.find((o) => o.order_id === placed.orderId)
  const position = positions.find((p) => p.trade_id === placed.tradeId)
  const shield = position === undefined ? '' : ` Protection: ${protectionBadge(position, old).text}.`
  const last = old ? ' This is the last word received; it may have changed.' : ''
  if (order !== undefined) {
    const found = ofOrder(order)
    return { ...found, detail: `${found.detail}${shield}${last}` }
  }
  if (position !== undefined) return { label: 'FILLED', tone: 'good', detail: `${position.qty} held, cost ${price(position.avg_cost)} each.${shield}${last}` }
  return { ...ACCEPTED, detail: `${ACCEPTED.detail}${last}` }
}
