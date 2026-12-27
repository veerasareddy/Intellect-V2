// The only module that imports Tauri. It carries the calls of the UI contract (19 §1, §5):
// every answer and every topic message is checked before a screen sees it, and failures are values,
// not exceptions.
import { Channel, invoke, isTauri } from '@tauri-apps/api/core'
import { z } from 'zod'
import type {
  Accepted, CommandEnvelope, ConfigApply, ConfigDraftSaved, ConfigOutcome, ConfigSaveDraft, ConfigSection,
  ConfigSectionRequest, ConfigSnapshot, EventEnvelope, OwnerConfirmRecoveryCode, OwnerCreate, Refusal, SessionLogin,
  SessionLogout, SignedIn, SystemStatus, SystemStatusRequest, SystemVersion, SystemVersionRequest, Topic, TopicCall,
  Heartbeat, StartFailure, JournalEvent, PlayerControl, PlayerSessions, PlayerState, RecentEvents, Definitions,
  StudioChange, Mode, Safety, SafetyResume, SetDryRun, SetKillSwitch, StopRequest, SystemState,
} from '@/contract/types'
import { after, createLink, type After } from './link'
import { STUDIO_CALLS, type StudioCommands, type StudioQueries } from './studioCalls'

// The market queries that the Options and Manual pages ask (19 §4), here in one block.
import type {
  BarsRequest, ChainRequest, ChartBars, Expiries, HistoryReadiness, InstrumentRequest, Intelligence,
  InstrumentQuote, MarketContext, NoFields, OptionChain,
} from '@/contract/types'
const MARKET_CALLS = {
  'market.expiries': 'market_expiries',
  'market.chain': 'market_chain',
  'market.bars': 'market_bars',
  'market.history_readiness': 'market_history_readiness',
  'market.intelligence': 'market_intelligence',
  'market.context': 'market_context',
} as const
interface MarketQueries {
  'market.expiries': { request: InstrumentRequest; answer: Expiries }
  'market.chain': { request: ChainRequest; answer: OptionChain }
  'market.bars': { request: BarsRequest; answer: ChartBars }
  'market.history_readiness': { request: NoFields; answer: HistoryReadiness }
  'market.intelligence': { request: InstrumentRequest; answer: Intelligence }
  'market.context': { request: InstrumentRequest; answer: MarketContext }
}

// The shell must register the same names and read the same arguments: `request` holds the JSON
// body of a query, the envelope of a command or a transport call; `subscribe` also gets `channel`.
const CALL = {
  ...MARKET_CALLS,
  ...STUDIO_CALLS,
  'system.version': 'system_version',
  'system.status': 'system_status',
  'owner.create': 'owner_create',
  'owner.confirm_recovery_code': 'owner_confirm_recovery_code',
  'session.login': 'session_login',
  'session.logout': 'session_logout',
  'config.section': 'config_section',
  'config.save_draft': 'config_save_draft',
  'config.apply': 'config_apply',
  'player.sessions': 'player_sessions',
  'player.control': 'player_control',
  'mode.set_kill_switch': 'mode_set_kill_switch',
  'mode.set_dry_run': 'mode_set_dry_run',
  'safety.resume': 'safety_resume',
  'system.shutdown': 'system_shutdown',
  'system.restart': 'system_restart',
  subscribe: 'subscribe',
  unsubscribe: 'unsubscribe',
  resync: 'resync',
  heartbeat: 'heartbeat',
} as const

