import { useState } from 'react'
import { readBundle, type Edits } from '@/data/settings'
import { failureText } from '@/shared/failureText'
import { useModal } from '@/shared/useModal'
import styles from './Dialog.module.css'
interface Props { readonly open: boolean; readonly onClose: () => void; readonly onRead: (changes: Edits, skipped: readonly { id: string; why: string }[]) => void }
/**
 * Import a configuration bundle (REQ-CFG-007). It is read and checked first; what differs from the saved settings becomes unsaved edits to
 * review, so nothing changes until you press Review & save. A setting the bundle names that no longer exists is skipped, and said so.
 */
export function ImportDialog({ open, onClose, onRead }: Props) {
  const ref = useModal(open)
  const [text, setText] = useState('')
  const [problem, setProblem] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const read = (): void => {
    let parsed: unknown
    try { parsed = JSON.parse(text) } catch { setProblem('That is not a configuration bundle: it could not be read as JSON.'); return }
    setBusy(true); setProblem(null)
    void readBundle(parsed).then((r) => {
      setBusy(false)
      if (r.ok) { setText(''); onRead(r.data.changes, r.data.skipped); return }
      setProblem(failureText(r.failure))
    })
  }
  const pick = (file: File | undefined): void => { if (file) void file.text().then(setText) }
  return (
    <dialog ref={ref} className={styles.dialog} aria-labelledby="import-title" onCancel={(e) => { e.preventDefault(); onClose() }}>
      <h2 id="import-title" className={styles.title}>Import settings</h2>
      <p className={styles.note}>Choose a bundle you exported, or paste it. Its checksum is verified. Nothing is saved until you review the changes.</p>
      <input type="file" accept="application/json,.json" aria-label="Bundle file" onChange={(e) => { pick(e.target.files?.[0]) }} />
      <textarea className={styles.raw} aria-label="Bundle text" value={text} placeholder='{"format": "intellect-config", …}' onChange={(e) => { setText(e.target.value); setProblem(null) }} />
      {problem ? <p className={styles.problem} role="alert">{problem}</p> : null}
      <div className={styles.actions}>
        <button type="button" className={styles.cancel} onClick={onClose} disabled={busy}>Cancel</button>
        <button type="button" className={styles.submit} onClick={read} disabled={busy || text.trim() === ''}>{busy ? 'Reading…' : 'Read the bundle'}</button>
      </div>
    </dialog>
  )
}
