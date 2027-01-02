// The evidence of `STOP_NEEDS_CONFIRMATION` (19 §4): what is open when the app would end.
import { z } from 'zod'
import type { OrderState, PositionSide, StopList, StopOrder, StopPosition } from '@/contract/types'

export const STOP_NEEDS_CONFIRMATION = 'STOP_NEEDS_CONFIRMATION'

/**
 * A word of the engine. Any text passes: the page shows a word it does not know as unknown, and a
 * list that was refused for it would show the owner nothing.
 */
const word = <T extends string>() => z.custom<T>((value) => typeof value === 'string')

const position = z.strictObject({
  position: z.string(), side: word<PositionSide>(), qty: z.string(), simulated: z.boolean(), protection: word<StopPosition['protection']>(),
})
const order = z.strictObject({
  order_id: z.string(), account: z.string(), contract: z.string(), side: word<StopOrder['side']>(), open_qty: z.string(),
  simulated: z.boolean(), state: word<OrderState>(), at_stop: word<StopOrder['at_stop']>(),
})
type Halt = NonNullable<StopList['halt']>
const condition = z.strictObject({ invariant: word<Halt['cause']>(), healthy: z.boolean() })
export const STOP_LIST: z.ZodType<StopList> = z.strictObject({
  token: z.string(),
  in_session_window: z.boolean(),
  state_known: z.boolean(),
  positions: z.array(position),
  orders: z.array(order),
  venues_not_ready: z.array(word<StopList['venues_not_ready'][number]>()),
  halt: z.strictObject({ cause: word<Halt['cause']>(), since_ts_ns: z.number(), since: z.string(), conditions: z.array(condition) }).nullable(),
  fees_not_final: z.number(),
})

/** Null for a list this page cannot read whole: then there is no way on from it. */
export const stopListOf = (evidence: unknown): StopList | null => STOP_LIST.safeParse(evidence).data ?? null
