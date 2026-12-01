// The definition registry of the Scanner and Strategy Studio: every scanner and strategy, its versions, its lifecycle state, and the plan epoch that each
// lifecycle command moves forward. One writer, one command at a time (12 §9.5). A pause or resume of a seeded definition also switches the setting the engine
// reads, so the engine really stops or starts it. The UI only asks; this decides.
import { hash32 } from '../rng'
import type { ConfigAuthority } from '../config'
import { TRADEABLE } from '../fixtures/instruments'
import { runPreview, type Listened } from './preview'
import type { ReplayView } from './replay'
import { bodyOf, enabledKey, SEEDS, type Seed } from './seeds'
import { checkScanner, type Check } from './scannerCheck'
import { checkStrategy } from './strategyCheck'
import { shieldWords, strategyPart, ZONES } from './strategyContext'
import { CATALOGUE_VERSION, isScanner, type Body, type DefKind, type Definition, type DefState, type Fail, type Outcome } from './types'
export interface StudioHost {
  readonly config: ConfigAuthority
  readonly now: () => number
  readonly plans: () => readonly string[]
  readonly journal: (type: string, payload: Record<string, unknown>) => void
  /** The recorded bars a Preview replays. */
  readonly view: () => ReplayView
}
const fail = (status: number, reason_code: string, message: string, evidence: Record<string, unknown> = {}): Fail => ({ ok: false, status, reason_code, message, evidence })
const text = (v: unknown): string => (typeof v === 'string' ? v : '')
const LIVE: readonly DefState[] = ['DRAFT', 'ACTIVE', 'PAUSED', 'RETIRING']
const NEVER_RUNS: Readonly<Record<string, string>> = { RETIRING: 'DEFINITION_RETIRING', ARCHIVED: 'DEFINITION_ARCHIVED', PURGED: 'DEFINITION_ARCHIVED' }
export class Studio {
  private readonly defs = new Map<string, Definition>()
  private readonly reserved = new Set<string>()
  /** The draft each definition was last previewed as: Apply is refused unless the draft being applied is exactly this one (REQ-STU-006). */
  private readonly previewed = new Map<string, string>()
  private count = 0
  /** The plan epoch: it moves forward with every lifecycle command that changes what runs (12 §9.5). */
  epoch = 1
  constructor(private readonly host: StudioHost) {
    for (const seed of SEEDS) this.seed(seed)
  }
  private seed(seed: Seed): void {
    const key = enabledKey(seed)
    const on = key !== null && this.host.config.bool(key)
    const body = bodyOf(seed, this.host.config)
    this.defs.set(seed.id, { id: seed.id, kind: seed.kind, name: seed.name, origin: 'TEMPLATE', state: on ? 'ACTIVE' : 'PAUSED', versions: [{ version: 1, cause: 'TEMPLATE', body, catalogueVersion: CATALOGUE_VERSION, ts: this.host.now(), epoch: 1 }], draft: null, createdTs: this.host.now() })
    this.reserved.add(seed.id)
  }
  /** What the strategy editor offers (presets, price bases, zones, plans, what each shield does). */
  strategyPart(): ReturnType<typeof strategyPart> { return strategyPart(this.host.config, this.host.plans()) }
  /** The instruments a scanner may signal options on, and look at: the six traded ones; the VIX is added for the conditions that look at it. */
  symbols(): string[] { return TRADEABLE.map((i) => i.symbol) }
  all(): Definition[] { return [...this.defs.values()] }
  find(id: string): Definition | undefined { return this.defs.get(id) }
  /** How many definitions of each group count against the limits: archived and purged ones do not (REQ-STU-014). */
  use(): { scanners: number; strategies: number; active_scanners: number } {
    const live = this.all().filter((d) => LIVE.includes(d.state))
    return { scanners: live.filter((d) => isScanner(d.kind)).length, strategies: live.filter((d) => d.kind === 'STRATEGY').length, active_scanners: live.filter((d) => isScanner(d.kind) && d.state === 'ACTIVE').length }
  }
  private limit(kind: DefKind): { used: number; max: number; what: string } {
    const use = this.use()
    return kind === 'STRATEGY' ? { used: use.strategies, max: this.host.config.num('studio.max_strategies'), what: 'strategies' } : { used: use.scanners, max: this.host.config.num('studio.max_scanners'), what: 'scanners' }
  }
  private newId(kind: DefKind): string {
    let id = ''
    do { id = `${kind === 'STRATEGY' ? 'str' : 'scn'}_${hash32(`${String(++this.count)}:${String(this.host.now())}`).toString(36).padStart(6, '0').slice(0, 6)}` } while (this.reserved.has(id))
    this.reserved.add(id)
    return id
  }
  private draftOf(kind: DefKind, name: string, body: Body, basedOn: number | null): Definition {
    const d: Definition = { id: this.newId(kind), kind, name, origin: 'USER', state: 'DRAFT', versions: [], draft: { body, basedOn, savedTs: this.host.now() }, createdTs: this.host.now() }
    this.defs.set(d.id, d)
    return d
  }
  /** A new blank DRAFT. It runs nothing until it is validated, previewed and applied. */
  create(b: Record<string, unknown>): Outcome {
    const kind = (['SCANNER', 'STRATEGY'] as const).find((k) => k === b.kind)
    if (!kind) return fail(400, 'UNKNOWN_KIND', 'A definition is a scanner or a strategy.', { kind: b.kind })
    const room = this.limit(kind)
    if (room.used >= room.max) return fail(422, 'QUOTA_EXCEEDED', `You already have ${String(room.used)} of the ${String(room.max)} ${room.what} you may keep. Delete one you no longer use, or raise the limit.`, { used: room.used, max: room.max })
    const name = text(b.name).trim() || (kind === 'STRATEGY' ? 'New strategy' : 'New scanner')
    const d = this.draftOf(kind, name.slice(0, 60), {}, null)
    this.host.journal('DefinitionCreated', { id: d.id, kind, name: d.name })
    return { ok: true, id: d.id, state: d.state }
  }
  /** A copy as a new DRAFT with a new id. It shares no cooldown, history or runtime state with its source (REQ-STU-015). */
  duplicate(b: Record<string, unknown>): Outcome {
    const src = this.defs.get(text(b.id))
    if (!src || src.state === 'PURGED') return fail(404, 'DEFINITION_NOT_FOUND', 'That scanner or strategy does not exist.', { id: b.id })
    const room = this.limit(src.kind)
    if (room.used >= room.max) return fail(422, 'QUOTA_EXCEEDED', `You already have ${String(room.used)} of the ${String(room.max)} ${room.what} you may keep.`, { used: room.used, max: room.max })
    const latest = src.versions[src.versions.length - 1]
    const d = this.draftOf(src.kind, `${src.name} (copy)`.slice(0, 60), src.draft?.body ?? latest?.body ?? {}, null)
    this.host.journal('DefinitionDuplicated', { id: d.id, from: src.id })
    return { ok: true, id: d.id, state: d.state }
  }
  /** Rename changes the name and nothing else: no new version and no new plan epoch (REQ-STU-015). */
  rename(b: Record<string, unknown>): Outcome {
    const d = this.defs.get(text(b.id))
    if (!d || d.state === 'PURGED') return fail(404, 'DEFINITION_NOT_FOUND', 'That scanner or strategy does not exist.', { id: b.id })
    const name = text(b.name).trim()
    if (name.length < 1 || name.length > 60) return fail(400, 'NAME_LENGTH', 'Use 1 to 60 characters.', { length: name.length })
    d.name = name
    this.host.journal('DefinitionRenamed', { id: d.id, name })
    return { ok: true, id: d.id, name }
  }
  /** What a draft is checked against: the quotas in the configuration and the instruments that can be scanned. */
  private check(d: Definition, body: Body): Check | null {
    const limits = { maxDepth: this.host.config.num('studio.max_group_depth'), maxConditions: this.host.config.num('studio.max_conditions_per_scanner'), symbols: this.symbols() }
    if (d.kind === 'SCANNER') return checkScanner(body, limits)
    const scanners = this.all().filter((x) => isScanner(x.kind) && x.state !== 'PURGED').map((x) => ({ id: x.id, name: x.name, direction: text((x.versions.at(-1)?.body ?? x.draft?.body)?.direction), state: x.state }))
    return checkStrategy(body, { limits, scanners, plans: this.host.plans(), zones: ZONES.map((z) => z.value), shields: shieldWords(this.host.config), amount: this.host.config.num('manual.default_capital') })
  }
  /** Save the text being edited. A running definition is not touched: the draft waits beside it until it is checked, previewed and applied. */
  saveDraft(b: Record<string, unknown>): Outcome {
    const d = this.defs.get(text(b.id))
    if (!d) return fail(404, 'DEFINITION_NOT_FOUND', 'That scanner or strategy does not exist.', { id: b.id })
    const stopped = NEVER_RUNS[d.state]
    if (stopped) return fail(409, stopped, d.state === 'RETIRING' ? 'It is being retired and cannot be edited.' : 'It is archived. Restore it to edit it.', { state: d.state })
    const latest = d.versions[d.versions.length - 1]?.version ?? null
    if (typeof b.base_version === 'number' && b.base_version !== latest) return fail(409, 'STALE_VERSION', 'It changed since you opened it. Open it again to see the new version.', { have: b.base_version, current: latest })
    if (typeof b.body !== 'object' || b.body === null || Array.isArray(b.body)) return fail(400, 'BODY_REQUIRED', 'Send the definition as an object.', {})
    const body: Body = b.body as Body
    if (JSON.stringify(body).length > 60_000) return fail(413, 'DRAFT_TOO_LARGE', 'This draft is larger than a scanner or strategy may be.', {})
    d.draft = { body, basedOn: latest, savedTs: this.host.now() }
    this.host.journal('DraftSaved', { id: d.id })
    return { ok: true, id: d.id, saved: true, check: this.check(d, body) }
  }
  /** Throw away the changes being edited beside a running definition and go back to what runs. A definition that was never applied has nothing to go back to. */
  discardDraft(b: Record<string, unknown>): Outcome {
    const d = this.defs.get(text(b.id))
    if (!d) return fail(404, 'DEFINITION_NOT_FOUND', 'That scanner or strategy does not exist.', { id: b.id })
    const stopped = NEVER_RUNS[d.state]
    if (stopped) return fail(409, stopped, d.state === 'RETIRING' ? 'It is being retired and cannot be edited.' : 'It is archived. Restore it to edit it.', { state: d.state })
    if (d.draft === null) return fail(409, 'NO_DRAFT', 'There are no changes waiting beside it.', {})
    if (d.versions.length === 0) return fail(409, 'NEVER_APPLIED', 'This was never applied, so there is nothing to go back to. Delete it instead.', {})
    d.draft = null
    this.host.journal('DraftDiscarded', { id: d.id })
    return { ok: true, id: d.id, discarded: true }
  }
  /** The check of the draft being edited (or of the applied version when there is no draft): the same answer the draft's save gives. */
  validate(b: Record<string, unknown>): Outcome {
    const d = this.defs.get(text(b.id))
    if (!d) return fail(404, 'DEFINITION_NOT_FOUND', 'That scanner or strategy does not exist.', { id: b.id })
    const body = d.draft?.body ?? d.versions[d.versions.length - 1]?.body ?? {}
    return { ok: true, id: d.id, check: this.check(d, body) }
  }
  /** The scanners a strategy listens to, as they stand: the applied version, or the draft of one never applied. */
  private listened(body: Body): Listened[] {
    const ids = Array.isArray(body.scanner_ids) ? body.scanner_ids : []
    return ids.flatMap((id) => {
      const s = this.defs.get(text(id))
      const sb = s === undefined ? undefined : (s.versions.at(-1)?.body ?? s.draft?.body)
      return s === undefined || sb === undefined ? [] : [{ id: s.id, name: s.name, body: sb, valid: this.check(s, sb)?.valid === true }]
    })
  }
  /** A definition that can still be worked on: it exists and is not being retired or archived. */
  private open(b: Record<string, unknown>, doing: string): Definition | Fail {
    const d = this.defs.get(text(b.id))
    if (!d) return fail(404, 'DEFINITION_NOT_FOUND', 'That scanner or strategy does not exist.', { id: b.id })
    const stopped = NEVER_RUNS[d.state]
    return stopped ? fail(409, stopped, d.state === 'RETIRING' ? `It is being retired and cannot be ${doing}.` : 'It is archived. Restore it to use it again.', { state: d.state }) : d
  }
  /** The check of a body that must pass before it can be previewed or applied. */
  private passing(d: Definition, body: Body): Check | Fail {
    const check = this.check(d, body)
    if (check?.valid === true) return check
    return fail(422, 'CONFIG_VALIDATION_FAILED', 'Fix what the check lists first. A draft that does not pass cannot be previewed or applied.', { issues: check?.issues.length ?? 0 })
  }
  /** Replays the draft (or the applied version when there is no draft) read-only over the last five sessions. It places no order and sends nothing; it needs a draft that passes its check. */
  preview(b: Record<string, unknown>): Outcome {
    const d = this.open(b, 'previewed')
    if ('ok' in d) return d
    const body = d.draft?.body ?? d.versions.at(-1)?.body ?? {}
    const check = this.passing(d, body)
    if ('ok' in check) return check
    const result = runPreview({ kind: d.kind, body, check, view: this.host.view(), listened: d.kind === 'STRATEGY' ? this.listened(body) : [] })
    this.previewed.set(d.id, check.draft_hash)
    this.host.journal('DraftPreviewed', { id: d.id, draft_hash: check.draft_hash })
    return { ok: true, id: d.id, preview: result }
  }
  /** Why a draft cannot be applied now, or the check it passed: it is based on the version in force, it passes its check, and it was previewed exactly as it stands. */
  private applicable(d: Definition, draft: NonNullable<Definition['draft']>, b: Record<string, unknown>): Check | Fail {
    const latest = d.versions.at(-1)?.version ?? null
    if (draft.basedOn !== latest || (typeof b.base_version === 'number' && b.base_version !== latest)) return fail(409, 'STALE_VERSION', 'It changed since you opened it. Open it again to see the new version.', { have: draft.basedOn, current: latest })
    const check = this.passing(d, draft.body)
    if ('ok' in check) return check
    const seen = this.previewed.get(d.id) === check.draft_hash && (typeof b.draft_hash !== 'string' || b.draft_hash === check.draft_hash)
    return seen ? check : fail(409, 'PREVIEW_REQUIRED', 'Preview this draft first. It changed since it was last previewed.', { draft_hash: check.draft_hash })
  }
  /** Makes the draft the next version. A new definition starts running; a paused one stays paused. */
  apply(b: Record<string, unknown>): Outcome {
    const d = this.open(b, 'changed')
    if ('ok' in d) return d
    const draft = d.draft
    if (draft === null) return fail(409, 'NO_DRAFT', 'There are no changes to apply.', {})
    const check = this.applicable(d, draft, b)
    if ('ok' in check) return check
    const room = this.activeRoom(d)
    if (room !== null) return room
    const version = (d.versions.at(-1)?.version ?? 0) + 1
    this.epoch++
    d.versions.push({ version, cause: 'OWNER_EDIT', body: draft.body, catalogueVersion: CATALOGUE_VERSION, ts: this.host.now(), epoch: this.epoch })
    d.draft = null
    if (d.state === 'DRAFT') d.state = 'ACTIVE'
    this.host.journal('DefinitionApplied', { id: d.id, version, epoch: this.epoch })
    return { ok: true, id: d.id, state: d.state, version, plan_epoch: this.epoch, phase: 'ACCEPTED' }
  }
  /** A scanner that is about to run counts against the active-scanner limit (REQ-STU-014). */
  private activeRoom(d: Definition): Fail | null {
    if (d.state !== 'DRAFT' || !isScanner(d.kind)) return null
    const used = this.use().active_scanners, max = this.host.config.num('studio.max_active_scanners')
    return used >= max ? fail(422, 'QUOTA_EXCEEDED', `${String(used)} of the ${String(max)} scanners you may run are already running. Pause one first, or raise the limit.`, { used, max }) : null
  }
  private guard(b: Record<string, unknown>, from: DefState): Definition | Fail {
    const d = this.defs.get(text(b.id))
    if (!d) return fail(404, 'DEFINITION_NOT_FOUND', 'That scanner or strategy does not exist.', { id: b.id })
    const stopped = NEVER_RUNS[d.state]
    if (stopped) return fail(409, stopped, d.state === 'RETIRING' ? 'It is being retired and cannot be changed.' : 'It is archived. Restore it to use it again.', { state: d.state })
    const latest = d.versions[d.versions.length - 1]?.version ?? 0
    if (typeof b.version === 'number' && b.version !== latest) return fail(409, 'STALE_VERSION', 'It changed since you opened it. Open it again to see the new version.', { have: b.version, current: latest })
    if (d.state !== from) return fail(409, from === 'ACTIVE' ? 'DEFINITION_NOT_ACTIVE' : 'DEFINITION_NOT_PAUSED', from === 'ACTIVE' ? 'Only a running one can be paused.' : 'Only a paused one can be resumed.', { state: d.state })
    return d
  }
  private switchTo(d: Definition, state: 'ACTIVE' | 'PAUSED'): Outcome {
    const key = enabledKey(SEEDS.find((s) => s.id === d.id))
    if (key !== null) {
      const r = this.host.config.applyChanges({ [key]: state === 'ACTIVE' }, this.host.now(), `${state === 'ACTIVE' ? 'resumed' : 'paused'} ${d.id}`, this.host.plans())
      if (!r.ok) return fail(422, 'CONFIG_VALIDATION_FAILED', 'The engine did not accept the change.', { errors: r.errors })
    }
    d.state = state
    this.epoch++
    this.host.journal(state === 'ACTIVE' ? 'DefinitionResumed' : 'DefinitionPaused', { id: d.id, epoch: this.epoch })
    return { ok: true, id: d.id, state, plan_epoch: this.epoch, accepted: true, entries_stopped: state === 'PAUSED' || undefined, cleanup_complete: true }
  }
  pause(b: Record<string, unknown>): Outcome {
    const d = this.guard(b, 'ACTIVE')
    return 'ok' in d ? d : this.switchTo(d, 'PAUSED')
  }
  resume(b: Record<string, unknown>): Outcome {
    const d = this.guard(b, 'PAUSED')
    return 'ok' in d ? d : this.switchTo(d, 'ACTIVE')
  }
}
