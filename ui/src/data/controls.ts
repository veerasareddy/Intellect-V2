// What the top bar reads from the engine and asks of it (19 §4): the topics `mode`, `safety`,
// `positions` and `system`, the kill switch, Dry Run, Resume, and the planned stop. Inside the app only. Answers are passed
// on as the engine sent them, and nothing here changes what the topics say.
import { z } from 'zod'
import type { Halt, Mode, Positions, Safety, SafetyBlock } from '@/contract/types'
import { ACCEPTED, contractSchema, createBridge, insideApp, type Transport } from './bridge'
import type { Planned } from './controlCalls'
import { MODE, modeCopy } from './mode'
import { positionsCopy } from './positionsEngine'
import { STOP_LIST } from './stop'
import { topicCopies, type TopicCopy } from './topics'

const why = { reason_code: z.string(), message: z.string() }
const plan = z.strictObject({ wealth_plan: z.enum(['WM231K', 'WM232K', 'WM235K', 'WM2310K', 'WM2320K']), environment: MODE.shape.environment })
/** These fields with the scope they hold for (16 §7), as a block and an invariant name it. */
export const scoped = <F extends z.ZodRawShape>(fields: F) => z.discriminatedUnion('scope', [
  z.strictObject({ scope: z.literal('PLATFORM'), ...fields }),
  z.strictObject({ scope: z.literal('VENUE'), key: z.enum(['ibkr', 'tastytrade', 'sim']), ...fields }),
  z.strictObject({ scope: z.enum(['ACCOUNT', 'INSTRUMENT', 'EXPOSURE', 'STRATEGY']), key: z.string(), ...fields }),
  z.strictObject({ scope: z.literal('PLAN'), key: plan, ...fields }),
])
const block: z.ZodType<SafetyBlock> = scoped(why)
const cause = z.enum(['journal_append_failures', 'database_integrity', 'engine_heartbeat_age', 'ledger_unbalanced_entries'])
const halt: z.ZodType<Halt> = z.strictObject({
  cause, since_ts_ns: z.number(), since: z.string(), conditions: z.array(z.strictObject({ invariant: cause, healthy: z.boolean() })),
})
const safety = contractSchema<Safety>()(z.strictObject({
  state: z.enum(['NORMAL', 'DEGRADED', 'HALTED']), blocks: z.array(block), halt: halt.nullable(),
}))

// Of the system topic only the planned stop, and the list that the owner is asked about.
const planned = contractSchema<Planned>()(z.object({
  platform_mode: z.enum(['BOOTING', 'REPLAYING', 'RECONCILING', 'READY', 'EXIT_ONLY', 'HALTED', 'SHUTTING_DOWN']),
  stop: z.object({ restarts: z.boolean(), asked: STOP_LIST.nullable() }).nullable(),
}))

/** What is open at a broker. What a Dry Run holds is no exposure, and no broker protects it. */
export interface Open {
  readonly positions: number
  readonly orders: number
  /** Sales that no trade has been named for. */
  readonly unmatched: number
}

// Of the positions the bar reads only the engine's own counts: what is open (25 §10).
const openOf = ({ totals, unassigned }: Positions): Open => ({
  positions: totals.real.positions,
  orders: totals.real.working_orders,
  unmatched: unassigned.length,
})

export type { Planned }

/** The counts of the shared copy of `positions`, as a copy of its own. */
function openCopy(positions: TopicCopy<Positions>): TopicCopy<Open> {
  let of: unknown = null
  let seen: ReturnType<TopicCopy<Open>['get']> | null = null
  return {
    get: () => {
      const held = positions.get()
      if (held !== of || seen === null) {
        of = held
        seen = { ...held, data: held.data === null ? null : openOf(held.data) }
      }
      return seen
    },
    subscribe: positions.subscribe,
    retry: positions.retry,
  }
}

/** The engine's side of the top bar, or null in a browser, where there is no engine. */
export function controlEngine(inside: () => boolean = insideApp, transport?: Transport) {
  if (!inside()) return null
  const bridge = createBridge(transport)
  const safeties = topicCopies<Safety, Safety>(
    (_key, listener) => bridge.subscribe('safety', { snapshot: safety, delta: safety }, listener),
    (_held, change) => change,
  )()
  // The page of positions reads the same copy; a second subscription would end the first.
  const open = openCopy(positionsCopy(transport))
  const system = topicCopies<Planned, Planned>(
    (_key, listener) => bridge.subscribe('system', { snapshot: planned, delta: planned }, listener),
    (_held, change) => change,
  )()
  // `confirm` is sent only after the engine asked for it.
  const asked = (confirm: boolean) => (confirm ? { confirm } : {})
  const stopBody = (token: string | null) => (token === null ? {} : { token })
  return {
    mode: modeCopy(transport),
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
    // After 30 s the owner is asked: "Quit anyway" with the token of the list that was shown, or "Keep running".
    quitAnyway: (token: string) => bridge.command('system.answer_stop', { answer: 'QUIT_ANYWAY', token }, ACCEPTED).send(),
    keepRunning: () => bridge.command('system.answer_stop', { answer: 'KEEP_RUNNING' }, ACCEPTED).send(),
  }
}

export type ControlEngine = NonNullable<ReturnType<typeof controlEngine>>