// What each operation and topic carries. A caller's schema must be of exactly the type named here.
interface Queries extends MarketQueries, StudioQueries {
  'system.version': { request: SystemVersionRequest; answer: SystemVersion }
  'system.status': { request: SystemStatusRequest; answer: SystemStatus }
  'config.section': { request: ConfigSectionRequest; answer: ConfigSection }
  'player.sessions': { request: Record<string, never>; answer: PlayerSessions }
}
interface Commands extends StudioCommands {
  'owner.create': { body: OwnerCreate; answer: SignedIn }
  'owner.confirm_recovery_code': { body: OwnerConfirmRecoveryCode; answer: Accepted }
  'session.login': { body: SessionLogin; answer: SignedIn }
  'session.logout': { body: SessionLogout; answer: Accepted }
  'config.save_draft': { body: ConfigSaveDraft; answer: ConfigDraftSaved }
  'config.apply': { body: ConfigApply; answer: Accepted }
  'player.control': { body: PlayerControl; answer: Accepted }
  'mode.set_kill_switch': { body: SetKillSwitch; answer: Accepted }
  'mode.set_dry_run': { body: SetDryRun; answer: Accepted }
  'safety.resume': { body: SafetyResume; answer: Accepted }
  'system.shutdown': { body: StopRequest; answer: Accepted }
  'system.restart': { body: StopRequest; answer: Accepted }
}
export interface Held {
  totals: { real: { positions: number; working_orders: number }; dry_run: { positions: number; working_orders: number } }
  unassigned: { exec_key: string }[]
}
export interface Planned {
  platform_mode: SystemState['platform_mode']
  stop: { restarts: boolean } | null
}
interface Topics {
  config: { snapshot: ConfigSnapshot; delta: ConfigOutcome }
  player: { snapshot: PlayerState; delta: PlayerState }
  mode: { snapshot: Mode; delta: Mode }
  safety: { snapshot: Safety; delta: Safety }
  /** Of `Positions` and `PositionsChanged` only the counts, which is all that is read yet. */
  positions: { snapshot: Held; delta: Held }
  /** Of `SystemState` only the planned stop. */
  system: { snapshot: Planned; delta: Planned }
  events: { snapshot: RecentEvents; delta: JournalEvent }
  studio: { snapshot: Definitions; delta: StudioChange }
  [quotes: `quotes:${string}`]: { snapshot: InstrumentQuote; delta: InstrumentQuote }
}
type CommandBody = Commands[keyof Commands]['body']

export interface Transport {
  readonly invoke: (command: string, args: Record<string, unknown>) => Promise<unknown>
  /** The argument of `subscribe` through which the engine sends a topic's messages. */
  readonly channel: (onMessage: (message: unknown) => void) => unknown
  readonly now: () => number
  readonly randomBytes: (length: number) => Uint8Array
  /** The timers of the link; without it those of the window. */
  readonly after?: After
}

const TAURI: Transport = {
  invoke: (command, args) => invoke(command, args),
  channel: (onMessage) => new Channel(onMessage),
  now: () => Date.now(),
  randomBytes: (length) => crypto.getRandomValues(new Uint8Array(length)),
}

type Failure =
  | { readonly kind: 'refused'; readonly refusal: Refusal }
  /**
   * `startFailed`: the host rejected the call with the reason of its failed start.
   * `fromShell`: the call was rejected with a plain text, as Tauri's own rejections are.
   */
  | { readonly kind: 'bridge_error'; readonly message: string; readonly startFailed?: string; readonly fromShell?: true }
export type Answer<T> = { readonly kind: 'answer'; readonly data: T } | Failure
export type TopicEvent<S, D> =
  | { readonly kind: 'snapshot'; readonly data: S }
  | { readonly kind: 'delta'; readonly data: D }
  /** The data the listener holds is not current until the next snapshot. */
  | { readonly kind: 'stale' }
  | Failure

/**
 * A schema of exactly `T`: one that reads less or more than `T` does not compile. The keys are
 * compared by themselves, because a type without an optional key still takes the one that has it.
 */
type Exact<T, S extends z.ZodType<T>> = S & ([T] extends [z.output<S>] ? ([keyof T] extends [keyof z.output<S>] ? unknown : never) : never)

/**
 * Binds a schema to its generated type, so that the compiler fails when the two differ either way.
 * Write objects with `z.strictObject`: an unknown field is a malformed answer.
 */
export const contractSchema = <T>() => <S extends z.ZodType<T>>(schema: Exact<T, S>): S => schema

export const REFUSAL = contractSchema<Refusal>()(z.strictObject({
  reason_code: z.string(),
  message: z.string(),
  evidence: z.record(z.string(), z.unknown()),
}))
export const ACCEPTED = contractSchema<Accepted>()(z.strictObject({ command_id: z.string() }))
/** What a transport call answers when it succeeds. */
const DONE = z.union([z.null(), z.undefined()]).transform(() => null)
// `data` is checked afterwards against the schema that its `kind` names.
const EVENT = contractSchema<EventEnvelope<unknown>>()(z.strictObject({
  v: z.number().refine((v): boolean => v === 1, 'unknown envelope version'),
  topic: z.string(),
  kind: z.enum(['snapshot', 'delta']),
  seq: z.int().nonnegative(),
  ts_ns: z.number(), // larger than a safe integer, so `z.int()` would refuse it (19 §1)
  data: z.unknown(),
}))
// No message of a topic, though it comes on the channel of one (19 §5).
const HEARTBEAT = contractSchema<Heartbeat>()(z.strictObject({
  v: z.number().refine((v): boolean => v === 1, 'unknown envelope version'),
  kind: z.literal('heartbeat'),
  ts_ns: z.number(),
}))

type Locked = (message: string) => void
const lockedReaders = new Set<Locked>()
/**
 * Told the engine's words whenever any call is refused because no session is open: a page where
 * nobody clicks does not learn by itself that its session has ended (21 §5). Returns the function
 * that stops it.
 */
