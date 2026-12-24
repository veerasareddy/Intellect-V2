import type { Applied } from '@/data/settings'
import { etClock } from '@/shared/etTime'
import styles from './AppliedReceipt.module.css'
const GROUPS = [
  { state: 'IN_FORCE', title: 'In force now', note: 'The engine uses them the next time it needs them.' },
  { state: 'NEXT_TRADE', title: 'From the next new trade', note: 'Trades already open keep the settings they entered under.' },
  { state: 'WHEN_FLAT', title: 'When no position is open', note: 'They wait until nothing is open, then switch by themselves.' },
  { state: 'AFTER_RESTART', title: 'After a restart', note: 'Saved, but not in force until the engine restarts.' },
  { state: 'SAVED_ONLY', title: 'Saved, not used by the simulator yet', note: 'Kept in the configuration. The simulated engine does not read these; the real engine will.' },
] as const
/** What happened to each change after it was saved, by when it takes effect, and the time the engine confirmed it. Nothing is called active before the engine says so. */
export function AppliedReceipt({ applied, without, onClose }: { applied: Applied; without: string | null; onClose: () => void }) {
  const items = applied.applied ?? []
  return (
    <section className={styles.panel} aria-label="Applied changes">
      <header className={styles.head}>
        <strong>✓ Saved as version {applied.version}{applied.at && without === null ? `, confirmed by the engine at ${etClock(applied.at)}` : ''}{without === null ? '' : `. ${without} is not part of it`}</strong>
        <button type="button" className={styles.close} aria-label="Dismiss" onClick={onClose}>✕</button>
      </header>
      <div className={styles.groups}>
        {GROUPS.map((g) => {
          const mine = items.filter((i) => i.state === g.state)
          return mine.length === 0 ? null : (
            <div key={g.state} className={styles.group} data-state={g.state}>
              <h3>{g.title} <span>({mine.length})</span></h3>
              <ul>{mine.map((i) => <li key={i.id}>{i.label}{i.item_label !== null && !i.label.includes(i.item_label) ? ` (${i.item_label})` : ''}</li>)}</ul>
              <p>{g.note}</p>
            </div>
          )
        })}
      </div>
    </section>
  )
}
