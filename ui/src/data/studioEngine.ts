// What the Rust engine serves of the Scanner and Strategy Studio (19 §4), inside the app only: the
// list, one definition, what an archive affects, the catalogue, the lifecycle commands, the steps of
// a draft and the topic `studio`.
// Answers are passed on as the engine sent them; whether something may run is never decided here.
import { z } from 'zod'
import type {
  Accepted, AppliedVersion, ArchiveImpact, DefinitionBody, DefinitionDetail, DefinitionProblem, DefinitionRow,
  Definitions, RuleGate, StudioCatalogue, StudioChange, StudioCreate, StudioCreated, StudioPreviewed,
  StudioSaveDraft, StudioTemplate, StudioTemplates,
} from '@/contract/types'
import { ACCEPTED, contractSchema, createBridge, insideApp, type Answer, type TopicEvent, type Transport } from './bridge'
import { CATALOGUE, group, PREVIEWED } from './studioBuild'

const text = z.string()
const word = text.nullable()
const count = z.number().int().nonnegative()
const whole = z.number().int()
const kind = z.enum(['SCANNER', 'STRATEGY'])
const state = z.enum(['DRAFT', 'ACTIVE', 'PAUSED', 'ARCHIVED'])
const side = z.enum(['CALL', 'PUT'])

const problem = contractSchema<DefinitionProblem>()(z.strictObject({ reason_code: text, message: text }))
const rowFields = {
  id: text, kind, name: text, state, version: count, draft_version: count.nullable(), live_approved: z.boolean().nullable(),
  open_trades: count.nullable(), sentence: text, problem: problem.nullable(),
}
const row = contractSchema<DefinitionRow>()(z.strictObject(rowFields))
export const DEFINITIONS = contractSchema<Definitions>()(z.strictObject({ definitions: z.array(row) }))

// The bodies are what the builder opens and sends back.
const gate = contractSchema<RuleGate>()(z.strictObject({ preset: z.enum(['OFF', 'STANDARD', 'STRICT', 'CUSTOM']), condition: group.nullable() }))
const scannerFields = {
  kind: z.literal('SCANNER'), name: text, catalogue_version: count, instrument: word, direction: side.nullable(),
  cooldown_seconds: whole.nullable(), price_min: word, price_max: word, delta_min: word, delta_max: word, condition: group.nullable(),
}
const strategyFields = {
  kind: z.literal('STRATEGY'), name: text, catalogue_version: count, scanner_ids: z.array(text),
  direction: z.enum(['CALL', 'PUT', 'BOTH']).nullable(), instrument: word, target_delta: word,
  strike_from_signal: z.boolean().nullable(), shield: z.enum(['RAPID', 'DAY']).nullable(), target_pct: word,
  target_pct_by_instrument: z.record(text, text), target_pct_by_vix: z.record(text, text),
  wealth_plan: z.enum(['WM231K', 'WM232K', 'WM235K', 'WM2310K', 'WM2320K']).nullable(), per_trade_risk_pct: word,
  time_zone: word, trade_windows: z.array(text), cooldown_minutes: whole.nullable(), max_concurrent: whole.nullable(),
  only_if: z.strictObject({ call: gate.nullable(), put: gate.nullable() }).nullable(), confirm: gate.nullable(),
  vog: z.strictObject({
    bypass: z.boolean().nullable(), min_bars: whole.nullable(), max_last_bar_age_min: whole.nullable(),
    fresh_bars: whole.nullable(), no_go_cooldown_s: whole.nullable(),
  }),
  entry_price_basis: z.enum(['BID', 'MID', 'ASK']).nullable(), entry_discount_pct: word, order_timeout_s: whole.nullable(),
  hold_to_cash_settlement: z.boolean().nullable(),
}
const body = contractSchema<DefinitionBody>()(z.discriminatedUnion('kind', [z.strictObject(scannerFields), z.strictObject(strategyFields)]))

const version = contractSchema<AppliedVersion>()(z.strictObject({
  version: count, cause: z.enum(['OWNER_EDIT', 'ROLLBACK', 'RESTORE', 'IMPORT', 'TEMPLATE']), applied: text,
  live_approved: z.boolean().nullable(), body: body.nullable(), problem: problem.nullable(),
}))
const detail = contractSchema<DefinitionDetail>()(z.strictObject({
  ...rowFields, body: body.nullable(), versions: z.array(version),
  history: z.array(z.strictObject({ at: text, event: z.enum(['CREATED', 'APPLIED', 'PAUSED', 'RESUMED', 'ARCHIVED', 'RESTORED']) })),
}))
const impact = contractSchema<ArchiveImpact>()(z.strictObject({
  id: text, kind, state, version: count,
  referenced_by: z.array(z.strictObject({ id: text, name: text, state, in_force_version: count })),
  alert_routes: z.array(text),
  open: z.strictObject({ open_trades: count, working_orders: count }),
  history_kept: z.strictObject({ decisions: count, trades: count, versions: count }),
}))
const template = contractSchema<StudioTemplate>()(z.strictObject({ template: text, kind, name: text, reads: z.array(text), listens_to: z.array(text), definition: word }))
const templates = contractSchema<StudioTemplates>()(z.strictObject({ templates: z.array(template) }))
const created = contractSchema<StudioCreated>()(z.strictObject({ id: text, command_id: text }))