export function onLocked(told: Locked): () => void {
  lockedReaders.add(told)
  return () => { lockedReaders.delete(told) }
}

const bridgeError = (message: string): Failure => ({ kind: 'bridge_error', message })
/** What the host rejects every call with once its start has failed. */
const START_FAILURE = contractSchema<StartFailure>()(z.strictObject({ start_failed: z.string() }))

/** The bridge error of a rejected call, with what the form of the rejection says. */
function rejected(name: keyof typeof CALL, rejection: unknown): Failure {
  const message = `The call ${name} failed: ${described(rejection)}`
  const host = START_FAILURE.safeParse(rejection)
  if (host.success) return { kind: 'bridge_error', message, startFailed: host.data.start_failed }
  return typeof rejection === 'string' ? { kind: 'bridge_error', message, fromShell: true } : bridgeError(message)
}
const mismatch = (what: string, error: z.ZodError) => bridgeError(`${what} does not match the contract: ${z.prettifyError(error)}`)

/** The text of a rejection. It never throws: a circular value or a BigInt cannot be written as JSON. */
function described(rejection: unknown): string {
  try {
    return rejection instanceof Error ? rejection.message : JSON.stringify(rejection)
  } catch {
    return 'a value that cannot be written as text'
  }
}

/** One call, ending in the typed answer, a refusal or a bridge error. */
async function call<T>(transport: Transport, name: keyof typeof CALL, args: Record<string, unknown>, schema: z.ZodType<T>): Promise<Answer<T>> {
  let reply: unknown
  let failed = false
  try {
    reply = await transport.invoke(CALL[name], args)
  } catch (error) {
    reply = error
    failed = true
  }
  // There is no second error channel (19 §1): a refusal is one however the transport hands it over.
  const refusal = REFUSAL.safeParse(reply)
  if (refusal.success) {
    if (refusal.data.reason_code === 'NOT_LOGGED_IN') lockedReaders.forEach((told) => { told(refusal.data.message) })
    return { kind: 'refused', refusal: refusal.data }
  }
  if (failed) return rejected(name, reply)
  const answer = schema.safeParse(reply)
  return answer.success ? { kind: 'answer', data: answer.data } : mismatch(`The answer to ${name}`, answer.error)
}

const hex = (bytes: Uint8Array) => Array.from(bytes, (byte) => byte.toString(16).padStart(2, '0')).join('')

/** A version-7 UUID (05 §1): 48 bits of Unix milliseconds, then random bits. */
function commandId(transport: Transport): string {
  const time = transport.now().toString(16).padStart(12, '0')
  const random = hex(transport.randomBytes(10))
  const variant = ((Number.parseInt(random.charAt(3), 16) & 0x3) | 0x8).toString(16)
  return `${time.slice(0, 8)}-${time.slice(8)}-7${random.slice(0, 3)}-${variant}${random.slice(4, 7)}-${random.slice(7, 19)}`
}

/** One user action: its id, key and body are fixed here, and `send` only ever repeats them. */
function action<T>(transport: Transport, name: keyof Commands, body: CommandBody, schema: z.ZodType<T>) {
  const envelope: CommandEnvelope<CommandBody> = { command_id: commandId(transport), idempotency_key: hex(transport.randomBytes(32)), body }
  const written = JSON.stringify(envelope) // a later change to the caller's object changes nothing
  return { send: () => call(transport, name, { request: JSON.parse(written) as unknown }, schema) }
}

interface TopicSchemas<S, D> { readonly snapshot: z.ZodType<S>; readonly delta: z.ZodType<D> }
type Message<S, D> = { seq: number } & ({ kind: 'snapshot'; data: S } | { kind: 'delta'; data: D })

function readMessage<S, D>(topic: Topic, schemas: TopicSchemas<S, D>, message: unknown): Message<S, D> | Failure {
  const what = `A message on the topic ${topic}`
  const envelope = EVENT.safeParse(message)
  if (!envelope.success) return mismatch(what, envelope.error)
  const { kind, seq, data } = envelope.data
  if (envelope.data.topic !== topic) return bridgeError(`${what} names the topic ${envelope.data.topic}`)
  if (kind === 'snapshot') {
    const read = schemas.snapshot.safeParse(data)
    return read.success ? { kind, seq, data: read.data } : mismatch(what, read.error)
  }
  const read = schemas.delta.safeParse(data)
  return read.success ? { kind, seq, data: read.data } : mismatch(what, read.error)
}

