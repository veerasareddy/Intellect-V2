import type { Edits, Scalar, SettingField } from '@/data/config/fields'
import { atDefault, currentOf, isEdited, setEdit } from '../logic/edits'
import { Control } from './Control'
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
function Meta({ f, edits, onChange }: { f: SettingField; edits: Edits; onChange: (v: Scalar) => void }) {
  return (
    <span className={styles.meta}>
      <span title="When a saved change takes effect">Takes effect: {f.activation_text}</span>
      {f.kind === 'number' && f.range !== '' ? <span>Allowed: {f.range}</span> : null}
      <span>Default: {f.default_text}</span>
      {atDefault(f, edits) ? null : <button type="button" className={styles.reset} onClick={() => { onChange(f.default) }}>Use the default</button>}
      {isEdited(edits, f.id) ? <button type="button" className={styles.reset} onClick={() => { onChange(f.value) }}>Undo</button> : null}
    </span>
  )
}
/** One setting: its name and one line saying what it does on the left; its control on the right; underneath, when it takes effect, its limits and its default. */
export function FieldRow({ f, edits, problem, where, onEdit }: Props) {
  const value = currentOf(f, edits)
  const edited = isEdited(edits, f.id)
  const change = (v: Scalar): void => { onEdit(setEdit(edits, f, v)) }
  return (
    <div className={styles.row} data-edited={edited} data-error={problem !== null}>
      <div className={styles.text}>
        <span className={styles.label}>{f.label}{where ? <small className={styles.where}>{where}</small> : null}{edited ? <span className={styles.edited}>edited</span> : null}</span>
        <span className={styles.help}>{f.help}</span>
        {f.waiting ? <span className={styles.warn} role="status">Saved as {String(f.waiting.value)}{f.unit === '' ? '' : ` ${f.unit}`}. It takes effect {f.waiting.for}; until then the value above is in force.</span> : null}
        <Meta f={f} edits={edits} onChange={change} />
        {problem ? <span className={styles.problem} role="alert">{problem}</span> : null}
      </div>
      <div className={styles.control}><Control f={f} value={value} invalid={problem !== null} onChange={change} /></div>
    </div>
  )
}
