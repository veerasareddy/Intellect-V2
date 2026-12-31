// What the owner is asked before a command and what that command then sends: the words and the
// command are written from the same figures, so what is confirmed is what goes out.
import type { Order, Position, Positions, UnassignedSale } from '@/contract/types'
import type { Sent } from '@/shared/useSending'
import { contractName, price, realMoney, quoteText, isEnginesSell, isOwnersLimit, RULE, unconfirmed } from './words'
import { isWorking } from './orders'

/** The commands of the owner on what is held, as a confirmation gives them. The data layer's engine is one. */
export interface Commands {
  readonly modify: (orderId: string, limit: string, qty: string | null) => Promise<Sent>
  readonly cancel: (orderId: string) => Promise<Sent>
  readonly cancelAll: () => Promise<Sent>
  readonly limitExit: (tradeId: string, limit: string) => Promise<Sent>
  readonly limitExitOverCost: (tradeId: string, share: string) => Promise<Sent>
  readonly flatten: (tradeId: string, unconfirmed: boolean) => Promise<Sent>
  readonly flattenAll: (unconfirmed: readonly string[]) => Promise<Sent>
  readonly takeOver: (tradeId: string, targetOn: boolean) => Promise<Sent>
  readonly handBack: (tradeId: string, to: 'SYSTEM_MANAGED' | 'PROTECTION_ONLY') => Promise<Sent>
  readonly assign: (execKey: string, tradeId: string) => Promise<Sent>
}

export type Action =
  | { readonly kind: 'sell'; readonly trade: string }
  | { readonly kind: 'sell-all' }
  /** The page asks by itself: a close that was asked for now waits for the broker (13 §5c). */
  | { readonly kind: 'unconfirmed'; readonly trades: readonly string[] }
  | { readonly kind: 'limit'; readonly trade: string }
  | { readonly kind: 'modify'; readonly order: string }
  | { readonly kind: 'cancel'; readonly order: string }
  | { readonly kind: 'cancel-all' }
  | { readonly kind: 'takeover'; readonly trade: string }
  | { readonly kind: 'handback'; readonly trade: string; readonly to: 'SYSTEM_MANAGED' | 'PROTECTION_ONLY' }
  | { readonly kind: 'assign'; readonly sale: string; readonly trade: string }
  /** A limit sell that earns this share over what the position cost ("0.1" is 10 %). */
  | { readonly kind: 'sell-above'; readonly trade: string; readonly share: string; readonly words: string }

/** What the page holds when it asks: the positions, the orders and the commands. */
export interface Seen {
  readonly data: Positions
  readonly orders: readonly Order[]
}

export interface Plan {
  readonly title: string
  readonly message: string
  readonly confirmLabel: string
  readonly danger: boolean
  /** A second word the owner may give; unticked, the command leaves those trades out. */
  readonly box?: string
  /** How the result is named. */
  readonly label: string
  readonly run: (engine: Commands, ticked: boolean) => Promise<Sent>
}

/** The words of 13 §5c. */
const NOT_SAID = 'The broker has not confirmed what you hold. If you already sold there, this sale opens a short position.'
const AT_ONCE = 'Intellect judges this position by its rules at once. One of them is due now, so it can be sold right away.'
const NOT_KNOWN = 'It is not known whether a rule is due now, so it can be sold right away.'

const real = (on: boolean, text: string): string => (on ? `REAL ORDER. ${text}` : text)
const waitsForBroker = (p: Position): boolean => p.exit?.waits_for?.position_unconfirmed === true
const named = (p: Position): string => `${contractName(p)} (#${p.trade_id})`

const find = (seen: Seen, trade: string): Position | null => seen.data.positions.find((p) => p.trade_id === trade) ?? null
const orderOf = (seen: Seen, id: string): Order | null => seen.orders.find((o) => o.order_id === id) ?? null

function sell(p: Position): Plan {
  const waits = waitsForBroker(p)
  const text = `Sell all ${p.qty} contracts of ${named(p)} at market. Intellect works the sale down in steps until it fills, and the protective order is replaced by it.`
  return {
    title: 'Sell at market?', confirmLabel: waits ? 'Sell anyway' : 'Sell at market', danger: true, label: `Sale of ${named(p)}`,
    message: real(realMoney(p.route, p.book), waits ? `${NOT_SAID} ${text}` : text),
    run: (engine) => engine.flatten(p.trade_id, waits),
  }
}

