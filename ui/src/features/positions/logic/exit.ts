// An exit that has not closed its position (13 §5): its step, its cause and what the owner can do.
import type { Order, Position } from '@/contract/types'
import { etClock } from '@/shared/etTime'
import { orderKind, price, RULE } from '@/shared/positions/words'

type Exit = NonNullable<Position['exit']>

const STEP: Readonly<Record<Exit['step'], string>> = {
  CLEARING: 'Cancelling the other sell first', RUNG0: 'Selling: limit order, try 1 of 4', RUNG1: 'Selling: limit order, try 2 of 4',
  RUNG2: 'Selling: limit order, try 3 of 4', RUNG3: 'Selling: limit order, try 4 of 4', MKT: 'Selling at the market price',
  ROUND_PAUSE: 'Pausing before the next try', HELD: 'Waiting, nothing is being sold', OWNER_ORDER: 'Your own sell order is working',
  ENDED: 'Stopped: Intellect will not sell this by itself',
}

const LOST = 'Intellect cannot sell while this order may still fill. To close the position now, sell at the broker. ' +
  'If the lost order fills after that, you are short.'
const ASSIGN = 'When a sale at the broker is counted in none of your trades yet, say in the list below which trade it was: that frees the exit too.'
/** What frees an exit that this cause holds, beyond what the cause says itself (13 §5). */
const FREES: Readonly<Record<string, string>> = {
  MARKET_SELL_REFUSED_LIVE_SELL: LOST, SELL_OVERLAP: ASSIGN, SELL_WOULD_EXCEED_LONG: ASSIGN, EXPOSURE_RECONCILING: ASSIGN,
}

/** The order an exit waits for, so that it can be found in the list of working orders. */
function holder(id: string, orders: readonly Order[]): string {
  const o = orders.find((one) => one.order_id === id)
  if (o === undefined) return `It is held by order ${id}, which is not in the list of working orders.`
  return `It is held by the ${o.side} ${o.qty} ${orderKind(o)} order ${o.limit_px === null ? 'at market' : `at ${price(o.limit_px)}`} on #${o.trade_id}.`
}

function waiting(cause: NonNullable<Exit['waits_for']>, unassigned: boolean, orders: readonly Order[]): string[] {
  const lines = [cause.message.endsWith('.') ? cause.message : `${cause.message}.`]
  if (cause.order_id !== null) lines.push(holder(cause.order_id, orders))
  if (cause.only_owner_can_end) lines.push('Only you can end the order that is in the way, at the broker.')
  const frees = FREES[cause.reason_code]
  if (frees !== undefined) lines.push(frees)
  // A sale in no trade can keep a lost order unknown; assigning it frees the exit.
  if (frees === LOST && unassigned) lines.push(ASSIGN)
  if (cause.position_unconfirmed) lines.push('The broker has not confirmed what you hold. Press Sell to sell anyway.')
  return lines
}

interface ExitWords {
  readonly step: string
  readonly lines: readonly string[]
  /** It stands still or has ended, so it is shown as a problem. */
  readonly stuck: boolean
}

export function exitWords(exit: Exit, unassigned: boolean, orders: readonly Order[] = []): ExitWords {
  const stuck = exit.step === 'HELD' || exit.step === 'ENDED' || exit.step === 'ROUND_PAUSE' || exit.stop_stands
  const lines = [`Why: ${RULE[exit.reason]}, round ${String(exit.round)}.`, ...(exit.waits_for === null ? [] : waiting(exit.waits_for, unassigned, orders))]
  if (exit.next_try !== null) lines.push(`Next try at ${etClock(exit.next_try)}.`)
  if (exit.stop_stands) lines.push('Your own sell order works in the place of the exit that a stop had asked for. It can stay unfilled. To sell at once, press Sell.')
  if (exit.step === 'ENDED') lines.push('Order the exit again with Sell, or close it at the broker.')
  return { step: STEP[exit.step], lines, stuck }
}
