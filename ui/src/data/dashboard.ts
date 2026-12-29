// What the engine says to the Dashboard (19 §4, §5), inside the app only: whether an automated entry
// could be made now and today's figures, the loss counted today, and what Diagnostics shows. Answers
// are passed on as the engine sent them; nothing is worked out here.
import { z } from 'zod'
import type {
  AccountLoss, BookLoss, DashboardSummary, DoctorReport, FeedAge, Health, InvariantReading, Latency, PerBook,
  ReadinessItem, StageLatency, Today,
} from '@/contract/types'
import { contractSchema, createBridge, insideApp, type Answer, type TopicEvent, type Transport } from './bridge'
import { scoped } from './controls'
import { AMOUNT } from './statistics'
import { DEFINITIONS, STUDIO_CHANGE } from './studioEngine'
import { TRADE, TRADES } from './trades'
const text = z.string()
const count = z.number().int().nonnegative()
const venue = z.enum(['ibkr', 'tastytrade', 'sim'])
const shown = z.strictObject({ reason_code: text, message: text }).nullable()
const item = contractSchema<ReadinessItem>()(z.discriminatedUnion('item', [
  z.strictObject({ item: z.literal('ENGINE'), missing: shown }),
  z.strictObject({ item: z.literal('VENUE'), id: venue, missing: shown }),
  z.strictObject({ item: z.enum(['FEED', 'OPTION_HISTORY']), id: text, missing: shown }),
]))
const book = <T extends z.ZodType>(of: T) => z.strictObject({ real: of, dry_run: of })
const today = contractSchema<Today>()(z.strictObject({
  net_pnl: AMOUNT.nullable(), open_positions: count, protected_positions: count, working_orders: count,
}))
const summary = contractSchema<DashboardSummary>()(z.strictObject({ readiness: z.array(item), today: book(today) }))
const accountLoss = contractSchema<AccountLoss>()(z.strictObject({ account: text, loss: AMOUNT.nullable(), limit: AMOUNT.nullable() }))
const bookLoss = contractSchema<BookLoss>()(z.strictObject({
  loss: AMOUNT.nullable(), limit: AMOUNT, used_pct: text.nullable(), accounts: z.array(accountLoss),
}))
const risk = contractSchema<PerBook<BookLoss>>()(book(bookLoss))
const feed = contractSchema<FeedAge>()(z.strictObject({ instrument: text, age_ms: count.nullable() }))
const measured = z.discriminatedUnion('level', [
  z.strictObject({ level: z.enum(['ON_TARGET', 'WARNING', 'CRITICAL']), value: text }),
  z.strictObject({ level: z.literal('NOT_MEASURED') }),
])
const invariant = contractSchema<InvariantReading>()(scoped({
  invariant: text, tier: z.enum(['HALT', 'SCOPE', 'REPORT', 'HEAL']), target: text, warning: text.nullable(), critical: text,
  reading: measured,
}))
const doctor = contractSchema<DoctorReport>()(z.strictObject({
  ran: text,
  checks: z.array(z.strictObject({
    check: z.enum(['CLOCK_DRIFT', 'DISK_FREE', 'SECRET_STORE', 'POWER', 'ENGINE']), result: z.enum(['PASS', 'WARN', 'FAIL']), found: text,
  })),
}))
const health = contractSchema<Health>()(z.strictObject({
  readiness: z.array(item), feeds: z.array(feed), invariants: z.array(invariant), doctor: doctor.nullable(),
}))
const percentiles = z.strictObject({ p50_us: count, p95_us: count, p99_us: count, p999_us: count })
const stage = contractSchema<StageLatency>()(z.strictObject({
  stage: z.enum([
    'feed_rx', 'book_published', 'indicators', 'rules', 'vog', 'proposed', 'sized', 'approved', 'order_built',
    'journal_committed', 'socket_written', 'venue_ack', 'first_fill', 'protect_written', 'protect_ack',
  ]),
  venue: venue.nullable(), samples: count, took: percentiles, queued: percentiles.nullable(),
}))
const latency = contractSchema<Latency>()(z.strictObject({ stages: z.array(stage) }))
/** What the topics of the page tell it: the loss counted today, and that the trades or the Studio changed. */
export interface DashboardHeard {
  readonly risk: (loss: PerBook<BookLoss>) => void
  /** A snapshot or a change has come; the page asks its question again. */
  readonly changed: (topic: 'trades' | 'studio') => void
  /** What is shown may be old, in words; null when a snapshot has put it in step again. */
  readonly lost: (why: string | null) => void
}
export interface DiagnosticsHeard {
  readonly health: (event: TopicEvent<Health, Health>) => void
  readonly latency: (event: TopicEvent<Latency, Latency>) => void
}
export interface DashboardEngine {
  readonly summary: () => Promise<Answer<DashboardSummary>>
  /** Follows `risk`, `trades` and `studio` with one call, and returns the function that unsubscribes. */
  readonly follow: (heard: DashboardHeard) => () => Promise<unknown>
  /** Follows `health` and `latency` with one call while Diagnostics is open. */
  readonly diagnostics: (heard: DiagnosticsHeard) => () => Promise<unknown>
}
const why = (event: Exclude<TopicEvent<unknown, unknown>, { kind: 'snapshot' | 'delta' }>): string =>
  (event.kind === 'stale' ? 'Changes were missed on the way.' : event.kind === 'refused' ? event.refusal.message : event.message)
/** Hands on what came, and says whether the page is in step: a snapshot puts it in step, a failure takes it out. */
const heard = <S, D>({ lost }: DashboardHeard, came: (data: S | D) => void) => (event: TopicEvent<S, D>): void => {
  if (event.kind === 'snapshot' || event.kind === 'delta') {
    if (event.kind === 'snapshot') lost(null)
    came(event.data)
  } else {
    lost(why(event))
  }
}
/** The engine's side of the Dashboard, or null in a browser, where there is no engine. */
export function dashboardEngine(inside: () => boolean = insideApp, transport?: Transport): DashboardEngine | null {
  if (!inside()) return null
  const bridge = createBridge(transport)
  return {
    summary: () => bridge.query('dashboard.summary', {}, summary),
    follow: (told) => bridge.together([
      bridge.following('risk', { snapshot: risk, delta: risk }, heard(told, told.risk)),
      bridge.following('trades', { snapshot: TRADES, delta: TRADE }, heard(told, () => { told.changed('trades') })),
      bridge.following('studio', { snapshot: DEFINITIONS, delta: STUDIO_CHANGE }, heard(told, () => { told.changed('studio') })),
    ]),
    diagnostics: (heard) => bridge.together([
      bridge.following('health', { snapshot: health, delta: health }, heard.health),
      bridge.following('latency', { snapshot: latency, delta: latency }, heard.latency),
    ]),
  }
}
