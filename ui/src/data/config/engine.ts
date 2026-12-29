// What the Rust engine serves of the Config page (19 §4), inside the app only: the manifest, the
// values in force by section, a draft and its check, apply and rollback, the versions, the bundle,
// and the topic `config`. Answers are passed on as the engine sent them; nothing is decided here.
import { z } from 'zod'
import type {
  Accepted, ConfigChecked, ConfigDraftSaved, ConfigField, ConfigInForceItem, ConfigOutcome, ConfigSchema, ConfigSection, ConfigSnapshot,
  ConfigVersion, ConfigVersions, ConfigWaitingItem, SettingValue, SystemStatus,
} from '@/contract/types'
import { ACCEPTED, contractSchema, createBridge, insideApp, type Answer, type TopicEvent, type Transport } from '../bridge'
import { STATUS } from '../owner'
import { powerOf } from './decimal'
/** What the value stands for, only the type of its setting says. */
const settingValue = contractSchema<SettingValue>()(z.union([z.boolean(), z.number(), z.string(), z.array(z.string()), z.null()]))
const text = z.string()
const field = contractSchema<ConfigField>()(z.strictObject({
  id: text, entry: text, items: z.array(text), section: text, label: text, help: text, level: z.enum(['basic', 'advanced']),
  unit: text.nullable(), factor: text.nullable(),
  type: z.enum(['bool', 'int', 'pct', 'px', 'money', 'minutes', 'seconds', 'ms', 'enum', 'time', 'text', 'list']),
  min: settingValue, max: settingValue, default: settingValue, choices: z.array(z.strictObject({ value: text, label: text })), zone: text.nullable(),
  scope: z.enum(['global', 'instrument', 'strategy', 'scanner', 'venue']), activation: z.enum(['HOT', 'NEXT_TRADE', 'NEXT_FLAT', 'RESTART']),
  ui_widget: z.enum(['toggle', 'number', 'percent', 'select', 'time', 'chips', 'table']),
}).refine((one) => one.factor === null || powerOf(one.factor) !== null, 'a factor that is no power of ten'))
const schema = contractSchema<ConfigSchema>()(z.strictObject({ fields: z.array(field), labels: z.record(text, text) }))
const waiting = contractSchema<ConfigWaitingItem>()(z.strictObject({ field: text, in_force: settingValue, value: settingValue, version: z.number(), waits_for: z.enum(['NEXT_FLAT', 'RESTART']) }))
const inForce = contractSchema<ConfigInForceItem>()(z.strictObject({ field: text, value: settingValue, version: z.number() }))
const section = contractSchema<ConfigSection>()(z.strictObject({ version: z.number(), values: z.record(text, settingValue), waiting: z.array(waiting) }))
const saved = contractSchema<ConfigDraftSaved>()(z.strictObject({ draft_hash: text, command_id: text }))
const reauth = z.enum(['RAISES_RISK_LIMIT', 'AUTOMATIC_BUYBACK'])
const checked = contractSchema<ConfigChecked>()(z.strictObject({
  base: z.number(), draft_hash: text.nullable(), valid: z.boolean(), command_id: text, left_out: z.array(text),
  fields: z.array(z.strictObject({ field: text, old: settingValue, new: settingValue, problem: text.nullable(), takes_effect: z.enum(['NOW', 'NEXT_TRADE', 'NEXT_FLAT', 'RESTART']).nullable(), reauth: reauth.nullable() })),
  strategies: z.array(z.strictObject({ id: text, version: z.number(), refused: text.nullable(), reauth: reauth.nullable() })),
}))
const version = contractSchema<ConfigVersion>()(z.strictObject({
  version: z.number(), cause: z.enum(['DEFAULTS', 'OWNER_EDIT', 'ROLLBACK', 'IMPORT', 'UPDATE']),
  // larger than a safe integer, so it is not checked as one (19 §1)
  applied_ts_ns: z.number(), applied: text,
  changes: z.array(z.strictObject({ field: text, old: settingValue, new: settingValue, reason: text.nullable() })),
}))
const versions = contractSchema<ConfigVersions>()(z.strictObject({ versions: z.array(version) }))
const bundle = z.strictObject({ bundle: text })
const snapshot = contractSchema<ConfigSnapshot>()(z.strictObject({ version: z.number(), waiting: z.array(waiting) }))
const outcome = contractSchema<ConfigOutcome>()(z.discriminatedUnion('state', [
  z.strictObject({ state: z.literal('APPLIED'), command_id: text.nullable(), version: z.number(), applied_ts_ns: z.number(), waiting: z.array(waiting) }),
  z.strictObject({ state: z.literal('REJECTED'), command_id: text.nullable(), reason_code: text, evidence: z.record(text, z.unknown()) }),
  z.strictObject({ state: z.literal('IN_FORCE'), fields: z.array(inForce) }),
]))
export type Values = Readonly<Record<string, SettingValue>>
/** The password that a change asks for again, where the check says so. */
type Password = string | null
export interface ConfigEngine {
  readonly status: () => Promise<Answer<SystemStatus>>
  readonly schema: () => Promise<Answer<ConfigSchema>>
  readonly section: (name: string) => Promise<Answer<ConfigSection>>
  readonly saveDraft: (values: Values) => Promise<Answer<ConfigDraftSaved>>
  readonly check: (draftHash: string) => Promise<Answer<ConfigChecked>>
  readonly checkRollback: (version: number, values: Values) => Promise<Answer<ConfigChecked>>
  readonly apply: (draftHash: string, password: Password) => Promise<Answer<Accepted>>
  readonly rollback: (version: number, values: Values, base: number, password: Password) => Promise<Answer<Accepted>>
  readonly versions: () => Promise<Answer<ConfigVersions>>
  readonly export: () => Promise<Answer<{ readonly bundle: string }>>
  readonly import: (bundle: string, values: Values) => Promise<Answer<ConfigDraftSaved>>
  /** Returns the function that unsubscribes. */
  readonly watch: (listener: (event: TopicEvent<ConfigSnapshot, ConfigOutcome>) => void) => () => Promise<unknown>
}
const asked = (password: Password) => (password === null ? null : { password })
/** The engine's side of the page, or null in a browser, where there is no engine. */
export function configEngine(inside: () => boolean = insideApp, transport?: Transport): ConfigEngine | null {
  if (!inside()) return null
  const bridge = createBridge(transport)
  return {
    status: () => bridge.query('system.status', {}, STATUS),
    schema: () => bridge.query('config.schema', {}, schema),
    section: (name) => bridge.query('config.section', { section: name }, section),
    saveDraft: (values) => bridge.command('config.save_draft', { values }, saved).send(),
    check: (draftHash) => bridge.command('config.validate', { draft_hash: draftHash }, checked).send(),
    checkRollback: (to, values) => bridge.command('config.validate', { rollback_to: to, values }, checked).send(),
    apply: (draftHash, password) => bridge.command('config.apply', { draft_hash: draftHash, reauth: asked(password) }, ACCEPTED).send(),
    rollback: (to, values, base, password) => bridge.command('config.rollback', { version: to, values, base, reauth: asked(password) }, ACCEPTED).send(),
    versions: () => bridge.query('config.versions', {}, versions),
    export: () => bridge.query('config.export', {}, bundle),
    import: (text_, values) => bridge.command('config.import', { bundle: text_, values }, saved).send(),
    watch: (listener) => bridge.subscribe('config', { snapshot, delta: outcome }, listener),
  }
}
