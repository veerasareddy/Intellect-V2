// The steps of a draft, each a command that waits for the engine's word (12 §9.5): save, check,
// preview, apply. The page passes on what the engine says; it decides none of it.
import type { DefinitionBody, DefinitionRow, StudioChange, StudioPreviewed } from '@/contract/types'
import type { Studio } from '../list/logic/store'
/** The version that a change is based on: the one in force, or none for what was never applied. */
export const baseOf = (row: DefinitionRow): number | null => (row.state === 'ACTIVE' || row.state === 'PAUSED' ? row.version : null)
type Validated = Extract<StudioChange, { state: 'VALIDATED' }>
type Applied = Extract<StudioChange, { state: 'APPLIED' }>
type Rejected = Extract<StudioChange, { state: 'REJECTED' }>
export type Checked = { readonly ok: true; readonly change: Validated } | { readonly ok: false; readonly problems: readonly string[] }
export const save = (studio: Studio, row: DefinitionRow, body: DefinitionBody) => studio.run({
  key: row.id, until: null, said: 'Saved as a draft. Nothing of it runs yet.',
  send: () => studio.engine.saveDraft({ id: row.id, base_version: baseOf(row), body }),
})
interface Problem { readonly field?: unknown; readonly problem?: unknown }
/** Each problem that the engine named, in its words, with the place where it is. */
export function problemsOf(change: Rejected | undefined): readonly string[] {
  const problems = change?.evidence.problems
  if (!Array.isArray(problems)) return []
  return problems.map((one: Problem) => (typeof one.field === 'string' && typeof one.problem === 'string' ? `${one.field}: ${one.problem}` : JSON.stringify(one)))
}
const isRejected = (change: StudioChange | undefined): change is Rejected => change?.state === 'REJECTED'
export async function check(studio: Studio, row: DefinitionRow): Promise<Checked | null> {
  const draft = row.draft_version
  if (draft === null) return null
  const outcome = await studio.run({ key: row.id, until: 'VALIDATED', said: 'Checked. Intellect found nothing wrong.', send: () => studio.engine.validate(row.id, draft) })
  if (outcome === null) return null
  if (outcome.ok) return { ok: true, change: outcome.data as Validated }
  return { ok: false, problems: isRejected(outcome.change) ? problemsOf(outcome.change) : [] }
}
export async function preview(studio: Studio, row: DefinitionRow): Promise<StudioPreviewed | null> {
  const outcome = await studio.run({ key: row.id, until: null, said: 'Previewed. Nothing was placed or sent.', send: () => studio.engine.preview(row.id) })
  return outcome?.ok === true ? (outcome.data as StudioPreviewed) : null
}
export async function apply(studio: Studio, row: DefinitionRow, draftHash: string): Promise<Applied | null> {
  const outcome = await studio.run({ key: row.id, until: 'APPLIED', said: 'Applied.', send: () => studio.engine.apply(row.id, draftHash, baseOf(row)) })
  return outcome?.ok === true ? (outcome.data as Applied) : null
}
