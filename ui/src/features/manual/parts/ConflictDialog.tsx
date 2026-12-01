import { useEffect, useId, useRef } from 'react'
import type { Conflict } from '../useSwitch'
import styles from './SmallDialog.module.css'
/** The switch is refused while the instrument on screen has open exposure (REQ-UI-022): it lists what is in the way and lets the owner switch anyway. */
export function ConflictDialog({ conflict, busy, onConfirm, onCancel }: { conflict: Conflict | null; busy: boolean; onConfirm: () => void; onCancel: () => void }) {
  const ref = useRef<HTMLDialogElement>(null)
  const titleId = useId()
  useEffect(() => {
    const dialog = ref.current
    if (!dialog) return
    if (conflict && !dialog.open) dialog.showModal()
    if (!conflict && dialog.open) dialog.close()
  }, [conflict])
  return (
    <dialog ref={ref} className={styles.dialog} aria-labelledby={titleId} onCancel={(e) => { e.preventDefault(); onCancel() }}>
      <h2 id={titleId} className={styles.title}>Switch to {conflict?.to ?? ''}?</h2>
      <p className={styles.text}>{conflict?.previous ?? ''} still has open exposure. Switching does not close it: positions stay open and keep their protection, and you can manage them from Positions.</p>
      <ul className={styles.list}>
        {(conflict?.positions ?? []).map((p, i) => <li key={`${p}:${String(i)}`}>Open position: {p}</li>)}
        {conflict && conflict.working_orders > 0 ? <li>{conflict.working_orders} working {conflict.working_orders === 1 ? 'order' : 'orders'}</li> : null}
      </ul>
      <div className={styles.actions}>
        <button type="button" className={styles.cancel} onClick={onCancel} disabled={busy}>Stay on {conflict?.previous ?? ''}</button>
        <button type="button" className={styles.primary} onClick={onConfirm} disabled={busy}>Switch anyway</button>
      </div>
    </dialog>
  )
}
