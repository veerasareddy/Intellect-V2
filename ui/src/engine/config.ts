// Mock ConfigAuthority (REQ-A-004, REQ-CFG-003): the only writer of effective config.
// Fields come from the manifest generated out of docs/spec/18-config-manifest.md.
import { crossProblems, isNumeric, valueProblem } from './configRules'
import manifest from './fixtures/manifest.json'

export interface ManifestField {
  id: string; template: string; item: string | null; section: string; sectionKey: string
  type: string; typeText: string; default: string | number | boolean; defaultText: string; boundsText: string
  min?: number; max?: number; activation: string; req: string
}
export const FIELDS = manifest.fields as ManifestField[]
const BY_ID = new Map(FIELDS.map((f) => [f.id, f]))

type Val = string | number | boolean
export interface Version { version: number; ts: number; values: Record<string, Val>; changes: number; note: string; changed: string[] }

/** A value as the configuration stores it: a number for a numeric setting, text trimmed, a yes or no as it is. */
function toStored(id: string, v: Val): Val {
  const f = BY_ID.get(id)
  if (f && isNumeric(f.type)) return Number(v)
  return typeof v === 'string' ? v.trim() : v
}
export class ConfigAuthority {
  private versions: Version[] = []
  private drafts = new Map<string, Record<string, Val>>() // sectionKey → draft values
  /** Field ids read by the engine (schema-coverage test, REQ-CFG-002). */
  readonly consumed = new Set<string>()

  constructor(ts: number, overrides: Record<string, Val> = {}) {
    const values: Record<string, Val> = {}
    for (const f of FIELDS) values[f.id] = f.default
    Object.assign(values, overrides)
    this.versions.push({ version: 41, ts, values, changes: 0, note: 'starter pack defaults', changed: [] })
  }

  get effective(): Version { return this.versions[this.versions.length - 1]! }
  get version(): number { return this.effective.version }

  /** Read one effective value. Unknown ids are a programming error. */
  get<T extends Val>(id: string, snapshot?: Record<string, Val>): T {
    if (!BY_ID.has(id)) throw new Error(`config field not in manifest: ${id}`)
    this.consumed.add(id)
    return (snapshot ?? this.effective.values)[id] as T
  }
  num(id: string, snapshot?: Record<string, Val>): number { return Number(this.get(id, snapshot)) }
  bool(id: string, snapshot?: Record<string, Val>): boolean { return Boolean(this.get(id, snapshot)) }

  /** Copy of effective values, stored on a trade at entry (REQ-CFG-005). */
  snapshot(): Record<string, Val> { return { ...this.effective.values } }

  draft(sectionKey: string): Record<string, Val> | null { return this.drafts.get(sectionKey) ?? null }
  saveDraft(sectionKey: string, values: Record<string, Val>) {
    const cur = this.drafts.get(sectionKey) ?? {}
    this.drafts.set(sectionKey, { ...cur, ...values })
  }
  discardDraft(sectionKey: string) { this.drafts.delete(sectionKey) }

  validate(sectionKey: string): Record<string, string> {
    const d = this.drafts.get(sectionKey) ?? {}
    const errors: Record<string, string> = {}
    for (const [id, v] of Object.entries(d)) {
      const f = BY_ID.get(id)
      if (!f) { errors[id] = 'UNKNOWN_FIELD'; continue }
      if (['int', 'pct', 'px', 'money', 'minutes', 'seconds'].includes(f.type)) {
        const n = Number(v)
        if (!Number.isFinite(n)) errors[id] = 'NOT_A_NUMBER'
        else if (f.min !== undefined && n < f.min) errors[id] = `BELOW_MIN ${f.min}`
        else if (f.max !== undefined && n > f.max) errors[id] = `ABOVE_MAX ${f.max}`
        else if (f.type === 'int' && !Number.isInteger(n)) errors[id] = 'NOT_AN_INTEGER'
      }
    }
    // Cross-field rule example (REQ-CFG-003): OSS band must be ordered.
    for (const sc of ['spx_oss_call_2m', 'spx_oss_put_2m']) {
      const lo = Number(d[`oss.${sc}.price_min`] ?? this.effective.values[`oss.${sc}.price_min`])
      const hi = Number(d[`oss.${sc}.price_max`] ?? this.effective.values[`oss.${sc}.price_max`])
      if (lo >= hi && (`oss.${sc}.price_min` in d || `oss.${sc}.price_max` in d)) errors[`oss.${sc}.price_max`] = 'MUST_EXCEED_PRICE_MIN'
    }
    return errors
  }

