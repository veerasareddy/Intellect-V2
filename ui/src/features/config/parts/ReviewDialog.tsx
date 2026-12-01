import { useState } from 'react'
import type { Applied, Edits, Review } from '@/data/settings'
import { useModal } from '@/shared/useModal'
import { useReviewSave } from '../useReviewSave'
import styles from './Dialog.module.css'
interface Props { readonly open: boolean; readonly edits: Edits; readonly onClose: (problems: Readonly<Record<string, string>>) => void; readonly onSaved: (applied: Applied) => void }
const show = (v: string | boolean): string => (typeof v === 'boolean' ? (v ? 'on' : 'off') : v === '' ? '—' : v)
function effectsText(e: Readonly<Record<string, number>>): string {
  const parts = [[e.HOT, 'at once'], [e.NEXT_TRADE, 'on the next new trade'], [e.NEXT_FLAT, 'when no position is open'], [e.RESTART, 'after a restart']] as const
  return parts.filter(([n]) => (n ?? 0) > 0).map(([n, w]) => `${String(n)} ${w}`).join(' · ')
}
function Rows({ review, refused }: { review: Review; refused: Readonly<Record<string, string>> }) {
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
      </tbody>
    </table>
  )
}
function Checked({ review, refused, message }: { review: Review; refused: Readonly<Record<string, string>>; message: string | null }) {
  return (
    <>
      <p className={styles.note}>{review.rows.length} {review.rows.length === 1 ? 'change' : 'changes'}, saved together as one new version. {effectsText(review.effects)}.</p>
      <div className={styles.scroll}><Rows review={review} refused={refused} /></div>
      {review.rows.some((x) => x.error !== null) ? <p className={styles.problem} role="alert">Some changes are refused. Go back, fix them, and review again. Nothing has been saved.</p> : null}
      {message ? <p className={styles.problem} role="alert">{message}</p> : null}
    </>
  )
}
/**
 * The one Review & save step (REQ-UI-040): every typed change in one list with what it is now, what it becomes and when it takes effect.
 * The engine has already checked them. Saving applies all of them as one new version, or none, and says why in words when it refuses.
 */
export function ReviewDialog({ open, edits, onClose, onSaved }: Props) {
  const ref = useModal(open)
  const [note, setNote] = useState('')
  const r = useReviewSave(open, edits, onSaved)
  const ready = r.state.status === 'ready' ? r.state.review : null
  const problems = { ...Object.fromEntries((ready?.rows ?? []).flatMap((x) => (x.error === null ? [] : [[x.id, x.error] as const]))), ...r.refused }
  const blocked = ready === null || !ready.can_apply || Object.keys(r.refused).length > 0
  return (
    <dialog ref={ref} className={styles.dialog} aria-labelledby="review-title" onCancel={(e) => { e.preventDefault(); onClose(problems) }}>
      <h2 id="review-title" className={styles.title}>Review & save</h2>
      {r.state.status === 'loading' ? <p className={styles.note} role="status">Checking your changes with the engine…</p> : null}
      {r.state.status === 'failed' ? <p className={styles.problem} role="alert">{r.state.message}</p> : null}
      {ready ? <Checked review={ready} refused={r.refused} message={r.message} /> : null}
      <label className={styles.field}><span>Note for the history (optional)</span><input value={note} maxLength={120} onChange={(e) => { setNote(e.target.value) }} /></label>
      <div className={styles.actions}>
        <button type="button" className={styles.cancel} onClick={() => { onClose(problems) }} disabled={r.saving}>Back to editing</button>
        <button type="button" className={styles.submit} disabled={blocked || r.saving} onClick={() => { r.save(note) }}>{r.saving ? 'Saving…' : 'Save and apply'}</button>
      </div>
    </dialog>
  )
}
