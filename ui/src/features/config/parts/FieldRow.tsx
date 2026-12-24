import { useContext } from 'react'
import type { Edits, Scalar, SettingField } from '@/data/settings'
import { atDefault, currentOf, isEdited, setEdit } from '../logic/edits'
import { Control } from './Control'
import { EngineRowContext } from './engineRow'
import styles from './FieldRow.module.css'
interface Props {
  readonly f: SettingField
  readonly edits: Edits
  readonly problem: string | null
  /** Where the setting lives, shown when it is listed outside its own section (a search). */
  readonly where?: string
  readonly onEdit: (next: Edits) => void
}
/** When a change takes effect, what is allowed, the default, and the two ways back. */
function Meta({ f, edits, locked, onChange }: { f: SettingField; edits: Edits; locked: boolean; onChange: (v: Scalar) => void }) {
  return (
    <span className={styles.meta}>
      <span title="When a saved change takes effect">Takes effect: {f.activation_text}</span>
      {(f.kind === 'number' || f.kind === 'time') && f.range !== '' ? <span>Allowed: {f.range}</span> : null}
      <span>Default: {f.default_text}</span>
      {locked || atDefault(f, edits) ? null : <button type="button" className={styles.reset} onClick={() => { onChange(f.default) }}>Use the default</button>}
      {isEdited(edits, f.id) ? <button type="button" className={styles.reset} onClick={() => { onChange(f.value) }}>Undo</button> : null}
    </span>
  )
}
/** One setting: its name and one line saying what it does on the left; its control on the right; underneath, when it takes effect, its limits and its default. */
export function FieldRow({ f, edits, problem, where, onEdit }: Props) {
  const value = currentOf(f, edits)
  const edited = isEdited(edits, f.id)
  const change = (v: Scalar): void => { onEdit(setEdit(edits, f, v)) }
  const engine = useContext(EngineRowContext)
  const held = engine?.id === f.id ? engine : null
  const locked = held?.locked ?? false
  return (
    <div className={styles.row} data-edited={edited} data-error={problem !== null}>
      <div className={styles.text}>
        <span className={styles.label}>{f.label}{where ? <small className={styles.where}>{where}</small> : null}{edited ? <span className={styles.edited}>edited</span> : null}</span>
        <span className={styles.help}>{f.help}</span>
        <Meta f={f} edits={edits} locked={locked} onChange={change} />
        {held ? <span className={styles[held.note.tone]} role="status">{held.note.text}</span> : null}
        {held?.retry ? <button type="button" className={styles.reset} onClick={held.retry}>Try again</button> : null}
        {problem ? <span className={styles.problem} role="alert">{problem}</span> : null}
      </div>
      <div className={styles.control}><Control f={f} value={value} invalid={problem !== null} disabled={locked} onChange={change} /></div>
    </div>
  )
}
