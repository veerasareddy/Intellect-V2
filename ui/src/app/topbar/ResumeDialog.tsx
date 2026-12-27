// The password that a Resume from HALTED asks for again (REQ-SAF-002, 21 §5). It is held here only
// while this is open.
import { useEffect, useId, useRef, useState, type SubmitEvent } from 'react'
import styles from './TopBar.module.css'

export function ResumeDialog({ onResume, onCancel }: { onResume: (password: string) => void; onCancel: () => void }) {
  const ref = useRef<HTMLDialogElement>(null)
  const titleId = useId()
  const fieldId = useId()
  const [password, setPassword] = useState('')
  useEffect(() => { if (!ref.current?.open) ref.current?.showModal() }, [])
  const submit = (event: SubmitEvent) => {
    event.preventDefault()
    if (password !== '') onResume(password)
  }
  return (
    <dialog ref={ref} className={styles.dialog} aria-labelledby={titleId} onCancel={(event) => { event.preventDefault(); onCancel() }}>
      <form onSubmit={submit}>
        <h2 id={titleId}>Resume trading?</h2>
        <label htmlFor={fieldId}>Type your password again</label>
        <input id={fieldId} type="password" autoComplete="current-password" autoFocus value={password} onChange={(event) => { setPassword(event.target.value) }} />
        <div className={styles.actions}>
          <button type="button" onClick={onCancel}>Cancel</button>
          <button type="submit" disabled={password === ''} title={password === '' ? 'Type your password first.' : undefined}>Resume trading</button>
        </div>
      </form>
    </dialog>
  )
}