function sellAll(seen: Seen): Plan | null {
  const longs = seen.data.positions.filter((p) => p.side === 'LONG')
  if (longs.length === 0) return null
  const shorts = seen.data.positions.filter((p) => p.side === 'SHORT')
  const waiting = longs.filter(waitsForBroker)
  const text = [`Sell all ${String(longs.length)} open ${longs.length === 1 ? 'position' : 'positions'} at market and cancel their working orders.`]
  text.push(`To be sold: ${longs.map(named).join(', ')}.`)
  if (shorts.length > 0) text.push(`Not sold, because they are short: ${shorts.map(named).join(', ')}.`)
  if (waiting.length > 0) text.push(`${NOT_SAID} These wait for that: ${waiting.map(named).join(', ')}. Unless you tick the box, they wait and the others are sold.`)
  return {
    title: 'Close every position?', confirmLabel: 'Close all positions', danger: true, label: 'Close all positions',
    message: real(longs.some((p) => realMoney(p.route, p.book)), text.join(' ')),
    ...(waiting.length === 0 ? {} : { box: `Sell these too: ${waiting.map(named).join(', ')}` }),
    run: (engine, ticked) => engine.flattenAll(ticked ? waiting.map((p) => p.trade_id) : []),
  }
}

function askAgain(seen: Seen, trades: readonly string[]): Plan | null {
  const waiting = asksFor(seen.data, trades)
  const [first] = waiting
  if (first === undefined) return null
  const names = waiting.map(named).join(', ')
  return {
    title: 'Sell without the broker’s answer?', confirmLabel: 'Sell anyway', danger: true, label: `Sale of ${names}`,
    message: real(waiting.some((p) => realMoney(p.route, p.book)), `${NOT_SAID} Waiting: ${names}.`),
    run: (engine) => (waiting.length === 1 ? engine.flatten(first.trade_id, true) : engine.flattenAll(waiting.map((p) => p.trade_id))),
  }
}

function cancel(o: Order): Plan {
  const label = `Cancel of the ${o.side} order on #${o.trade_id}`
  const run: Plan['run'] = (engine) => engine.cancel(o.order_id)
  if (isEnginesSell(o)) return {
    title: 'Cancel Intellect’s sell order?', confirmLabel: 'Cancel the order', danger: true, label, run,
    message: `#${o.trade_id} moves to "You manage": nothing protects the position, an exit that runs ends, and Intellect will not place the order again.`,
  }
  const after = isOwnersLimit(o) ? ' Your choice of who manages the position stays as it is.' : ''
  return {
    title: 'Cancel this order?', confirmLabel: 'Cancel order', danger: false, label, run,
    message: `Cancel the ${o.side} ${o.qty} order on #${o.trade_id}.${after}`,
  }
}

function cancelAll(seen: Seen): Plan {
  // An exit with no working order goes on after the cancel, so the confirmation names it.
  const goesOn = seen.data.positions.filter((p) => p.exit?.step === 'HELD' || p.exit?.step === 'ROUND_PAUSE')
  const also = goesOn.length === 0 ? '' : ` It cancels orders, not exits: the exit of ${goesOn.map(named).join(', ')} has no working order and goes on.`
  const selling = new Set(seen.orders.filter((o) => isWorking(o) && (o.role === 'PROTECT' || o.role === 'EXIT')).map((o) => o.trade_id))
  const bare = seen.data.positions.filter((p) => selling.has(p.trade_id))
  const left = bare.length === 0 ? '' : ` Left without a sell order: ${bare.map(named).join(', ')}.`
  return {
    title: 'Cancel every working order?', confirmLabel: 'Cancel all orders', danger: true, label: 'Cancel all orders',
    message: `Cancel every working order. This includes protective orders: a position whose protection is cancelled moves to "You manage", and Intellect will not place it again.${left}${also}`,
    run: (engine) => engine.cancelAll(),
  }
}

/** What handing a position back would do at once, as the engine said it (13 §5c). */
function handBackWords(p: Position): string | null {
  if (p.policy !== 'USER_MANAGED' && p.policy !== 'UNRESOLVED') return null
  if (p.hand_back === null) return NOT_KNOWN
  return p.hand_back.due === null ? null : `${AT_ONCE} The rule: ${RULE[p.hand_back.due]}.`
}

function takeOver(p: Position): Plan {
  const target = p.target === null ? 'No target sell is placed.' : 'Its target sell order stays until you change or cancel it.'
  // The owner's own order stays; an exit of Intellect's that runs ends with the takeover.
  const runs = p.exit !== null && p.exit.step !== 'ENDED' && p.exit.step !== 'OWNER_ORDER'
  const ends = runs ? ' The exit that runs now ends: nothing is sold by it any more.' : ''
  return {
    title: `Manage #${p.trade_id} yourself?`, confirmLabel: 'You manage it', danger: true, label: `You manage #${p.trade_id}`,
    message: `You place and move every exit. Intellect's stops stop. ${target}${ends}`,
    run: (engine) => engine.takeOver(p.trade_id, p.target !== null),
  }
}

