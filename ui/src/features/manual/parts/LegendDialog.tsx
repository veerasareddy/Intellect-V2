import { useEffect, useId, useRef } from 'react'
import { LEGEND } from '../logic/keymap'
import styles from './SmallDialog.module.css'
/** Every key on this page, and what it does. Keys are off while typing in a field. */
export function LegendDialog({ open, onClose }: { open: boolean; onClose: () => void }) {
  const ref = useRef<HTMLDialogElement>(null)
  const titleId = useId()
  useEffect(() => {
    const dialog = ref.current
    if (!dialog) return
    if (open && !dialog.open) dialog.showModal()
    if (!open && dialog.open) dialog.close()
  }, [open])
  return (
    <dialog ref={ref} className={styles.dialog} aria-labelledby={titleId} onCancel={(e) => { e.preventDefault(); onClose() }}>
      <h2 id={titleId} className={styles.title}>Keyboard shortcuts</h2>
      <dl className={styles.keys}>{LEGEND.map(([key, what]) => <div key={key}><dt><kbd>{key}</kbd></dt><dd>{what}</dd></div>)}</dl>
      <p className={styles.text}>Keys are off while you type in a field, and while a confirmation is open.</p>
      <div className={styles.actions}><button type="button" className={styles.primary} onClick={onClose}>Close</button></div>
    </dialog>
  )
}
