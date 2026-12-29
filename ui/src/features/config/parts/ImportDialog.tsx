import { useState } from 'react'
import { useModal } from '@/shared/useModal'
import styles from './Dialog.module.css'
interface Props { readonly open: boolean; readonly onClose: () => void; readonly onRead: (bundle: string) => void }
/**
 * Import a configuration bundle (REQ-CFG-007). The engine reads it, checks its checksum and every value, and says what it
 * would change; the next step shows that, and nothing is saved before the owner saves it.
 */
export function ImportDialog({ open, onClose, onRead }: Props) {
  const ref = useModal(open)
  const [text, setText] = useState('')
  const pick = (file: File | undefined): void => { if (file) void file.text().then(setText) }
  const read = (): void => { onRead(text); setText('') }
  return (
    <dialog ref={ref} className={styles.dialog} aria-labelledby="import-title" onCancel={(e) => { e.preventDefault(); onClose() }}>
      <h2 id="import-title" className={styles.title}>Import settings</h2>
      <p className={styles.note}>Choose a bundle you exported, or paste it. The engine checks its checksum and every value before it shows what would change.</p>
      <input type="file" accept="application/json,.json" aria-label="Bundle file" onChange={(e) => { pick(e.target.files?.[0]) }} />
      <textarea className={styles.raw} aria-label="Bundle text" value={text} placeholder='{"format": "intellect-config", …}' onChange={(e) => { setText(e.target.value) }} />
      <div className={styles.actions}>
        <button type="button" className={styles.cancel} onClick={onClose}>Cancel</button>
        <button type="button" className={styles.submit} onClick={read} disabled={text.trim() === ''}>Read the bundle</button>
      </div>
    </dialog>
  )
}