function handBack(p: Position, to: 'SYSTEM_MANAGED' | 'PROTECTION_ONLY'): Plan {
  const due = handBackWords(p)
  return {
    title: `Hand #${p.trade_id} back to Intellect?`, confirmLabel: 'Hand it back', danger: due !== null, label: `Intellect manages #${p.trade_id}`,
    message: due ?? 'Intellect places the target, runs the stops and exits for you.',
    run: (engine) => engine.handBack(p.trade_id, to),
  }
}

function assign(sale: UnassignedSale, trade: string): Plan {
  const at = sale.px === null ? 'at a price the broker has not said' : `at ${price(sale.px)}`
  return {
    title: `Count this sale in #${trade}?`, confirmLabel: 'Count it there', danger: true, label: `Sale counted in #${trade}`,
    message: `The sale of ${sale.qty} ${contractName(sale)} ${at} is booked to this trade. It cannot be taken back.`,
    run: (engine) => engine.assign(sale.exec_key, trade),
  }
}

function sellAbove(p: Position, share: string, words: string): Plan {
  const text = `Place a limit sell of ${named(p)} ${words} above what it cost.${laterStop(p)}`
  return {
    title: `Sell ${words} above cost?`, confirmLabel: 'Place limit sell', danger: false, label: `Limit sell of ${named(p)}`,
    message: real(realMoney(p.route, p.book), text), run: (engine) => engine.limitExitOverCost(p.trade_id, share),
  }
}

const of = <T,>(found: T | null | undefined, plan: (one: T) => Plan): Plan | null => (found === null || found === undefined ? null : plan(found))

/** The confirmation of an action, or null where it has none (a price form) or what it is about is gone. */
export function confirmationOf(action: Action, seen: Seen): Plan | null {
  switch (action.kind) {
    case 'sell': return of(find(seen, action.trade), sell)
    case 'sell-all': return sellAll(seen)
    case 'unconfirmed': return askAgain(seen, action.trades)
    case 'cancel': return of(orderOf(seen, action.order), cancel)
    case 'cancel-all': return cancelAll(seen)
    case 'takeover': return of(find(seen, action.trade), takeOver)
    case 'handback': return of(find(seen, action.trade), (p) => handBack(p, action.to))
    case 'assign': return of(seen.data.unassigned.find((s) => s.exec_key === action.sale), (s) => assign(s, action.trade))
    case 'sell-above': return of(find(seen, action.trade), (p) => sellAbove(p, action.share, action.words))
    case 'limit': case 'modify': return null
  }
}

interface PriceForm {
  readonly title: string
  readonly context: string
  readonly priceLabel: string
  readonly initialPrice: string
  readonly initialQty?: string
  /** What a change may not go above, and the words that say why (28). */
  readonly atMost?: { readonly price: number; readonly qty: number; readonly why: string }
  readonly submitLabel: string
  readonly label: string
  readonly run: (engine: Commands, price: string, qty: string | null) => Promise<Sent>
}

/** A stop that is decided after the owner's limit exit replaces it (19 §4). Intellect's stops run only where it manages. */
const laterStop = (p: Position | null): string =>
  (p !== null && p.side === 'LONG' && (p.policy === 'SYSTEM_MANAGED' || p.policy === 'PROTECTION_ONLY') ? ' A stop that is due later replaces your order.' : '')

function limitForm(p: Position): PriceForm {
  const buy = p.side === 'SHORT'
  const waits = waitsForBroker(p) ? ` · ${unconfirmed(p) ?? ''}` : ''
  const context = real(realMoney(p.route, p.book), `${contractName(p)} · ${quoteText(p.quote)} · entry ${price(p.avg_cost)}${waits}${laterStop(p)}`)
  return {
    title: buy ? `Buy back #${p.trade_id}` : `Limit exit for #${p.trade_id}`, context, priceLabel: buy ? 'Buy limit price' : 'Sell limit price',
    initialPrice: (buy ? p.quote.ask : (p.target?.px ?? p.quote.bid)) ?? '', submitLabel: buy ? 'Place buy back' : 'Place limit exit',
    label: `${buy ? 'Buy back' : 'Limit exit'} for #${p.trade_id}`,
    run: (engine, limit) => engine.limitExit(p.trade_id, limit),
  }
}

