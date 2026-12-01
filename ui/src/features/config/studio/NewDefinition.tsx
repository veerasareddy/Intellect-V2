import { useId, useState, type SyntheticEvent } from 'react'
import { createDefinition, type DefinitionKind } from '@/data/studio'
import { failureText } from '@/shared/failureText'
import { useModal } from '@/shared/useModal'
import styles from './Studio.module.css'
const WHAT: Readonly<Record<DefinitionKind, { title: string; hint: string }>> = {
  SCANNER: { title: 'Scanner', hint: 'Fires when your conditions are true. A condition can look at any instrument, the VIX, or the option strike itself, each on its own time frame.' },
  STRATEGY: { title: 'Strategy', hint: 'Listens to scanners and decides how the trade is taken, protected and sized.' },
}
interface Props { readonly kind: DefinitionKind; readonly onClose: () => void; readonly onMade: (id: string) => void }
/** Name a new draft. It runs nothing until it has been checked, previewed and applied. */
export function NewDefinition({ kind, onClose, onMade }: Props) {
  const ref = useModal(true)
  const titleId = useId()
  const [name, setName] = useState('')
  const [problem, setProblem] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const submit = (e: SyntheticEvent): void => {
    e.preventDefault(); setBusy(true); setProblem(null)
    void createDefinition(kind, name).then((r) => { setBusy(false); if (r.ok) onMade(r.data.id); else setProblem(failureText(r.failure)) })
  }
  return (
    <dialog ref={ref} className={styles.dialog} aria-labelledby={titleId} onCancel={(e) => { e.preventDefault(); onClose() }}>
      <form onSubmit={submit}>
        <h2 id={titleId} className={styles.dialogTitle}>New {WHAT[kind].title.toLowerCase()}</h2>
        <p className={styles.note}>{WHAT[kind].hint}</p>
        <label className={styles.field}><span>Name</span><input value={name} maxLength={60} autoComplete="off" placeholder={kind === 'STRATEGY' ? 'New strategy' : 'New scanner'} onChange={(e) => { setName(e.target.value) }} /></label>
        {problem ? <p className={styles.problem} role="alert">{problem}</p> : null}
        <div className={styles.actions}><button type="button" className={styles.quiet} onClick={onClose}>Cancel</button><button type="submit" className={styles.primary} disabled={busy}>Create draft</button></div>
      </form>
    </dialog>
  )
}
