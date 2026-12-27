import { useEffect, useRef, type ReactNode } from 'react'
import styles from './Drawer.module.css'
interface DrawerProps { readonly open: boolean; readonly title: string; readonly onClose: () => void; readonly children: ReactNode }
/** A panel that slides in from the right on the native <dialog>: focus is trapped, Esc and the backdrop close it. */
export function Drawer({ open, title, onClose, children }: DrawerProps) {
  const ref = useRef<HTMLDialogElement>(null)
  useEffect(() => {
    const dialog = ref.current
    if (!dialog) return
    if (open && !dialog.open) dialog.showModal()
    if (!open && dialog.open) dialog.close()
  }, [open])
  return (
    <dialog ref={ref} className={styles.drawer} aria-label={title} onCancel={(event) => { event.preventDefault(); onClose() }}
      onClick={(event) => { if (event.target === ref.current) onClose() }}>
      <header className={styles.head}>
        <h2 className={styles.title}>{title}</h2>
        <button type="button" className={styles.close} aria-label="Close" onClick={onClose}>✕</button>
      </header>
      <div className={styles.body} tabIndex={0} role="group" aria-label={`${title}, contents`}>{open ? children : null}</div>
    </dialog>
  )
}