const told = { id: text, kind, name: text, version: count }
const standing = { draft_version: count.nullable(), live_approved: z.boolean().nullable(), open_trades: count.nullable(), reason_code: word }
export const STUDIO_CHANGE = contractSchema<StudioChange>()(z.discriminatedUnion('state', [
  z.strictObject({ ...told, ...standing, state: z.literal('DRAFT') }),
  z.strictObject({ ...told, ...standing, state: z.literal('ACTIVE') }),
  z.strictObject({ ...told, ...standing, state: z.literal('PAUSED') }),
  z.strictObject({ ...told, ...standing, state: z.literal('ARCHIVED') }),
  z.strictObject({ ...told, ...standing, state: z.literal('RENAMED') }),
  z.strictObject({ ...told, state: z.literal('APPLIED'), config_version: count, live_approved: z.boolean().nullable() }),
  z.strictObject({
    ...told, state: z.literal('VALIDATED'), draft_version: count, warmup_bars: z.record(text, count),
    slot_use: z.strictObject({ current: count, adds: count, limit: count }).nullable(), draft_hash: text,
  }),
  z.strictObject({ ...told, state: z.literal('REJECTED'), reason_code: text, evidence: z.record(text, z.unknown()) }),
]))

export interface StudioEngine {
  readonly list: () => Promise<Answer<Definitions>>
  readonly detail: (id: string) => Promise<Answer<DefinitionDetail>>
  readonly templates: () => Promise<Answer<StudioTemplates>>
  readonly catalogue: () => Promise<Answer<StudioCatalogue>>
  readonly impact: (id: string) => Promise<Answer<ArchiveImpact>>
  readonly create: (body: StudioCreate) => Promise<Answer<StudioCreated>>
  readonly duplicate: (id: string) => Promise<Answer<StudioCreated>>
  readonly rename: (id: string, name: string) => Promise<Answer<Accepted>>
  readonly pause: (id: string, version: number) => Promise<Answer<Accepted>>
  readonly resume: (id: string, version: number) => Promise<Answer<Accepted>>
  readonly archive: (id: string) => Promise<Answer<Accepted>>
  readonly saveDraft: (draft: StudioSaveDraft) => Promise<Answer<Accepted>>
  readonly validate: (id: string, draftVersion: number) => Promise<Answer<Accepted>>
  /** Replays the saved draft over stored sessions, read-only, and answers with what it would have done. */
  readonly preview: (id: string) => Promise<Answer<StudioPreviewed>>
  readonly apply: (id: string, draftHash: string, baseVersion: number | null) => Promise<Answer<Accepted>>
  /** The password goes with this one call and is kept nowhere. */
  readonly restore: (id: string, password: string) => Promise<Answer<Accepted>>
  /** Returns the function that unsubscribes. */
  readonly watch: (listener: (event: TopicEvent<Definitions, StudioChange>) => void) => () => Promise<unknown>
}

/** The engine's Studio, or null in a browser, where there is no engine. */
export function studioEngine(inside: () => boolean = insideApp, transport?: Transport): StudioEngine | null {
  if (!inside()) return null
  const bridge = createBridge(transport)
  return {
    list: () => bridge.query('studio.definitions', { kind: null, state: null }, DEFINITIONS),
    detail: (id) => bridge.query('studio.definition', { id }, detail),
    templates: () => bridge.query('studio.templates', {}, templates),
    catalogue: () => bridge.query('studio.catalogue', {}, CATALOGUE),
    impact: (id) => bridge.query('studio.archive_impact', { id }, impact),
    create: (what) => bridge.command('studio.create', what, created).send(),
    duplicate: (id) => bridge.command('studio.duplicate', { id }, created).send(),
    rename: (id, name) => bridge.command('studio.rename', { id, name }, ACCEPTED).send(),
    pause: (id, at) => bridge.command('studio.pause', { id, version: at }, ACCEPTED).send(),
    resume: (id, at) => bridge.command('studio.resume', { id, version: at }, ACCEPTED).send(),
    archive: (id) => bridge.command('studio.archive', { id }, ACCEPTED).send(),
    saveDraft: (draft) => bridge.command('studio.save_draft', draft, ACCEPTED).send(),
    validate: (id, draftVersion) => bridge.command('studio.validate', { id, draft_version: draftVersion }, ACCEPTED).send(),
    preview: (id) => bridge.command('studio.preview', { id }, PREVIEWED).send(),
    apply: (id, draftHash, baseVersion) => bridge.command('studio.apply', { id, draft_hash: draftHash, base_version: baseVersion }, ACCEPTED).send(),
    restore: (id, password) => bridge.command('studio.restore', { id, reauth: { password } }, ACCEPTED).send(),
    watch: (listener) => bridge.subscribe('studio', { snapshot: DEFINITIONS, delta: STUDIO_CHANGE }, listener),
  }
}
