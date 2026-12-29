// A change that is checked before it is sent (19 §4, "Config check"): the owner's edits, a version to
// restore, or a bundle to import. The engine's check says what it would do, which field needs the
// password and when each takes effect; the page asks, and shows the answer (REQ-UI-056).
import type { Answer } from '@/data/bridge'
import type { ConfigEngine, Values } from '@/data/config/engine'
import { stored, type Edits } from '@/data/config/fields'
import type { ConfigChecked, ConfigDraftSaved } from '@/contract/types'
import { settle, type Outcomes, type Settled } from './settle'
import { why, type Cell, type Step } from './state'
export interface Prepared {
  /** What is being changed: the owner's edits, an earlier version, or a bundle. */
  readonly kind: 'edits' | 'restore' | 'import'
  readonly title: string
  readonly checked: ConfigChecked
  /** Sends the change that was checked, with the password where the check asks for it. */
  readonly commit: (password: string | null) => Promise<Settled>
  /** The same change checked again with the owner's corrections of the values the check refused; null where there is none to make. */
  readonly correct: ((corrections: Values) => Promise<Step<Prepared>>) | null
}
const OLD = 'The values on this page may be old, so nothing is checked or saved from them. Wait until the page says that it is in step.'
const MOVED = 'The settings were changed while you looked at them. They are read again; look at them and start again.'
export function preparing(engine: ConfigEngine, store: Cell, heard: Outcomes, read: () => Promise<void>) {
  /** Sends a change. What the engine did with one that is not confirmed is read, since the topic can tell of it later. */
  const send = async (change: () => Promise<Answer<{ readonly command_id: string }>>): Promise<Settled> => {
    const settled = await settle(change, heard)
    if (settled.kind === 'unconfirmed') void read()
    return settled
  }
  /** The check of a draft the engine holds, as a change that can be sent. */
  async function ofDraft(kind: Prepared['kind'], title: string, saved: Answer<ConfigDraftSaved>, correct: Prepared['correct']): Promise<Step<Prepared>> {
    if (saved.kind !== 'answer') return { ok: false, text: why(saved) }
    const hash = saved.data.draft_hash
    const answer = await engine.check(hash)
    if (answer.kind !== 'answer') return { ok: false, text: why(answer) }
    return answered(kind, title, answer.data, (password) => send(() => engine.apply(hash, password)), correct)
  }
  function answered(kind: Prepared['kind'], title: string, checked: ConfigChecked, commit: Prepared['commit'], correct: Prepared['correct']): Step<Prepared> {
    const have = store.get().version
    if (have !== null && checked.base !== have) { void read(); return { ok: false, text: MOVED } }
    return { ok: true, data: { kind, title, checked, commit, correct } }
  }
  const held = (): string | null => (store.get().lost === null ? null : OLD)
  /** The edits as the values that the engine is asked for, each in the stored unit. */
  const valuesOf = (edits: Edits): Values => {
    const fields = store.get().schema?.fields ?? []
    return Object.fromEntries(Object.entries(edits).flatMap(([id, typed]) => { const f = fields.find((one) => one.id === id); return f === undefined ? [] : [[id, stored(f, typed)] as const] }))
  }
  const rollback = async (version: number, corrections: Values): Promise<Step<Prepared>> => {
    const answer = await engine.checkRollback(version, corrections)
    if (answer.kind !== 'answer') return { ok: false, text: why(answer) }
    const base = answer.data.base
    return answered('restore', `Restore version ${String(version)}`, answer.data, (password) => send(() => engine.rollback(version, corrections, base, password)), (next) => rollback(version, next))
  }
  const bundle = async (text: string, corrections: Values): Promise<Step<Prepared>> =>
    ofDraft('import', 'Import settings', await engine.import(text, corrections), (next) => bundle(text, next))
  const guard = async (make: () => Promise<Step<Prepared>>): Promise<Step<Prepared>> => {
    const old = held()
    return old === null ? make() : { ok: false, text: old }
  }
  return {
    edits: (edits: Edits) => guard(async () => ofDraft('edits', 'Review & save', await engine.saveDraft(valuesOf(edits)), null)),
    rollback: (version: number) => guard(() => rollback(version, {})),
    bundle: (text: string) => guard(() => bundle(text, {})),
    /** The values of the corrections of a row, as typed. */
    valuesOf,
  }
}
