import { useState } from 'react'
import type { Applied, Edits, Review } from '@/data/settings'
import { useCommandLock } from '@/shared/locks'
import { useModal } from '@/shared/useModal'
import { useReviewSave } from '../useReviewSave'
import styles from './Dialog.module.css'
/** A change of the setting that the engine holds. It is saved by the engine, not with the others. */
export interface EngineChange { readonly label: string; readonly from: string; readonly to: string; readonly activation: string; readonly busy: boolean }
interface Props { readonly open: boolean; readonly edits: Edits; readonly engine: EngineChange | null; readonly onClose: (problems: Readonly<Record<string, string>>) => void; readonly onSaved: (applied: Applied | null) => void }
const show = (v: string | boolean): string => (typeof v === 'boolean' ? (v ? 'on' : 'off') : v === '' ? '—' : v)
function effectsText(e: Readonly<Record<string, number>>): string {
  const parts = [[e.HOT, 'at once'], [e.NEXT_TRADE, 'on the next new trade'], [e.NEXT_FLAT, 'when no position is open'], [e.RESTART, 'after a restart']] as const
  return parts.filter(([n]) => (n ?? 0) > 0).map(([n, w]) => `${String(n)} ${w}`).join(' · ')
}
function Rows({ review, refused, engine }: { review: Review; refused: Readonly<Record<string, string>>; engine: EngineChange | null }) {
  return (
    <table className={styles.table} aria-label="Changes to save">
      <thead><tr><th scope="col">Setting</th><th scope="col">Now</th><th scope="col">Change to</th><th scope="col">Takes effect</th></tr></thead>
      <tbody>
        {review.rows.map((r) => {
          const problem = refused[r.id] ?? r.error
          return (
            <tr key={r.id} data-error={problem !== null}>
              <td>{r.label}{r.item_label !== null && !r.label.includes(r.item_label) ? ` (${r.item_label})` : ''}{problem === null ? null : <span className={styles.rowProblem} role="alert">{problem}</span>}</td>
              <td className={styles.from}>{show(r.from)}</td><td className={styles.to}>{show(r.to)}</td><td>{r.activation_text}</td>
            </tr>
          )
        })}
        {engine === null ? null : <tr><td>{engine.label}</td><td className={styles.from}>{show(engine.from)}</td><td className={styles.to}>{show(engine.to)}</td><td>{engine.activation}</td></tr>}
      </tbody>
    </table>
  )
}
/** What will be saved together, and what goes its own way. */
function summary(review: Review, engine: EngineChange | null): string {
  const count = review.rows.length
  const together = `${String(count)} ${count === 1 ? 'change' : 'changes'}, saved together as one new version. ${effectsText(review.effects)}.`
  if (engine === null) return count === 0 ? 'Nothing is left to save.' : together
  if (count === 0) return `${engine.label} is saved by the engine.`
  return `${together} ${engine.label} is saved by the engine on its own, after them: one can be saved and the other refused. The engine checks this value only when it is saved.`
}
function Checked({ review, refused, message, engine }: { review: Review; refused: Readonly<Record<string, string>>; message: string | null; engine: EngineChange | null }) {
  return (
    <>
      <p className={styles.note}>{summary(review, engine)}</p>
      <div className={styles.scroll}><Rows review={review} refused={refused} engine={engine} /></div>
      {review.rows.some((x) => x.error !== null) ? <p className={styles.problem} role="alert">Some changes are refused. Go back, fix them, and review again. Nothing has been saved.</p> : null}
      {message ? <p className={styles.problem} role="alert">{message}</p> : null}
    </>
  )
}
/** Nothing is saved before the check, after a refusal, with nothing left, or while the engine still holds a save. */
function isBlocked(review: Review | null, refused: Readonly<Record<string, string>>, engine: EngineChange | null): boolean {
  if (review === null || !review.can_apply || Object.keys(refused).length > 0) return true
  return engine === null ? review.rows.length === 0 : engine.busy
}
/**
 * The one Review & save step (REQ-UI-040): every typed change in one list with what it is now, what it becomes and when it takes effect.
 * The engine has already checked them. Saving applies all of them as one new version, or none, and says why in words when it refuses.
 */
export function ReviewDialog({ open, edits, engine, onClose, onSaved }: Props) {
  const ref = useModal(open)
  const [note, setNote] = useState('')
  const r = useReviewSave(open, edits, onSaved)
  const ready = r.state.status === 'ready' ? r.state.review : null
  const problems = { ...Object.fromEntries((ready?.rows ?? []).flatMap((x) => (x.error === null ? [] : [[x.id, x.error] as const]))), ...r.refused }
  const blocked = isBlocked(ready, r.refused, engine)
  const lock = useCommandLock()
  return (
    <dialog ref={ref} className={styles.dialog} aria-labelledby="review-title" onCancel={(e) => { e.preventDefault(); if (!r.saving) onClose(problems) }}>
      <h2 id="review-title" className={styles.title}>Review & save</h2>
      {r.state.status === 'loading' ? <p className={styles.note} role="status">Checking your changes with the engine…</p> : null}
      {r.state.status === 'failed' ? <p className={styles.problem} role="alert">{r.state.message}</p> : null}
      {ready ? <Checked review={ready} refused={r.refused} message={r.message} engine={engine} /> : null}
      {engine?.busy === true ? <p className={styles.problem} role="alert">The last save of {engine.label} still waits for the engine.</p> : null}
      {Object.keys(edits).length === 0 ? null : <label className={styles.field}><span>Note for the history (optional)</span><input value={note} maxLength={120} onChange={(e) => { setNote(e.target.value) }} /></label>}
      <div className={styles.actions}>
        <button type="button" className={styles.cancel} onClick={() => { onClose(problems) }} disabled={r.saving}>Back to editing</button>
        <button type="button" className={styles.submit} {...lock(blocked || r.saving)}onClick={() => { r.save(note) }}>{r.saving ? 'Saving…' : 'Save and apply'}</button>
      </div>
    </dialog>
  )
}