/** The words of 28 for an entry that the engine sized. */
const SIZED = 'The engine sized this entry. To buy more, place your own order beside it. To pay more, cancel it and place your own order.'

/** What an entry may be changed to. An order does not say who placed it: without a position it is not known. */
function entryTerms(o: Order, p: Position | null): { note: string; atMost?: PriceForm['atMost'] } {
  if (p === null) return { note: ' If Intellect placed this entry itself, it takes no larger quantity and no higher limit.' }
  if (p.origin !== 'STRATEGY') return { note: '' }
  const most = { price: Number(o.limit_px), qty: Number(o.qty), why: SIZED }
  return { note: ` ${SIZED}`, atMost: most }
}

function modifyForm(o: Order, p: Position | null): PriceForm {
  // Only an entry has a quantity to change: of a sell only the price can be changed.
  const entry = o.role === 'ENTRY' ? entryTerms(o, p) : null
  const note = entry === null ? (isOwnersLimit(o) ? laterStop(p) : '') : entry.note
  const size = entry === null ? {} : { initialQty: o.qty, ...(entry.atMost === undefined ? {} : { atMost: entry.atMost }) }
  const context = `${contractName({ contract: o.contract, other_contract: null })} · ${quoteText(o.quote)}${note}`
  return {
    title: `Change order on #${o.trade_id}`, context: real(o.route.manual_route === 'ACCOUNT' && o.route.real_money, context),
    priceLabel: 'New limit price', initialPrice: o.limit_px ?? '', ...size, submitLabel: 'Change order', label: `Change of order on #${o.trade_id}`,
    run: (engine, limit, qty) => engine.modify(o.order_id, limit, qty),
  }
}

export function priceFormOf(action: Action, seen: Seen): PriceForm | null {
  if (action.kind === 'limit') { const p = find(seen, action.trade); return p === null ? null : limitForm(p) }
  if (action.kind === 'modify') { const o = orderOf(seen, action.order); return o === null ? null : modifyForm(o, find(seen, o.trade_id)) }
  return null
}

/** Only when a flatten of all would sell nothing that no close was asked for may one press answer for several. */
const everyOneClosing = (data: Positions): boolean => data.positions.every((p) => p.side === 'SHORT' || p.exit?.reason === 'OWNER_FLATTEN')

/** Which of these trades one question may ask about: all that still wait, else the first of them. */
function asksFor(data: Positions, trades: readonly string[]): readonly Position[] {
  const waiting = data.positions.filter((p) => trades.includes(p.trade_id) && waitsForBroker(p))
  return everyOneClosing(data) ? waiting : waiting.slice(0, 1)
}

/** The trades whose close waits for the broker and have not been asked about yet (13 §5c). */
export function toAsk(data: Positions, asked: ReadonlySet<string>): readonly string[] {
  const flattening = data.positions.filter((p) => p.exit?.reason === 'OWNER_FLATTEN' && !asked.has(p.trade_id))
  return asksFor(data, flattening.map((p) => p.trade_id)).map((p) => p.trade_id)
}

/** Those of the asked trades that still wait. The others are asked about anew if they wait again. */
export function stillWaiting(data: Positions, asked: ReadonlySet<string>): Set<string> {
  return new Set(data.positions.filter((p) => asked.has(p.trade_id) && waitsForBroker(p)).map((p) => p.trade_id))
}

/** Whether two confirmations say the same to the owner. */
export const sameWords = (a: Plan, b: Plan): boolean =>
  a.title === b.title && a.message === b.message && a.confirmLabel === b.confirmLabel && a.box === b.box

/** What a command is about: it locks the controls of that and of nothing else. */
export function subjectOf(action: Action, seen: Seen): string {
  if (action.kind === 'assign') return action.sale
  if ('trade' in action) return action.trade
  if ('order' in action) return orderOf(seen, action.order)?.trade_id ?? action.order
  if (action.kind === 'cancel-all') return action.kind
  const [only, more] = action.kind === 'unconfirmed' ? action.trades : []
  return only !== undefined && more === undefined ? only : 'sell-all'
}

/** The trades that the words of a dialog have already asked about. */
export function askedBy(action: Action, data: Positions): readonly string[] {
  if (action.kind === 'sell') return data.positions.filter((p) => p.trade_id === action.trade && waitsForBroker(p)).map((p) => p.trade_id)
  if (action.kind === 'sell-all') return data.positions.filter(waitsForBroker).map((p) => p.trade_id)
  return action.kind === 'unconfirmed' ? asksFor(data, action.trades).map((p) => p.trade_id) : []
}
