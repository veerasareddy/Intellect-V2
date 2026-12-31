// What the Rust engine answers about open positions and working orders (19 §4), inside the app only:
// the topics `positions` and `orders`, one copy of each for the whole app, and the commands of the
// owner. Answers are passed on as the engine sent them.
import { z } from 'zod'
import type {
  Order, Orders, OrderTrace, Positions, PositionsChanged, Venues,
} from '@/contract/types'
import { ACCEPTED, contractSchema, createBridge, insideApp, type Answer, type Transport } from './bridge'
import { AMOUNT } from './statistics'
import { topicCopies, type TopicCopy } from './topics'
import { JOURNAL_EVENT } from './tradeRecord'
import { CONTRACT } from './trades'

const text = z.string()
const word = text.nullable()
const count = z.number().int().nonnegative()
const book = z.enum(['LIVE', 'PAPER', 'DRY'])
/** That of the trade: who placed it (19 §4, ADR-0060). */
const origin = z.enum(['STRATEGY', 'MANUAL', 'EXTERNAL'])
const mark = z.enum([
  'FILL_PROTECTION', 'SHIELD_REPRICE', 'SOFT_STOP', 'TIME_STOP_PROFIT_LOCK', 'EXTENSION_LOSS', 'HARD_STOP', 'MAX_HOLD',
  'STALE_SELL_RESCUE', 'LIQUIDATION_WINDOW', 'OWNER_MODIFY', 'OWNER_FLATTEN', 'OWNER_LIMIT_EXIT',
])
const why = z.strictObject({ reason_code: text, message: text })
const reject = z.strictObject({ reason_code: text, message: text, venue_text: word })
const rejectClass = z.enum(['TEMPORARY', 'PERMANENT', 'UNCLASSIFIED'])
const quote = z.strictObject({ bid: word, ask: word, age_ms: z.number().nullable() })
const route = z.union([
  z.strictObject({ manual_route: z.literal('ACCOUNT'), destination: text, real_money: z.boolean() }),
  z.strictObject({ manual_route: z.literal('SIM') }),
])

const amounts = { required: text, working: text }
const plain = <S extends string>(state: S) => z.strictObject({ ...amounts, state: z.literal(state) })
const waits = <S extends string>(state: S) => z.strictObject({ ...amounts, state: z.literal(state), waits_for: why.nullable() })
const protection = z.discriminatedUnion('state', [
  plain('NONE'), waits('OBLIGATED'), plain('PLACING'), plain('COVERED'), waits('GAP'), plain('REPLACING'), plain('OVERLAP_DETECTED'),
  z.strictObject({ ...amounts, state: z.literal('SLOW_RETRY'), reject, class: rejectClass, next_try_ts_ns: z.number().nullable(), next_try: word }),
  z.strictObject({ ...amounts, state: z.literal('CANNOT_PLACE'), reject, class: rejectClass }),
  plain('EXIT_MODE'),
])
const shield = z.strictObject({
  shield: z.enum(['RAPID', 'DAY']),
  state: z.enum(['ARMED', 'TIME_STOP_GREEN', 'TIME_STOP_RED', 'EXTENDED', 'SOFT_STOP_DONE', 'EXTENSION_LOSS_DONE', 'EXITING']),
  hard_stop_px: word,
  next: z.strictObject({ rule: mark, due_in_s: z.number().nullable() }).nullable(),
})
const exit = z.strictObject({
  step: z.enum(['CLEARING', 'RUNG0', 'RUNG1', 'RUNG2', 'RUNG3', 'MKT', 'ROUND_PAUSE', 'HELD', 'OWNER_ORDER', 'ENDED']),
  reason: mark,
  round: count,
  waits_for: z.strictObject({
    reason_code: text, message: text, order_id: word, only_owner_can_end: z.boolean(), position_unconfirmed: z.boolean(),
  }).nullable(),
  next_try_ts_ns: z.number().nullable(), next_try: word, stop_stands: z.boolean(),
})

