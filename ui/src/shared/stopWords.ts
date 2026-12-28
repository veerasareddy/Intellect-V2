// The words for the engine's list of what is open (19 §4). A word that is not here is said to be
// unknown, and is never read as the harmless one.
import type { OrderState, SafetyScope, StopList, StopOrder, StopPosition } from '@/contract/types'
import { etDateTime } from './etTime'
import { orderStatus } from './orderStatus'

const PROTECTION: Readonly<Record<string, { readonly text: string; readonly rank: number }>> = {
  NONE: { text: 'Nothing covers the whole quantity.', rank: 0 },
  LEG_EXPOSED: { text: 'A short leg is uncovered. It waits for you.', rank: 1 },
  AT_BROKER: { text: 'A sell order for all of it rests at the broker and goes on working. Intellect no longer watches your stop once it is closed.', rank: 3 },
  WITH_ENGINE: { text: 'Simulated. It ends with Intellect.', rank: 3 },
  EXIT_RUNS: { text: 'Intellect is selling this now. It closes only when the sale is done.', rank: 3 },
  AWAITS_SETTLEMENT: { text: 'It only waits for settlement and needs no order.', rank: 3 },
}

interface Protection {
  readonly text: string
  /** True where nothing covers the position, also where nobody can tell. */
  readonly unprotected: boolean
}

export function protectionOf(word: StopPosition['protection']): Protection {
  const known = PROTECTION[word]
  if (known === undefined) return { text: `Unknown protection (${word}). Take it as not protected.`, unprotected: true }
  return { text: known.text, unprotected: known.rank < 3 }
}

/** The unprotected first; otherwise as the engine listed them. */
export const unprotectedFirst = (positions: readonly StopPosition[]): readonly StopPosition[] =>
  [...positions].sort((a, b) => (PROTECTION[a.protection]?.rank ?? 2) - (PROTECTION[b.protection]?.rank ?? 2))

const AT_STOP: Readonly<Record<string, string>> = {
  CANCELLED: 'It will be cancelled.',
  STAYS: 'It stays at the broker.',
  ENDS: 'Simulated: it ends when Intellect closes.',
  MAY_FILL: 'It may still fill.',
}
export const atStopText = (word: StopOrder['at_stop']): string => AT_STOP[word] ?? `Unknown what becomes of it (${word}). It may still fill.`

const ORDER_STATES: Readonly<Record<OrderState, true>> = {
  CREATED: true, NOT_SENT: true, SUBMITTING: true, ACKED: true, PARTIAL: true, FILLED: true, REJECTED: true, CANCEL_PENDING: true,
  CANCELLED: true, REPLACE_PENDING: true, EXPIRED: true, UNKNOWN: true, UNKNOWN_OWNER_ACKNOWLEDGED: true, OFF_PLATFORM_RESOLVED: true, NOT_ACCEPTED: true,
}

/** The words the screens use for an order's state. The list has no filled quantity to add to `PARTIAL`. */
export function orderStateText(state: OrderState): string {
  if (!Object.hasOwn(ORDER_STATES, state)) return `Unknown state (${state})`
  return state === 'PARTIAL' ? 'PARTIAL' : orderStatus(state, 0, 0).label
}

const VENUES:Readonly<Record<string, string>> = { ibkr: 'Interactive Brokers', tastytrade: 'tastytrade', sim: 'the simulator' }
export const venuesText = (venues: StopList['venues_not_ready']): string => venues.map((venue) => VENUES[venue] ?? `unknown (${venue})`).join(', ')

const CAUSES: Readonly<Record<string, string>> = {
  journal_append_failures: 'the journal cannot be written',
  database_integrity: 'the database failed its check',
  engine_heartbeat_age: 'the engine stood still',
  ledger_unbalanced_entries: 'the books do not balance',
}
export const causeText = (cause: NonNullable<StopList['halt']>['cause']): string => CAUSES[cause] ?? `unknown (${cause})`

export const haltText = (halt: NonNullable<StopList['halt']>): string =>
  `Trading is halted since ${etDateTime(halt.since)}: ${causeText(halt.cause)}.`
/** Where a block or an invariant holds, in words (16 §7). */
export const scopeText = (block: SafetyScope): string => {
  switch (block.scope) {
    case 'PLATFORM': return 'All trading'
    case 'VENUE': return `Broker ${block.key}`
    case 'ACCOUNT': return `Account ${block.key}`
    case 'INSTRUMENT': return block.key
    case 'EXPOSURE': return `Contract ${block.key}`
    case 'STRATEGY': return `Strategy ${block.key}`
    case 'PLAN': return `Automated entries of plan ${block.key.wealth_plan} (${block.key.environment})`
  }
}
