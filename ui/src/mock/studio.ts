// The Studio's list and detail as the UI reads them: each definition with its state, its latest version, a sentence saying what it does, and the quota use.
// Stand-in for the Rust projector. A sentence is made from the body; nothing is evaluated here.
import { FRAMES, RULES, STRIKE, VIX } from '@engine/studio/catalogue'
import { rootOf } from '@engine/studio/scannerCheck'
import type { Definition } from '@engine/studio/types'
import { CATALOGUE_VERSION } from '@engine/studio/types'
import { engine, iso } from './adapter'
const KIND_LABEL = { SCANNER: 'Scanner', STRATEGY: 'Strategy' } as const
const DIRECTIONS: Readonly<Record<string, string>> = { CALL: 'calls', PUT: 'puts', BOTH: 'calls and puts' }
const str = (v: unknown): string => (typeof v === 'string' || typeof v === 'number' ? String(v) : '')
const parts = (...xs: readonly string[]): string => xs.filter((x) => x !== '').join(' · ')
function strategySentence(b: Readonly<Record<string, unknown>>): string {
  const ids = Array.isArray(b.scanner_ids) ? b.scanner_ids : []
  const protect = typeof b.protect === 'object' && b.protect !== null ? (b.protect as Record<string, unknown>) : {}
  return parts(ids.length === 0 ? 'listens to no scanner' : `listens to ${String(ids.length)} ${ids.length === 1 ? 'scanner' : 'scanners'}`, DIRECTIONS[str(b.direction)] ?? '', protect.shield === undefined ? '' : `${str(protect.shield)} shield`, typeof protect.target_pct === 'number' ? `target ${String(Math.round(protect.target_pct * 100))}%` : '')
}
const leaves = (items: readonly unknown[]): { count: number; strike: boolean } => items.reduce<{ count: number; strike: boolean }>((n, i) => {
  if (typeof i === 'object' && i !== null && 'items' in i && Array.isArray(i.items)) { const inner = leaves(i.items); return { count: n.count + inner.count, strike: n.strike || inner.strike } }
  return { count: n.count + 1, strike: n.strike || (typeof i === 'object' && i !== null && 'on' in i && i.on === STRIKE) }
}, { count: 0, strike: false })
function scannerSentence(b: Readonly<Record<string, unknown>>): string {
  const n = leaves(rootOf(b).items)
  return parts(`${b.direction === 'PUT' ? 'puts' : b.direction === 'CALL' ? 'calls' : 'direction not chosen'} on ${str(b.trade) === '' ? 'no instrument yet' : str(b.trade)}`, n.count === 0 ? 'no conditions yet' : `${String(n.count)} ${n.count === 1 ? 'condition' : 'conditions'}`, n.strike ? 'looks at option strikes' : '')
}
/** Nothing chosen yet: no body at all, or a body that still holds only the starting values (no side, no instrument, no scanner, no condition). */
function isBlank(kind: Definition['kind'], b: Readonly<Record<string, unknown>>): boolean {
  if (Object.keys(b).length === 0) return true
  if (b.direction !== undefined) return false
  return kind === 'STRATEGY' ? !(Array.isArray(b.scanner_ids) && b.scanner_ids.length > 0) : str(b.trade) === '' && leaves(rootOf(b).items).count === 0
}
/** One line saying what a definition does, from its latest version or, for a draft, from the draft. A draft with nothing in it says so. */
export function sentenceOf(d: Definition): string {
  const body = d.draft?.body ?? d.versions[d.versions.length - 1]?.body ?? {}
  if (isBlank(d.kind, body)) return 'Empty draft: nothing to run yet.'
  return d.kind === 'STRATEGY' ? strategySentence(body) : scannerSentence(body)
}
function row(d: Definition) {
  const latest = d.versions[d.versions.length - 1]
  return {
    id: d.id, kind: d.kind, kind_label: KIND_LABEL[d.kind], name: d.name, state: d.state, origin: d.origin, version: latest?.version ?? null, sentence: sentenceOf(d),
    has_draft: d.draft !== null, updated_at: iso(d.draft?.savedTs ?? latest?.ts ?? d.createdTs),
  }
}
export function studioListWire(kind: string | null, state: string | null) {
  const use = engine.studio.use()
  const cfg = engine.config
  const kindOk = (d: Definition): boolean => kind === null || (kind === 'SCANNER' ? d.kind !== 'STRATEGY' : d.kind === kind)
  const wanted = (d: Definition): boolean => kindOk(d) && (state === null || d.state === state)
  return {
    definitions: engine.studio.all().filter(wanted).map(row), plan_epoch: engine.studio.epoch, catalogue_version: CATALOGUE_VERSION,
    quota: { scanners: { used: use.scanners, max: cfg.num('studio.max_scanners') }, strategies: { used: use.strategies, max: cfg.num('studio.max_strategies') }, active_scanners: { used: use.active_scanners, max: cfg.num('studio.max_active_scanners') } },
  }
}
/** The catalogue the builder is generated from: every condition with its parameters, bounds and sentence, and the bar sizes a scanner may read. */
export function catalogueWire() {
  return { version: CATALOGUE_VERSION, frames: FRAMES, strike_source: STRIKE, vix_source: VIX, rules: RULES.map((r) => ({ type: r.type, label: r.label, category: r.category, sentence: r.sentence, semantics: r.semantics, params: r.params, sources: r.sources, warmup_base: r.warmup.base, warmup_add: r.warmup.add })), symbols: engine.studio.symbols(), limits: { max_depth: engine.config.num('studio.max_group_depth'), max_conditions: engine.config.num('studio.max_conditions_per_scanner') }, strategy: engine.studio.strategyPart() }
}
export function studioDetailWire(id: string) {
  const d = engine.studio.find(id)
  if (!d) return null
  const body = d.draft?.body ?? d.versions[d.versions.length - 1]?.body ?? {}
  const checked = engine.command('studio_validate', { id })
  return { ...row(d), body, check: checked.ok ? (checked.data?.check ?? null) : null, draft_saved_at: d.draft === null ? null : iso(d.draft.savedTs), draft_based_on: d.draft?.basedOn ?? null, versions: [...d.versions].reverse().map((v) => ({ version: v.version, cause: v.cause, at: iso(v.ts), plan_epoch: v.epoch, catalogue_version: v.catalogueVersion })) }
}
/** A preview as the UI reads it: the recorded moments become dates. Everything else is what the engine said. */
export function previewWire(data: Readonly<Record<string, unknown>>): Record<string, unknown> {
  const p = data.preview as { from: number; to: number; samples: { ts: number }[] }
  return { ...data, preview: { ...p, from: iso(p.from), to: iso(p.to), samples: p.samples.map(({ ts, ...rest }) => ({ ...rest, at: iso(ts) })) } }
}
