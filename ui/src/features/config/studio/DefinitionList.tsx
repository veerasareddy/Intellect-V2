import type { DefinitionRow } from '@/data/studio'
import { StateBadge } from './StateBadge'
import { Switch } from './Switch'
import styles from './Studio.module.css'
interface Props {
  readonly label: string
  readonly rows: readonly DefinitionRow[]
  readonly busy: string | null
  readonly onOpen: (id: string) => void
  readonly onToggle: (row: DefinitionRow) => void
}
const switchable = (d: DefinitionRow): boolean => d.state === 'ACTIVE' || d.state === 'PAUSED'
/** The scanners or the strategies, one line each: a switch, the name with what it does in one sentence, its state, and Edit. */
export function DefinitionList({ label, rows, busy, onOpen, onToggle }: Props) {
  return (
    <ul className={styles.list} aria-label={label}>
      {rows.length === 0 ? <li className={styles.empty}>Nothing matches. Clear the search or choose All.</li> : rows.map((d) => (
        <li key={d.id} className={styles.item} data-state={d.state}>
          {switchable(d) ? <Switch on={d.state === 'ACTIVE'} name={d.name} busy={busy === d.id} onToggle={() => { onToggle(d) }} /> : <span className={styles.noSwitch} aria-hidden="true" />}
          <button type="button" className={styles.main} onClick={() => { onOpen(d.id) }}>
            <strong>{d.name}</strong>
            <span>{d.sentence}</span>
          </button>
          {d.has_draft && d.state !== 'DRAFT' ? <span className={styles.edited} title="A draft is being edited beside it. What runs stays as it was until the draft is applied.">Edited draft</span> : null}
          <StateBadge state={d.state} />
          <span className={styles.edit} aria-hidden="true">Edit ›</span>
        </li>
      ))}
    </ul>
  )
}
