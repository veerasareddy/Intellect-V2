import type { Edits, SettingField } from '@/data/config/fields'
import type { Settings } from '@/data/config/view'
import { FieldRow } from './FieldRow'
import styles from './Results.module.css'
interface Props { readonly query: string; readonly matches: readonly SettingField[]; readonly groups: Settings['groups']; readonly edits: Edits; readonly problems: Readonly<Record<string, string>>; readonly onEdit: (next: Edits) => void; readonly onOpen: (section: string) => void }
/** What a search found, each setting with the section it lives in. Edit it here, or open its section. */
export function Results({ query, matches, groups, edits, problems, onEdit, onOpen }: Props) {
  const label = (key: string): string => groups.flatMap((g) => g.sections).find((s) => s.key === key)?.label ?? key
  return (
    <section className={styles.results} aria-label="Search results">
      <h2 className={styles.title}>{matches.length === 0 ? `Nothing matches “${query}”` : `${String(matches.length)} ${matches.length === 1 ? 'setting matches' : 'settings match'} “${query}”`}</h2>
      {matches.length === 0 ? <p className={styles.hint}>Try fewer words, or a setting's id such as risk.max_open_positions.</p> : null}
      {matches.map((f) => (
        <div key={f.id} className={styles.match}>
          <FieldRow f={f} edits={edits} problem={problems[f.id] ?? null} where={`${label(f.section)}${f.item_label === null ? '' : ` · ${f.item_label}`}`} onEdit={onEdit} />
          <button type="button" className={styles.open} onClick={() => { onOpen(f.section) }}>Open {label(f.section)}</button>
        </div>
      ))}
    </section>
  )
}
