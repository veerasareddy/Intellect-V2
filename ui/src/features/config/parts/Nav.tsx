import type { Settings } from '@/data/settings'
import styles from './Nav.module.css'
interface Props { readonly groups: Settings['groups']; readonly current: string; readonly pending: Readonly<Record<string, number>>; readonly onPick: (key: string) => void }
/** The sections, under Connections, Trading and System. A number on a section is how many unsaved edits it has. */
export function Nav({ groups, current, pending, onPick }: Props) {
  return (
    <nav className={styles.nav} aria-label="Settings sections">
      {groups.map((g) => (
        <div key={g.key} className={styles.group}>
          <h2 className={styles.heading}>{g.label}</h2>
          {g.sections.map((s) => (
            <button key={s.key} type="button" className={styles.item} aria-current={current === s.key ? 'page' : undefined} onClick={() => { onPick(s.key) }}>
              <span className={styles.icon} aria-hidden="true">{s.icon}</span>
              <span className={styles.name}>{s.label}<small>{s.total} settings</small></span>
              {(pending[s.key] ?? 0) > 0 ? <span className={styles.badge} aria-label={`${String(pending[s.key])} unsaved`}>{pending[s.key]}</span> : null}
            </button>
          ))}
        </div>
      ))}
      <div className={styles.group}>
        <h2 className={styles.heading}>Scanners & strategies</h2>
        <button type="button" className={styles.item} aria-current={current === 'studio' ? 'page' : undefined} onClick={() => { onPick('studio') }}>
          <span className={styles.icon} aria-hidden="true">🧪</span>
          <span className={styles.name}>Scanner & Strategy Studio<small>create, edit, preview, apply, pause</small></span>
        </button>
      </div>
    </nav>
  )
}