const position = z.strictObject({
  trade_id: text, side: z.enum(['LONG', 'SHORT']), route, book, origin,
  strategy: z.strictObject({ id: text, version: count, name: text }).nullable(),
  opened: text, qty: text, avg_cost: word, cost: AMOUNT.nullable(), quote, value: AMOUNT.nullable(), pnl: AMOUNT.nullable(), pnl_pct: word,
  policy: z.enum(['SYSTEM_MANAGED', 'USER_MANAGED', 'PROTECTION_ONLY', 'UNRESOLVED']),
  protection, hard_stop_armed: z.boolean(), shield: shield.nullable(),
  target: z.strictObject({ px: text, if_fills: AMOUNT, to_go: word, progress: word }).nullable(),
  exit: exit.nullable(), hand_back: z.strictObject({ due: mark.nullable() }).nullable(),
  entry_working: z.boolean(), reconciling: z.boolean(),
  contract: CONTRACT.nullable(), other_contract: word,
})
const totals = z.strictObject({
  positions: count, working_orders: count, contracts: count, covered: count, cost: AMOUNT.nullable(), value: AMOUNT.nullable(),
  net_pnl: AMOUNT.nullable(), if_targets_fill: AMOUNT.nullable(), max_loss: AMOUNT.nullable(), reward_to_risk: word,
})
const sale = z.strictObject({
  exec_key: text, account: text, side: z.enum(['BUY', 'SELL']), at: text, qty: text, px: word, trades: z.array(text),
  contract: CONTRACT.nullable(), other_contract: word,
})
const perBook = z.strictObject({ real: totals, dry_run: totals })
export const POSITIONS = contractSchema<Positions>()(z.strictObject({
  positions: z.array(position), totals: perBook, unassigned: z.array(sale),
}))
const POSITIONS_CHANGED = contractSchema<PositionsChanged>()(z.strictObject({
  upsert: z.array(position), remove: z.array(text), totals: perBook, unassigned: z.array(sale),
}))

const orderFields = {
  order_id: text, trade_id: text, contract: CONTRACT, route, origin, side: z.enum(['BUY', 'SELL']), qty: text, filled_qty: text,
  limit_px: word, avg_px: word, created: text,
  state: z.enum([
    'CREATED', 'NOT_SENT', 'SUBMITTING', 'ACKED', 'PARTIAL', 'FILLED', 'REJECTED', 'CANCEL_PENDING', 'CANCELLED', 'REPLACE_PENDING',
    'EXPIRED', 'UNKNOWN', 'UNKNOWN_OWNER_ACKNOWLEDGED', 'OFF_PLATFORM_RESOLVED', 'NOT_ACCEPTED',
  ]),
  venue_status: word, worst_case: AMOUNT.nullable(), not_sent: why.nullable(), reject: reject.nullable(),
  quote, entry_px: word, over_entry_pct: word,
}
const ORDER = contractSchema<Order>()(z.discriminatedUnion('role', [
  z.strictObject({ ...orderFields, role: z.literal('ENTRY') }),
  z.strictObject({ ...orderFields, role: z.literal('PROTECT'), reason: mark }),
  z.strictObject({ ...orderFields, role: z.literal('EXIT'), reason: mark }),
  z.strictObject({ ...orderFields, role: z.literal('UNKNOWN') }),
]))
const ORDERS = contractSchema<Orders>()(z.strictObject({ orders: z.array(ORDER) }))
const trace = contractSchema<OrderTrace>()(z.strictObject({
  order: ORDER, shown: quote.nullable(), checked: quote.nullable(), native_contract: text, marketable: z.boolean().nullable(),
  events: z.array(JOURNAL_EVENT),
}))
const venues = contractSchema<Venues>()(z.strictObject({
  venues: z.array(z.strictObject({
    id: z.enum(['ibkr', 'tastytrade', 'sim']),
    state: z.enum(['DISCONNECTED', 'CONNECTING', 'AUTHENTICATED', 'SYNCING', 'PROTECTION_SWEEP', 'READY', 'DEGRADED', 'DOWN']).nullable(),
    accounts: z.array(z.strictObject({ account: text, shown: text })),
  })),
}))
const flattened = z.strictObject({ command_id: text, left_out: z.array(z.strictObject({ trade_id: text, reason_code: text, message: text })) })

/** Replaces the rows that changed where they stand, adds the new ones at the end. */
function put<T>(held: readonly T[], changes: readonly T[], id: (one: T) => string): T[] {
  const next = new Map(changes.map((one) => [id(one), one]))
  const kept = held.map((one) => next.get(id(one)) ?? one)
  const known = new Set(held.map(id))
  return [...kept, ...changes.filter((one) => !known.has(id(one)))]
}

export function changedPositions(held: Positions, change: PositionsChanged): Positions {
  const gone = new Set(change.remove)
  return {
    positions: put(held.positions, change.upsert, (one) => one.trade_id).filter((one) => !gone.has(one.trade_id)),
    totals: change.totals,
    unassigned: change.unassigned,
  }
}

