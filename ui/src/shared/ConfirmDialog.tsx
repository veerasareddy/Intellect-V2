import { useEffect, useId, useRef } from 'react'
import { useCommandLock } from './locks'
import styles from './ConfirmDialog.module.css'

interface ConfirmDialogProps {
  readonly open: boolean
  readonly title: string
  readonly message: string
  readonly confirmLabel: string
  readonly danger?: boolean
  readonly onConfirm: () => void
  readonly onCancel: () => void
}

/** A modal confirmation on the native <dialog> element: focus is trapped and Esc cancels. */
export function ConfirmDialog({ open, title, message, confirmLabel, danger = false, onConfirm, onCancel }: ConfirmDialogProps) {
  const ref = useRef<HTMLDialogElement>(null)
  const titleId = useId()
  const lock = useCommandLock()
  useEffect(() => {
    const dialog = ref.current
    if (!dialog) return
    if (open && !dialog.open) dialog.showModal()
    if (!open && dialog.open) dialog.close()
  }, [open])

  return (
    <dialog ref={ref} className={styles.dialog} onCancel={(event) => { event.preventDefault(); onCancel() }} aria-labelledby={titleId}>
      <h2 id={titleId} className={styles.title}>{title}</h2>
      <p className={styles.message}>{message}</p>
      <div className={styles.actions}>
        <button type="button" className={styles.cancel} onClick={onCancel}>Cancel</button>
        <button type="button" className={styles.confirm} data-danger={danger} {...lock()} onClick={onConfirm}>{confirmLabel}</button>
      </div>
    </dialog>
  )
}