  apply(sectionKey: string, ts: number, note = ''): { ok: true; version: number } | { ok: false; errors: Record<string, string> } {
    const errors = this.validate(sectionKey)
    if (Object.keys(errors).length) return { ok: false, errors }
    const d = this.drafts.get(sectionKey)
    if (!d || !Object.keys(d).length) return { ok: false, errors: { _: 'NO_DRAFT' } }
    const values = { ...this.effective.values, ...d }
    const changed = Object.keys(d).filter((k) => d[k] !== this.effective.values[k])
    this.versions.push({ version: this.version + 1, ts, values, changes: changed.length, note: note || `apply ${sectionKey}`, changed })
    this.drafts.delete(sectionKey)
    return { ok: true, version: this.version }
  }

  rollback(toVersion: number, ts: number): { ok: boolean; version: number } {
    const v = this.versions.find((x) => x.version === toVersion)
    if (!v) return { ok: false, version: this.version }
    const changed = Object.keys(v.values).filter((k) => String(v.values[k]) !== String(this.effective.values[k]))
    this.versions.push({ version: this.version + 1, ts, values: { ...v.values }, changes: changed.length, note: `rollback to v${toVersion}`, changed })
    return { ok: true, version: this.version }
  }

  history() { return this.versions.map(({ version, ts, changes, note, changed }) => ({ version, ts, changes, note, changed })) }
  /** The values of a stored version, for restoring or comparing. */
  versionValues(version: number): Record<string, Val> | null { return this.versions.find((x) => x.version === version)?.values ?? null }
  /** Why each proposed change would be refused, as codes by field id: nothing is stored. `plans` are the wealth plans that exist. */
  check(changes: Readonly<Record<string, Val>>, plans: readonly string[], venues?: readonly string[]): Record<string, string> {
    const errors: Record<string, string> = {}
    for (const [id, v] of Object.entries(changes)) {
      const f = BY_ID.get(id)
      const problem = f ? valueProblem(f, v, plans, venues) : 'UNKNOWN_FIELD'
      if (problem) errors[id] = problem
    }
    const cross = crossProblems({ ...this.effective.values, ...changes }, new Set(Object.keys(changes)))
    for (const [id, problem] of Object.entries(cross)) if (!(id in errors)) errors[id] = problem
    return errors
  }
  /** Applies every change in one new version, or none: a refusal leaves the configuration as it was (REQ-CFG-003). */
  applyChanges(changes: Readonly<Record<string, Val>>, ts: number, note: string, plans: readonly string[], venues?: readonly string[]): { ok: true; version: number; changed: string[] } | { ok: false; errors: Record<string, string> } {
    const real = Object.fromEntries(Object.entries(changes).filter(([id, v]) => String(this.effective.values[id]) !== String(v)))
    if (Object.keys(real).length === 0) return { ok: false, errors: { _: 'NO_CHANGE' } }
    const errors = this.check(real, plans, venues)
    if (Object.keys(errors).length > 0) return { ok: false, errors }
    const stored = Object.fromEntries(Object.entries(real).map(([id, v]) => [id, toStored(id, v)]))
    const changed = Object.keys(stored)
    this.versions.push({ version: this.version + 1, ts, values: { ...this.effective.values, ...stored }, changes: changed.length, note: note || 'settings changed', changed })
    return { ok: true, version: this.version, changed }
  }
  sectionValues(sectionKey: string) {
    const out: Record<string, Val> = {}
    for (const f of FIELDS) if (f.sectionKey === sectionKey) out[f.id] = this.effective.values[f.id]!
    return out
  }
}