export const changedOrders = (held: Orders, order: Order): Orders => ({ orders: put(held.orders, [order], (one) => one.order_id) })

// When each quote arrived, so that a page can count its age on from the age it came with.
const came = new WeakMap<object, number>()
export const quoteCame = (quote: object): number | undefined => came.get(quote)
const stamp = (positions: Positions['positions']) => { positions.forEach((one) => came.set(one.quote, Date.now())) }

const positionCopies = new Map<Transport | undefined, TopicCopy<Positions>>()
const orderCopies = new Map<Transport | undefined, TopicCopy<Orders>>()

/** The one copy of `positions`, which the top bar reads too: the shell keeps one subscription of a topic. */
export function positionsCopy(transport?: Transport): TopicCopy<Positions> {
  let copy = positionCopies.get(transport)
  if (copy === undefined) {
    const bridge = createBridge(transport)
    copy = topicCopies<Positions, PositionsChanged>(
      (_key, listener) => bridge.subscribe('positions', { snapshot: POSITIONS, delta: POSITIONS_CHANGED }, (event) => {
        if (event.kind === 'snapshot') stamp(event.data.positions)
        if (event.kind === 'delta') stamp(event.data.upsert)
        listener(event)
      }),
      changedPositions,
    )()
    positionCopies.set(transport, copy)
  }
  return copy
}

function ordersCopy(transport?: Transport): TopicCopy<Orders> {
  let copy = orderCopies.get(transport)
  if (copy === undefined) {
    const bridge = createBridge(transport)
    copy = topicCopies<Orders, Order>(
      (_key, listener) => bridge.subscribe('orders', { snapshot: ORDERS, delta: ORDER }, listener),
      changedOrders,
    )()
    orderCopies.set(transport, copy)
  }
  return copy
}

/**
 * The engine's side of the Positions page, or null in a browser. Every command is one action: one id
 * and one key, sent once. A page that gets no answer asks for the state and never sends it again.
 */
export function positionsEngine(inside: () => boolean = insideApp, transport?: Transport) {
  if (!inside()) return null
  const bridge = createBridge(transport)
  return {
    positions: positionsCopy(transport),
    orders: ordersCopy(transport),
    venues: (): Promise<Answer<Venues>> => bridge.query('venues.list', {}, venues),
    trace: (orderId: string): Promise<Answer<OrderTrace>> => bridge.query('orders.trace', { order_id: orderId }, trace),
    modify: (orderId: string, limit: string, qty: string | null) =>
      bridge.command('orders.modify', { order_id: orderId, limit_px: limit, ...(qty === null ? {} : { qty }) }, ACCEPTED).send(),
    cancel: (orderId: string) => bridge.command('orders.cancel', { order_id: orderId }, ACCEPTED).send(),
    cancelAll: () => bridge.command('orders.cancel_all', {}, ACCEPTED).send(),
    limitExit: (tradeId: string, limit: string) =>
      bridge.command('positions.limit_exit', { trade_id: tradeId, price: { limit_px: limit } }, ACCEPTED).send(),
    /** A limit sell that earns this share over what the position cost; the engine works the price out. */
    limitExitOverCost: (tradeId: string, share: string) =>
      bridge.command('positions.limit_exit', { trade_id: tradeId, price: { over_cost_pct: share } }, ACCEPTED).send(),
    flatten: (tradeId: string, unconfirmed: boolean) =>
      bridge.command('positions.flatten', { trade_id: tradeId, ...(unconfirmed ? { position_unconfirmed: true } : {}) }, ACCEPTED).send(),
    flattenAll: (unconfirmed: readonly string[]) =>
      bridge.command('positions.flatten_all', unconfirmed.length === 0 ? {} : { position_unconfirmed: [...unconfirmed] }, flattened).send(),
    takeOver: (tradeId: string, targetOn: boolean) =>
      bridge.command('positions.set_policy', { policy: 'USER_MANAGED', trade_id: tradeId, target_on: targetOn }, ACCEPTED).send(),
    handBack: (tradeId: string, to: 'SYSTEM_MANAGED' | 'PROTECTION_ONLY') =>
      bridge.command('positions.set_policy', { policy: to, trade_id: tradeId }, ACCEPTED).send(),
    assign: (execKey: string, tradeId: string) =>
      bridge.command('positions.assign_execution', { exec_key: execKey, trade_id: tradeId }, ACCEPTED).send(),
  }
}

export type PositionsEngine = NonNullable<ReturnType<typeof positionsEngine>>