// One link for each transport, so one for the page, however many bridges it makes.
const links = new WeakMap<Transport, ReturnType<typeof createLink>>()
function linkOf(transport: Transport) {
  let link = links.get(transport)
  if (link === undefined) {
    link = createLink(transport.after ?? after, async () => {
      const request: TopicCall = { op: 'heartbeat' }
      const answer = await call(transport, request.op, { request }, DONE)
      return answer.kind === 'refused' && answer.refusal.reason_code === 'NOT_LOGGED_IN'
    })
    links.set(transport, link)
  }
  return link
}

/**
 * Follows one topic. The first message must be a snapshot and each delta must have the last `seq`
 * plus one. Anything else (a gap, a repeat, a lower `seq`, a malformed message) asks for one
 * resync, and deltas are dropped until the next snapshot starts the count again. A topic that was
 * in step and leaves it at a delta says `stale` once; a malformed message is a bridge error. If the
 * snapshot that answers a resync is itself malformed, the error is shown and no second resync is
 * sent, so that the two sides cannot loop. A stale link takes the topic out of step too (`link.ts`).
 */
function subscribe<S, D>(transport: Transport, topic: Topic, schemas: TopicSchemas<S, D>, listener: (event: TopicEvent<S, D>) => void) {
  let next: number | null = null // null: waiting for a snapshot
  let resyncAsked = false
  let stopped = false
  const link = linkOf(transport)
  const send = async (request: TopicCall, more: Record<string, unknown> = {}) => {
    const answer = await call(transport, request.op, { request, ...more }, DONE)
    if (answer.kind !== 'answer' && !stopped) listener(answer)
    return answer
  }
  const resync = async () => {
    next = null
    if (resyncAsked) return
    resyncAsked = true
    const answer = await send({ op: 'resync', topic })
    if (answer.kind !== 'answer') resyncAsked = false // it did not happen: ask again next time
  }
  const followed = link.follow({
    drop: () => {
      if (next === null) return false
      next = null
      listener({ kind: 'stale' })
      return true
    },
    ask: () => { if (next === null) void resync() },
  })
  const receive = (message: unknown) => {
    // Before the check: the engine lives, also when the topic of this channel has just been left.
    if (HEARTBEAT.safeParse(message).success) {
      link.heard()
      return
    }
    if (stopped) return
    const read = readMessage(topic, schemas, message)
    if (read.kind === 'bridge_error' || read.kind === 'refused') {
      listener(read)
      void resync()
    } else if (read.kind === 'delta' && read.seq !== next) {
      const wasInStep = next !== null
      void resync()
      if (wasInStep) listener({ kind: 'stale' })
    } else {
      next = read.seq + 1
      resyncAsked = false
      if (read.kind === 'snapshot') followed.snapshot()
      listener(read.kind === 'snapshot' ? { kind: read.kind, data: read.data } : { kind: read.kind, data: read.data })
    }
  }
  void send({ op: 'subscribe', topics: [topic] }, { channel: transport.channel(receive) }).then((answer) => {
    if (answer.kind === 'refused') followed.leave() // there is no subscription
  })
  return () => {
    stopped = true
    followed.leave()
    return send({ op: 'unsubscribe', topics: [topic] })
  }
}

export function createBridge(transport: Transport = TAURI) {
  return {
    query: <K extends keyof Queries, S extends z.ZodType<Queries[K]['answer']>>(
      name: K, request: Queries[K]['request'], schema: Exact<Queries[K]['answer'], S>,
    ) => call<Queries[K]['answer']>(transport, name, { request }, schema),
    /** Call once per user action. Sending the returned action again is a resend of that action. */
    command: <K extends keyof Commands, S extends z.ZodType<Commands[K]['answer']>>(
      name: K, body: Commands[K]['body'], schema: Exact<Commands[K]['answer'], S>,
    ) => action<Commands[K]['answer']>(transport, name, body, schema),
    /** Returns the function that unsubscribes. One subscription per topic at a time. */
    subscribe: <K extends keyof Topics, S extends z.ZodType<Topics[K]['snapshot']>, D extends z.ZodType<Topics[K]['delta']>>(
      topic: K,
      schemas: { readonly snapshot: Exact<Topics[K]['snapshot'], S>; readonly delta: Exact<Topics[K]['delta'], D> },
      listener: (event: TopicEvent<Topics[K]['snapshot'], Topics[K]['delta']>) => void,
    ) => subscribe<Topics[K]['snapshot'], Topics[K]['delta']>(transport, topic, schemas, listener),
    /** Whether the engine has been silent for too long; the banner of REQ-UI-007 shows it. */
    linkStale: () => linkOf(transport).stale(),
  }
}

/** Whether the page runs inside the app; in a browser there is no bridge to call. */
export const insideApp = (): boolean => isTauri()
