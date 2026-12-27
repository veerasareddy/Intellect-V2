// What the top bar reads from the engine and asks of it (19 §4): the topics `mode`, `safety`,
// `positions` and `system`, the kill switch, Dry Run, Resume, and the planned stop. Inside the app only. Answers are passed
// on as the engine sent them, and nothing here changes what the topics say.
import { z } from 'zod'
import type { Halt, Mode, Safety, SafetyBlock } from '@/contract/types'
import { ACCEPTED, contractSchema, createBridge, insideApp, type Held, type Planned, type Transport } from './bridge'
import { topicCopies } from './topics'

const environment = z.enum(['paper', 'live'])
const perEnvironment = <T extends z.ZodType>(value: T) => z.strictObject({ paper: value, live: value })
const mode = contractSchema<Mode>()(z.strictObject({
  environment, dry_run: perEnvironment(z.boolean()), manual_route: perEnvironment(z.enum(['ACCOUNT', 'SIM'])), kill_switch: z.boolean(),
}))

const why = { reason_code: z.string(), message: z.string() }
const plan = z.strictObject({ wealth_plan: z.enum(['WM231K', 'WM232K', 'WM235K', 'WM2310K', 'WM2320K']), environment })
const block: z.ZodType<SafetyBlock> = z.discriminatedUnion('scope', [
  z.strictObject({ scope: z.literal('PLATFORM'), ...why }),
  z.strictObject({ scope: z.literal('VENUE'), key: z.enum(['ibkr', 'tastytrade', 'sim']), ...why }),
  z.strictObject({ scope: z.enum(['ACCOUNT', 'INSTRUMENT', 'EXPOSURE', 'STRATEGY']), key: z.string(), ...why }),
  z.strictObject({ scope: z.literal('PLAN'), key: plan, ...why }),
])
const cause = z.enum(['journal_append_failures', 'database_integrity', 'engine_heartbeat_age', 'ledger_unbalanced_entries'])
const halt: z.ZodType<Halt> = z.strictObject({
  cause, since_ts_ns: z.number(), since: z.string(), conditions: z.array(z.strictObject({ invariant: cause, healthy: z.boolean() })),
})
const safety = contractSchema<Safety>()(z.strictObject({
  state: z.enum(['NORMAL', 'DEGRADED', 'HALTED']), blocks: z.array(block), halt: halt.nullable(),
}))

// Of the positions only the engine's own counts: the bar asks what is open (25 §10). A snapshot
// and a change both carry them whole.
const counts = z.object({ positions: z.number(), working_orders: z.number() })
const held = contractSchema<Held>()(z.object({
  totals: z.object({ real: counts, dry_run: counts }), unassigned: z.array(z.object({ exec_key: z.string() })),
}))
// Of the system topic only whether a planned stop runs.
const planned = contractSchema<Planned>()(z.object({
  platform_mode: z.enum(['BOOTING', 'REPLAYING', 'RECONCILING', 'READY', 'EXIT_ONLY', 'HALTED', 'SHUTTING_DOWN']),
  stop: z.object({ restarts: z.boolean() }).nullable(),
}))

/** What is open, in all books together. */
export interface Open {
  readonly positions: number
  readonly orders: number
  /** Sales that no trade has been named for. */
  readonly unmatched: number
}

const openOf = ({ totals, unassigned }: Held): Open => ({
  positions: totals.real.positions + totals.dry_run.positions,
  orders: totals.real.working_orders + totals.dry_run.working_orders,
  unmatched: unassigned.length,
})

export type { Planned }

/** The engine's side of the top bar, or null in a browser, where there is no engine. */
export function controlEngine(inside: () => boolean = insideApp, transport?: Transport) {
  if (!inside()) return null
  const bridge = createBridge(transport)
  const modes = topicCopies<Mode, Mode>(
    (_key, listener) => bridge.subscribe('mode', { snapshot: mode, delta: mode }, listener),
    (_held, change) => change,
  )()
  const safeties = topicCopies<Safety, Safety>(
    (_key, listener) => bridge.subscribe('safety', { snapshot: safety, delta: safety }, listener),
    (_held, change) => change,
  )()
  const open = topicCopies<Open, Open>(
    (_key, listener) => bridge.subscribe('positions', { snapshot: held, delta: held }, (event) => {
      listener(event.kind === 'snapshot' || event.kind === 'delta' ? { ...event, data: openOf(event.data) } : event)
    }),
    (_held, change) => change,
  )()
  const system = topicCopies<Planned, Planned>(
    (_key, listener) => bridge.subscribe('system', { snapshot: planned, delta: planned }, listener),
    (_held, change) => change,
  )()
  // `confirm` is sent only after the engine asked for it.
  const asked = (confirm: boolean) => (confirm ? { confirm } : {})
  const stopBody = (token: string | null) => (token === null ? {} : { token })
  return {
    mode: modes,
    safety: safeties,
    open,
    system,
    linkStale: () => bridge.linkStale(),
    killSwitch: (engaged: boolean, confirm = false) => bridge.command('mode.set_kill_switch', { engaged, ...asked(confirm) }, ACCEPTED).send(),
    dryRun: (at: Mode['environment'], enabled: boolean, confirm = false) =>
      bridge.command('mode.set_dry_run', { environment: at, enabled, ...asked(confirm) }, ACCEPTED).send(),
    resume: (password: string) => bridge.command('safety.resume', { reauth: { password } }, ACCEPTED).send(),
    // `token`: of the list of what is open that the owner has confirmed (19 §4).
    shutdown: (token: string | null) => bridge.command('system.shutdown', stopBody(token), ACCEPTED).send(),
    restart: (token: string | null) => bridge.command('system.restart', stopBody(token), ACCEPTED).send(),
  }
}

export type ControlEngine = NonNullable<ReturnType<typeof controlEngine>>
