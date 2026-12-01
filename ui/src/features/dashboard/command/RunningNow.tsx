import { useShell } from '@/shared/shell'
import type { Running } from '../logic/running'
import styles from './Command.module.css'
/** What is running: the active scanners and strategies, one line each, and the way to the Studio to change them. */
export function RunningNow({ running }: { readonly running: Running | null }) {
  const { go } = useShell()
  return (
    <section className={styles.card} aria-label="What is running">
      <header><h2>What is running</h2><button type="button" onClick={() => { go('config', { section: 'studio' }) }}>Open the Studio ›</button></header>
      {running === null ? <p className={styles.quiet} role="status">Reading what is running…</p> : (
        <>
          <p className={styles.sentence}>{running.line}</p>
          {running.active.length === 0 ? null : <ul>{running.active.map((d) => <li key={d.id}><b>{d.name}</b><span>{d.kind_label} · {d.sentence}</span></li>)}</ul>}
          {running.drafts > 0 ? <p className={styles.quiet}>{running.drafts} in draft, running nothing.</p> : null}
        </>
      )}
    </section>
  )
}
