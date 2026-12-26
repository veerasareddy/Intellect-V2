// What the Rust engine serves of the Config page (19 §4), inside the app only: the section of
// `backups.keep`, saving and applying a draft, and the topic `config`. Answers are passed on as the
// engine sent them; nothing is decided here.
import { z } from 'zod'
import type { Accepted, ConfigDraftSaved, ConfigInForceItem, ConfigOutcome, ConfigSection, ConfigSnapshot, ConfigWaitingItem } from '@/contract/types'
import { ACCEPTED, contractSchema, createBridge, insideApp, type Answer, type TopicEvent, type Transport } from './bridge'

/** The one setting the engine holds in M0, and the heading of its section in 18. */
export const KEEP_ID = 'backups.keep'
const SECTION_NAME = 'Updates & Backups'

/** What the value stands for, only the type of its setting says. */
const settingValue = z.union([z.boolean(), z.number(), z.string(), z.array(z.string()), z.null()])
const waiting = contractSchema<ConfigWaitingItem>()(z.strictObject({ field: z.string(), in_force: settingValue, value: settingValue, version: z.number(), waits_for: z.enum(['NEXT_FLAT', 'RESTART']) }))
const inForce = contractSchema<ConfigInForceItem>()(z.strictObject({ field: z.string(), value: settingValue, version: z.number() }))
const section = contractSchema<ConfigSection>()(z.strictObject({ version: z.number(), values: z.record(z.string(), settingValue), waiting: z.array(waiting) }))
const saved = contractSchema<ConfigDraftSaved>()(z.strictObject({ draft_hash: z.string(), command_id: z.string() }))
const snapshot = contractSchema<ConfigSnapshot>()(z.strictObject({ version: z.number(), waiting: z.array(waiting) }))
const outcome = contractSchema<ConfigOutcome>()(z.discriminatedUnion('state', [
  // `applied_ts_ns` is larger than a safe integer, so it is not checked as one (19 §1).
  z.strictObject({ state: z.literal('APPLIED'), command_id: z.string().nullable(), version: z.number(), applied_ts_ns: z.number(), waiting: z.array(waiting) }),
  z.strictObject({ state: z.literal('REJECTED'), command_id: z.string().nullable(), reason_code: z.string(), evidence: z.record(z.string(), z.unknown()) }),
  z.strictObject({ state: z.literal('IN_FORCE'), fields: z.array(inForce) }),
]))

export interface ConfigEngine {
  readonly read: () => Promise<Answer<ConfigSection>>
  readonly saveDraft: (keep: number) => Promise<Answer<ConfigDraftSaved>>
  readonly apply: (draftHash: string) => Promise<Answer<Accepted>>
  /** Returns the function that unsubscribes. */
  readonly watch: (listener: (event: TopicEvent<ConfigSnapshot, ConfigOutcome>) => void) => () => Promise<unknown>
}

/** The engine's side of the page, or null in a browser, where there is no engine. */
export function configEngine(inside: () => boolean = insideApp, transport?: Transport): ConfigEngine | null {
  if (!inside()) return null
  const bridge = createBridge(transport)
  return {
    read: () => bridge.query('config.section', { section: SECTION_NAME }, section),
    saveDraft: (keep) => bridge.command('config.save_draft', { values: { [KEEP_ID]: keep } }, saved).send(),
    // `backups.keep` raises no risk limit, so no password goes with it (19 §4).
    apply: (draftHash) => bridge.command('config.apply', { draft_hash: draftHash, reauth: null }, ACCEPTED).send(),
    watch: (listener) => bridge.subscribe('config', { snapshot, delta: outcome }, listener),
  }
}
