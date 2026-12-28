// Which orders the panel lists and what may be done with each.
import type { Order } from '@/contract/types'
import { isOwnersLimit, money } from './words'

type State = Order['state']
const OPEN: readonly State[] = ['CREATED', 'SUBMITTING', 'ACKED', 'PARTIAL', 'CANCEL_PENDING', 'REPLACE_PENDING', 'UNKNOWN', 'UNKNOWN_OWNER_ACKNOWLEDGED']
/** Refused orders stay in view with their reason (REQ-UI-048). */
const REFUSED: readonly State[] = ['REJECTED', 'NOT_SENT']

export const listed = (orders: readonly Order[]): readonly Order[] => orders.filter((o) => OPEN.includes(o.state) || REFUSED.includes(o.state))
export const isWorking = (o: Order): boolean => OPEN.includes(o.state)
export const isRefused = (o: Order): boolean => REFUSED.includes(o.state)
export const canCancel = (o: Order): boolean => ['CREATED', 'SUBMITTING', 'ACKED', 'PARTIAL', 'REPLACE_PENDING', 'UNKNOWN'].includes(o.state)

/** Why the price cannot be changed; null where it can. */
export function noModify(o: Order): string | null {
  if (o.limit_px === null) return 'A market order has no price to change.'
  if (o.state !== 'ACKED' && o.state !== 'PARTIAL') return 'Only an order that the broker has acknowledged can be changed.'
  // A step of the ladder has its own exits: flatten, limit exit and cancel (13 §5c).
  if (o.role === 'EXIT' && !isOwnersLimit(o)) return 'An order of a running exit cannot be changed: use Sell or Limit on the position.'
  return null
}

/** What the engine says of an order beyond its state: the reason of a refusal, the broker's words, what it can cost. */
export function orderNotes(o: Order): readonly string[] {
  const lines: string[] = []
  if (o.reject !== null) {
    lines.push(`Refused by the broker: ${o.reject.message}.`)
    if (o.reject.venue_text !== null) lines.push(`The broker said: “${o.reject.venue_text}”.`)
  }
  if (o.not_sent !== null) lines.push(`Not sent: ${o.not_sent.message}.`)
  if (o.venue_status !== null && o.reject === null) lines.push(`Broker status: ${o.venue_status}`)
  if (o.state === 'UNKNOWN' || o.state === 'UNKNOWN_OWNER_ACKNOWLEDGED') lines.push('Nobody knows yet what happened to this order. It may still fill.')
  if (o.worst_case !== null) lines.push(`It can still cost up to ${money(o.worst_case)}.`)
  return lines
}
