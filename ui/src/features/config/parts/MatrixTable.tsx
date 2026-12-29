import type { Edits, Scalar, SettingField } from '@/data/config/fields'
import { currentOf, isEdited, setEdit } from '../logic/edits'
import type { Row, Table } from '../logic/sections'
import { Control } from './Control'
import styles from './MatrixTable.module.css'
interface Props { readonly table: Table; readonly rows: readonly Row[]; readonly edits: Edits; readonly problems: Readonly<Record<string, string>>; readonly onEdit: (next: Edits) => void }
function Cell({ f, edits, problem, onEdit }: { f: SettingField; edits: Edits; problem: string | null; onEdit: (next: Edits) => void }) {
  const change = (v: Scalar): void => { onEdit(setEdit(edits, f, v)) }
  const edited = isEdited(edits, f.id)
  return (
    <td className={styles.cell} data-edited={edited} data-error={problem !== null}>
      <Control f={f} value={currentOf(f, edits)} invalid={problem !== null} compact onChange={change} />
      {edited ? <button type="button" className={styles.undo} aria-label={`Undo ${f.label}`} title={`Back to ${String(f.value) === '' ? '—' : String(f.value)}`} onClick={() => { change(f.value) }}>↺</button> : null}
      {problem ? <span className={styles.problem} role="alert">{problem}</span> : null}
    </td>
  )
}
/** Settings that repeat for each instrument, shield, broker or structure: a row for each setting, a column for each item, so one glance compares them all. */
export function MatrixTable({ table, rows, edits, problems, onEdit }: Props) {
  return (
    <div className={styles.wrap}>
      <table className={styles.table} aria-label={`Settings by ${table.kind.toLowerCase()}`}>
        <thead><tr><th scope="col">{table.kind === 'Instrument' ? 'By instrument' : `By ${table.kind.toLowerCase()}`}</th>{table.columns.map((c) => <th key={c.item} scope="col">{c.label}</th>)}</tr></thead>
        <tbody>
          {rows.map((r) => {
            const first = [...r.cells.values()][0]
            return (
              <tr key={r.template}>
                <th scope="row" className={styles.name}><span>{r.label}</span><small>{r.help}</small><small className={styles.when}>Takes effect: {first?.activation_text ?? ''}{first && first.range !== '' && first.kind === 'number' ? ` · Allowed: ${first.range}` : ''}</small></th>
                {table.columns.map((c) => { const f = r.cells.get(c.item); return f ? <Cell key={c.item} f={f} edits={edits} problem={problems[f.id] ?? null} onEdit={onEdit} /> : <td key={c.item} className={styles.none}>—</td> })}
              </tr>
            )
          })}
        </tbody>
      </table>
    </div>
  )
}
