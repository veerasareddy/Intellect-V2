// What the top bar reads from the engine and asks of it (19 §4): the topics `mode` and `safety`,
// the kill switch, Dry Run, Resume, and the planned stop. Inside the app only. Answers are passed
// on as the engine sent them, and nothing here changes what the topics say.
import { z } from 'zod'
import type { Halt, Mode, Safety, SafetyBlock } from '@/contract/types'
import { ACCEPTED, contractSchema, createBridge, insideApp, type Transport } from './bridge'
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

// Of the positions only which trades hold something: the bar asks whether anything is open (25 §10).
const trade = z.object({ trade_id: z.string() })
const held = contractSchema<{ positions: { trade_id: string }[] }>()(z.object({ positions: z.array(trade) }))
const heldChange = contractSchema<{ upsert: { trade_id: string }[]; remove: string[] }>()(
  z.object({ upsert: z.array(trade), remove: z.array(z.string()) }),
)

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
  const exposed = topicCopies<readonly string[], { upsert: { trade_id: string }[]; remove: string[] }>(
    (_key, listener) => bridge.subscribe('positions', { snapshot: held, delta: heldChange }, (event) => {
      listener(event.kind === 'snapshot' ? { ...event, data: event.data.positions.map((one) => one.trade_id) } : event)
    }),
    (ids, change) => [...new Set([...ids, ...change.upsert.map((one) => one.trade_id)])].filter((id) => !change.remove.includes(id)),
  )()
  // `confirm` is sent only after the engine asked for it.
  const asked = (confirm: boolean) => (confirm ? { confirm } : {})
  const stopBody = (token: string | null) => (token === null ? {} : { token })
  return {
    mode: modes,
    safety: safeties,
    /** The trades that hold something. */
    exposed,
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
