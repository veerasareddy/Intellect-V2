// The Scanner and Strategy Studio (19-api: /v1/studio/definitions). The list, one definition, and the lifecycle commands. One schema per answer, checked at this
// boundary; the screen shows what the engine says and never decides whether a definition may run (REQ-STU-016).
import { z } from 'zod'
import { deleteJson, getJson, patchJson, postJson, putJson } from './http'
const kind = z.enum(['SCANNER', 'STRATEGY'])
const state = z.enum(['DRAFT', 'ACTIVE', 'PAUSED', 'RETIRING', 'ARCHIVED', 'PURGED'])
const row = z.object({
  id: z.string(), kind, kind_label: z.string(), name: z.string(), state, origin: z.enum(['USER', 'TEMPLATE', 'IMPORT']), version: z.number().nullable(), sentence: z.string(), has_draft: z.boolean(), updated_at: z.string(),
})
const meter = z.object({ used: z.number(), max: z.number() })
const list = z.object({ definitions: z.array(row), plan_epoch: z.number(), catalogue_version: z.string(), quota: z.object({ scanners: meter, strategies: meter, active_scanners: meter }) })
const issue = z.object({ path: z.array(z.number()), code: z.string(), message: z.string(), section: z.string().optional() })
const check = z.object({ valid: z.boolean(), issues: z.array(issue), conditions: z.number(), depth: z.number(), needs: z.array(z.object({ on: z.string(), frame: z.string(), bars: z.number() })), looks_at_strike: z.boolean(), reads_as: z.string(), draft_hash: z.string() })
const option = z.object({ value: z.string(), label: z.string() })
const param = z.object({ key: z.string(), label: z.string(), kind: z.enum(['int', 'number', 'enum', 'bool']), default: z.union([z.number(), z.string(), z.boolean()]), min: z.number().optional(), max: z.number().optional(), unit: z.string().optional(), options: z.array(option).optional() })
const rule = z.object({ type: z.string(), label: z.string(), category: z.string(), sentence: z.string(), semantics: z.string(), params: z.array(param), sources: z.array(z.enum(['instrument', 'vix', 'strike'])), warmup_base: z.number(), warmup_add: z.array(z.string()) })
/** A condition, or a group of them: ALL are true, ANY is true, or NONE is true (NOT). */
export type ScannerNode = { readonly type: string; readonly on: string; readonly frame: string; readonly params: Readonly<Record<string, number | string | boolean>> } | { readonly op: 'ALL' | 'ANY' | 'NOT'; readonly items: readonly ScannerNode[] }
const node: z.ZodType<ScannerNode> = z.lazy(() => z.union([z.object({ type: z.string(), on: z.string(), frame: z.string(), params: z.record(z.string(), z.union([z.number(), z.string(), z.boolean()])) }), z.object({ op: z.enum(["ALL", "ANY", "NOT"]), items: z.array(node).readonly() })]))
const strike = z.object({ price_min: z.number(), price_max: z.number(), delta_min: z.number(), delta_max: z.number() })
const scannerBody = z.object({ trade: z.string().optional(), direction: z.string().optional(), cooldown_seconds: z.number().optional(), strike: strike.optional(), root: z.object({ op: z.enum(["ALL", "ANY", "NOT"]), items: z.array(node).readonly() }).optional() })
const groupOf = z.object({ op: z.enum(['ALL', 'ANY', 'NOT']), items: z.array(node).readonly() })
const gate = z.object({ preset: z.enum(['OFF', 'STANDARD', 'STRICT', 'CUSTOM']), root: groupOf })
const strategyBody = z.object({
  scanner_ids: z.array(z.string()), direction: z.enum(['CALL', 'PUT', 'BOTH']).optional(), windows: z.array(z.object({ from: z.string(), to: z.string() })), time_zone: z.string(), cooldown_minutes: z.number(), max_concurrent: z.number(),
  only_if: z.object({ CALL: gate.optional(), PUT: gate.optional() }),
  confirm: gate.extend({ min_bars: z.number(), max_last_bar_age_min: z.number(), fresh_bars: z.number(), no_go_cooldown_s: z.number(), bypass_when_short: z.boolean() }),
  buy: z.object({ target_delta: z.number(), price_basis: z.enum(['BID', 'MID', 'ASK']), discount_pct: z.number(), timeout_s: z.number() }),
  protect: z.object({ shield: z.enum(['RAPID', 'DAY']), target_pct: z.number() }),
  size: z.object({ wealth_plan: z.string().nullable() }),
})
const shieldFacts = z.object({ hard_stop_pct: z.number(), soft_stop_pct: z.number().nullable(), time_stop_minutes: z.number(), max_hold_minutes: z.number() })
const strategyPart = z.object({
  starting: strategyBody, default_amount: z.number(),
  presets: z.object({ only_if: z.object({ CALL: z.object({ STANDARD: groupOf, STRICT: groupOf }), PUT: z.object({ STANDARD: groupOf, STRICT: groupOf }) }), confirm: z.object({ STANDARD: groupOf, STRICT: groupOf }) }),
  price_bases: z.array(option), zones: z.array(option), plans: z.array(z.string()), shields: z.object({ RAPID: shieldFacts, DAY: shieldFacts }),
})
const catalogue = z.object({ version: z.string(), frames: z.object({ instrument: z.array(option), vix: z.array(option), strike: z.array(option) }), strike_source: z.string(), vix_source: z.string(), rules: z.array(rule), symbols: z.array(z.string()), limits: z.object({ max_depth: z.number(), max_conditions: z.number() }), strategy: strategyPart })
const detail = row.extend({ body: z.record(z.string(), z.unknown()), check: check.nullable(), draft_saved_at: z.string().nullable(), draft_based_on: z.number().nullable(), versions: z.array(z.object({ version: z.number(), cause: z.string(), at: z.string(), plan_epoch: z.number(), catalogue_version: z.string() })) })
const created = z.object({ id: z.string(), state })
const switched = z.object({ id: z.string(), state, plan_epoch: z.number(), accepted: z.boolean(), cleanup_complete: z.boolean() })
const renamed = z.object({ id: z.string(), name: z.string() })
const discarded = z.object({ id: z.string(), discarded: z.boolean() })
const saved = z.object({ id: z.string(), saved: z.boolean(), check: check.nullable() })
export type DefinitionRow = z.infer<typeof row>
export type Catalogue = z.infer<typeof catalogue>
export type CatalogueRule = z.infer<typeof rule>
export type CatalogueParam = z.infer<typeof param>
export type Check = z.infer<typeof check>
export type ScannerBody = z.infer<typeof scannerBody>
export type StrategyBody = z.infer<typeof strategyBody>
export type Gate = z.infer<typeof gate>
export type StrategyPart = z.infer<typeof strategyPart>
/** A scanner's body as stored, read at the boundary: what the engine holds that does not fit is left out, not guessed. */
export const scannerBodyOf = (d: { readonly body: Readonly<Record<string, unknown>> }): ScannerBody => { const r = scannerBody.safeParse(d.body); return r.success ? r.data : {} }
/** A strategy's body: what the engine holds, on top of the starting body, so a new draft shows every setting with a value. */
export const strategyBodyOf = (d: { readonly body: Readonly<Record<string, unknown>> }, starting: StrategyBody): StrategyBody => { const r = strategyBody.safeParse({ ...starting, ...d.body }); return r.success ? r.data : starting }
export type StrikeFilter = z.infer<typeof strike>
export type ScannerGroup = Extract<ScannerNode, { op: string }>
export type DefinitionList = z.infer<typeof list>
export type DefinitionDetail = z.infer<typeof detail>
export type DefinitionKind = z.infer<typeof kind>
export const fetchDefinitions = () => getJson('/api/studio/definitions', list)
export const fetchDefinition = (id: string) => getJson(`/api/studio/definitions/${encodeURIComponent(id)}`, detail)
export const createDefinition = (what: DefinitionKind, name: string) => postJson('/api/studio/definitions', { kind: what, name }, created)
export const duplicateDefinition = (id: string) => postJson(`/api/studio/definitions/${encodeURIComponent(id)}/duplicate`, {}, created)
export const renameDefinition = (id: string, name: string) => patchJson(`/api/studio/definitions/${encodeURIComponent(id)}/name`, { name }, renamed)
export const pauseDefinition = (id: string, version: number | null) => postJson(`/api/studio/definitions/${encodeURIComponent(id)}/pause`, version === null ? {} : { version }, switched)
export const resumeDefinition = (id: string, version: number | null) => postJson(`/api/studio/definitions/${encodeURIComponent(id)}/resume`, version === null ? {} : { version }, switched)
/** Throw away the changes waiting beside a running definition. What runs is not touched. */
export const discardDraft = (id: string) => deleteJson(`/api/studio/definitions/${encodeURIComponent(id)}/draft`, discarded)
export const fetchCatalogue = () => getJson('/api/studio/catalogue', catalogue)
/** Save the text being edited and get its check back. A running definition is not touched; the draft waits beside it. */
export const saveDraft = (id: string, body: ScannerBody | StrategyBody, baseVersion: number | null) => putJson(`/api/studio/definitions/${encodeURIComponent(id)}/draft`, { body, ...(baseVersion === null ? {} : { base_version: baseVersion }) }, saved)
