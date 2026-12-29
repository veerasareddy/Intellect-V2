import type { Waiting } from '@/data/config/view'
import styles from './WaitingList.module.css'
/** What is saved and not yet in force, and what it waits for (CR-121). */
export function WaitingList({ waiting }: { readonly waiting: readonly Waiting[] }) {
  if (waiting.length === 0) return null
  return (
    <section className={styles.panel} aria-label="Waiting to take effect">
      <h2 className={styles.title}>Waiting to take effect ({waiting.length})</h2>
      <ul className={styles.list}>
        {waiting.map((w) => <li key={w.id}>{w.label}{w.item_label === null ? '' : ` (${w.item_label})`}: {String(w.in_force)} is in force; {String(w.value)} (version {w.version}) waits for {w.for}.</li>)}
      </ul>
    </section>
  )
}
