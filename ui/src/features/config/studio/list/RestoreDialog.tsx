import { useId, useState, type SyntheticEvent } from 'react'
import type { DefinitionRow } from '@/contract/types'
import { useCommandLock } from '@/shared/locks'
import { useModal } from '@/shared/useModal'
import styles from '../Studio.module.css'
import { restore } from './logic/actions'
import type { Studio } from './logic/store'
import { plainName } from './logic/view'
import { useAlive } from './useAlive'

interface Props { readonly studio: Studio; readonly row: DefinitionRow; readonly disabled: boolean; readonly onClose: () => void }

/** Restoring asks for the password. It is let go of with every answer and kept nowhere. */
export function RestoreDialog({ studio, row, disabled, onClose }: Props) {
  const ref = useModal(true)
  const titleId = useId()
  const [password, setPassword] = useState('')
  const [problem, setProblem] = useState<string | null>(null)
  const alive = useAlive()
  const lock = useCommandLock()
  const submit = (e: SyntheticEvent): void => {
    e.preventDefault()
    setProblem(null)
    void restore(studio, row.id, password).then((outcome) => {
      // Once the dialog is gone, what was said stays at the definition.
      if (outcome === null || !alive.current) return
      setPassword('')
      if (outcome.ok) { onClose(); return }
      setProblem(outcome.text)
      studio.dismiss(row.id)
    })
  }
  return (
    <dialog ref={ref} className={styles.dialog} aria-labelledby={titleId} onCancel={(e) => { e.preventDefault(); onClose() }}>
      <form onSubmit={submit}>
        <h2 id={titleId} className={styles.dialogTitle}>Restore {plainName(row.name)}?</h2>
        <p className={styles.note}>It comes back as a new draft. It runs nothing until it is checked, previewed and applied.</p>
        <label className={styles.field}><span>Your password</span><input type="password" value={password} autoComplete="current-password" onChange={(e) => { setPassword(e.target.value) }} /></label>
        {problem === null ? null : <p className={styles.problem} role="alert">{problem}</p>}
        <div className={styles.actions}>
          <button type="button" className={styles.quiet} onClick={onClose}>Cancel</button>
          <button type="submit" className={styles.primary} {...lock(disabled || password === '', password === '' ? 'Type your password first.' : undefined)}>Restore</button>
        </div>
      </form>
    </dialog>
  )
}
