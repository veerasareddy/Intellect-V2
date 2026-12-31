// What the Manual ticket asks of the Rust engine (19 §4), inside the app only: the check of an order
// and the order itself. What is held and working comes from the Positions page's own copies.
import { z } from 'zod'
import type { OrderPlaced, OrderTicket, PlaceOrder, Preflight } from '@/contract/types'
import { contractSchema, createBridge, insideApp, type Transport } from './bridge'
import { AMOUNT } from './statistics'

const text = z.string()
const word = text.nullable()
const why = { reason_code: text, message: text }
const values = z.exactOptional(z.record(text, text))
const name = z.enum([
  'venue_ready', 'kill_switch', 'safety_state', 'session_open', 'feed_fresh', 'tick_grid', 'fat_finger', 'max_qty', 'max_positions',
  'order_rate', 'position_cost', 'buying_power', 'committed_risk', 'daily_loss',
])
const check = z.discriminatedUnion('result', [
  z.strictObject({ name, values, result: z.literal('PASS') }),
  z.strictObject({ name, values, result: z.literal('FAIL'), ...why }),
])
const route = z.union([
  z.strictObject({ manual_route: z.literal('ACCOUNT'), destination: text, real_money: z.boolean() }),
  z.strictObject({ manual_route: z.literal('SIM') }),
])
const preflight = contractSchema<Preflight>()(z.strictObject({
  token: text, expires_ts_ns: z.number(), checks: z.array(check), route, warnings: z.array(z.strictObject(why)), can_submit: z.boolean(),
  summary: z.strictObject({ cost: AMOUNT, one_contract: AMOUNT, max_loss: AMOUNT, target_px: word, target_gain: AMOUNT.nullable(), risk_budget: AMOUNT.nullable() }),
  quote: z.strictObject({ bid: word, ask: word, age_ms: z.number().nullable() }), tick: text,
}))
const placed = contractSchema<OrderPlaced>()(z.strictObject({ trade_id: text, order_id: text, command_id: text }))

/** Every command is one action with its own id and key, sent once. */
export function ticketEngine(inside: () => boolean = insideApp, transport?: Transport) {
  if (!inside()) return null
  const bridge = createBridge(transport)
  return {
    preflight: (ticket: OrderTicket) => bridge.command('orders.preflight', ticket, preflight).send(),
    place: (order: PlaceOrder) => bridge.command('orders.place', order, placed).send(),
  }
}

export type TicketEngine = NonNullable<ReturnType<typeof ticketEngine>>
