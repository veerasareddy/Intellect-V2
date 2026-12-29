import type { Receipt, When } from '../logic/receipt'
import styles from './AppliedReceipt.module.css'
const GROUPS: readonly { readonly state: When; readonly title: string; readonly note: string }[] = [
  { state: 'IN_FORCE', title: 'In force now', note: 'The engine uses them the next time it needs them.' },
  { state: 'NEXT_TRADE', title: 'From the next new trade', note: 'Trades already open keep the settings they entered under.' },
  { state: 'WHEN_FLAT', title: 'When no position is open', note: 'They wait until nothing is open, then switch by themselves.' },
  { state: 'AFTER_RESTART', title: 'After a restart', note: 'Saved, but not in force until the engine restarts.' },
]
interface Props { readonly receipt: Receipt; readonly label: (id: string) => string; readonly onClose: () => void }
/** What happened to each change after it was saved, by when it takes effect. Nothing is called active before the engine says so. */
export function AppliedReceipt({ receipt, label, onClose }: Props) {
  return (
    <section className={styles.panel} aria-label="Applied changes">
      <header className={styles.head}>
        <strong>✓ Saved as version {receipt.version}, confirmed by the engine</strong>
        <button type="button" className={styles.close} aria-label="Dismiss" onClick={onClose}>✕</button>
      </header>
      <div className={styles.groups}>
        {GROUPS.map((g) => {
          const mine = receipt.items.filter((i) => i.state === g.state)
          return mine.length === 0 ? null : (
            <div key={g.state} className={styles.group} data-state={g.state}>
              <h3>{g.title} <span>({mine.length})</span></h3>
              <ul>{mine.map((i) => <li key={i.id}>{label(i.id)}</li>)}</ul>
              <p>{g.note}</p>
            </div>
          )
        })}
      </div>
    </section>
  )
}
