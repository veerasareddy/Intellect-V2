// The session player on the engine (19 §4, 33 §5): the sessions, its commands and the topics
// `player` and `events`. Inside the app only. Answers are passed on as the engine sent them.
import { z } from 'zod'
import type {
  Fact, JournalEvent, LoadedSession, PlayedWith, PlayerControl, PlayerSessions, PlayerState, RecentEvents,
} from '@/contract/types'
import { ACCEPTED, contractSchema, createBridge, insideApp, REFUSAL, type Transport } from './bridge'
import { topicCopies } from './topics'

/** As many as the topic `events` begins with (19 §5). */
export const EVENTS_KEPT = 150

const kind = z.enum(['RECORDED', 'SYNTHETIC'])
const session = z.strictObject({ session: z.string(), kind, date: z.string() })
const sessions = contractSchema<PlayerSessions>()(z.strictObject({ sessions: z.array(session) }))
const loaded = contractSchema<LoadedSession>()(z.strictObject({
  session: z.string(), kind, date: z.string(), start_capital: z.string(), runs: z.enum(['SHIPPED', 'OWN']),
  position: z.string(), playing: z.boolean(), over: z.boolean(), broker_unwatched: z.boolean(),
}))
const state = contractSchema<PlayerState>()(z.strictObject({ loaded: loaded.nullable(), not_loaded: z.exactOptional(REFUSAL) }))

const amount = z.strictObject({ amount: z.string(), currency: z.string() })
const reason = z.strictObject({ reason_code: z.string(), message: z.string() })
const fact = contractSchema<Fact>()(z.strictObject({
  name: z.string(),
  value: z.discriminatedUnion('kind', [
    z.strictObject({ kind: z.literal('TEXT'), value: z.string() }),
    z.strictObject({ kind: z.literal('COUNT'), value: z.number() }),
    z.strictObject({ kind: z.literal('QTY'), value: z.string() }),
    z.strictObject({ kind: z.literal('PRICE'), value: z.string() }),
    z.strictObject({ kind: z.literal('PERCENT'), value: z.string() }),
    z.strictObject({ kind: z.literal('MONEY'), value: amount }),
    z.strictObject({ kind: z.literal('REASON'), value: reason }),
  ]),
}))
const journalEvent = contractSchema<JournalEvent>()(z.strictObject({
  event_id: z.string(), at: z.string(), event: z.string(), trade_id: z.string().nullable(), order_id: z.string().nullable(),
  facts: z.array(fact), reject: z.strictObject({ venue_text: z.string().nullable(), reason_code: z.string(), message: z.string() }).nullable(),
}))
const recent = contractSchema<RecentEvents>()(z.strictObject({ events: z.array(journalEvent) }))

/** The newest first, as the snapshot of the topic has them. */
export const withEvent = (held: RecentEvents, event: JournalEvent): RecentEvents =>
  ({ events: [event, ...held.events].slice(0, EVENTS_KEPT) })

/** The engine's side of the player, or null in a browser, where there is no engine. */
export function playerEngine(inside: () => boolean = insideApp, transport?: Transport) {
  if (!inside()) return null
  const bridge = createBridge(transport)
  const player = topicCopies<PlayerState, PlayerState>(
    (_key, listener) => bridge.subscribe('player', { snapshot: state, delta: state }, listener),
    (_held, change) => change,
  )()
  const events = topicCopies<RecentEvents, JournalEvent>(
    (_key, listener) => bridge.subscribe('events', { snapshot: recent, delta: journalEvent }, listener),
    withEvent,
  )()
  const control = (body: PlayerControl) => bridge.command('player.control', body, ACCEPTED).send()
  return {
    player,
    events,
    sessions: () => bridge.query('player.sessions', {}, sessions),
    // `token`: of the list of what is open that the owner has confirmed (19 §4).
    load: (name: string, startCapital: string, runs: PlayedWith, token: string | null = null) =>
      control({ action: 'LOAD', session: name, start_capital: startCapital, runs, token }),
    drive: (action: 'PLAY' | 'PAUSE' | 'STEP') => control({ action }),
    leave: (token: string | null = null) => control({ action: 'LEAVE', token }),
  }
}

export type PlayerEngine = NonNullable<ReturnType<typeof playerEngine>>
