import type { ConfigChecked } from '@/contract/types'
import type { Edits } from '@/data/config/fields'
import type { Names } from '../logic/names'
import styles from './Dialog.module.css'
const EFFECT: Readonly<Record<string, string>> = { NOW: 'At once', NEXT_TRADE: 'Next new trade', NEXT_FLAT: 'When no position is open', RESTART: 'After a restart' }
const DEFINITION_WORDS: Readonly<Record<string, string>> = { DEFINITION_ARCHIVED: 'it is archived', DRAFT_WAITS: 'a draft of it waits' }
interface Props {
  readonly checked: ConfigChecked
  readonly names: Names
  readonly refused: Readonly<Record<string, string>>
  /** Where the owner can correct a value that the check refused: the typed corrections and the way to change one. Null where there is none. */
  readonly correcting: { readonly values: Edits; readonly onChange: (id: string, text: string) => void } | null
}
/** What the change would do, field by field; what asks for the password comes first (CR-122). */
export function ChangeRows({ checked, names, refused, correcting }: Props) {
  const rows = [...checked.fields].sort((a, b) => Number(b.reauth !== null) - Number(a.reauth !== null))
  return (
    <>
      <div className={styles.scroll}>
        <table className={styles.table} aria-label="Changes to save">
          <thead><tr><th scope="col">Setting</th><th scope="col">Now</th><th scope="col">Change to</th><th scope="col">Takes effect</th></tr></thead>
          <tbody>
            {rows.map((r) => {
              const problem = refused[r.field] ?? r.problem
              const fix = problem !== null && correcting !== null ? correcting : null
              return (
                <tr key={r.field} data-error={problem !== null}>
                  <td>{names.label(r.field)}{r.reauth === null ? null : <span className={styles.rowProblem}>Asks for your password</span>}{problem === null ? null : <span className={styles.rowProblem} role="alert">{problem}</span>}</td>
                  <td className={styles.from}>{names.show(r.field, r.old)}</td>
                  <td className={styles.to}>{fix === null ? names.show(r.field, r.new) : <input aria-label={`New value of ${names.label(r.field)}`} value={fix.values[r.field] === undefined ? names.show(r.field, r.new) : String(fix.values[r.field])} onChange={(e) => { fix.onChange(r.field, e.target.value) }} />}</td>
                  <td>{r.takes_effect === null ? '—' : (EFFECT[r.takes_effect] ?? r.takes_effect)}</td>
                </tr>
              )
            })}
          </tbody>
        </table>
      </div>
      {checked.strategies.length === 0 ? null : (
        <>
          <p className={styles.note}>Scanners and strategies in this change:</p>
          <ul className={styles.list} aria-label="Scanners and strategies">
            {checked.strategies.map((s) => <li key={s.id}>{s.id} version {s.version}: {s.refused === null ? 'comes back' : `stays out, ${DEFINITION_WORDS[s.refused] ?? s.refused} (${s.refused})`}{s.reauth === null ? '' : '. Asks for your password'}</li>)}
          </ul>
        </>
      )}
      {checked.left_out.length === 0 ? null : <p className={styles.note}>This build has no setting {checked.left_out.join(', ')}; each keeps its latest value.</p>}
    </>
  )
}
