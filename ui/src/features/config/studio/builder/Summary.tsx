import type { Check } from '@/data/studio'
import { barsOf } from './logic/sentence'
import styles from './Builder.module.css'
/** What the engine made of the draft: whether it checks out, each thing to fix with where it is, and, on request, how it reads in plain words and what data it needs. Nothing here is worked out on this screen. */
export function Summary({ check, strike, locate }: { readonly check: Check | null; readonly strike: string; readonly locate: (issue: Check['issues'][number]) => string }) {
  if (check === null) return <p className={styles.hint}>The engine has not checked this yet.</p>
  return (
    <aside className={styles.summary} aria-label="What the engine made of it">
      <div className={styles.chips}>
        <span>{check.conditions} {check.conditions === 1 ? 'condition' : 'conditions'}</span>
        <b data-ok={check.valid}>{check.valid ? '✓ Everything checks out' : `${String(check.issues.length)} ${check.issues.length === 1 ? 'thing' : 'things'} to fix`}</b>
      </div>
      {check.valid ? null : <ul className={styles.fixes} aria-label="To fix">{check.issues.map((i) => <li key={`${i.section ?? ''}:${i.path.join('.')}:${i.code}`}><b>{locate(i)}</b> {i.message}</li>)}</ul>}
      <details className={styles.reading}>
        <summary>How it reads, and the data it needs</summary>
        {check.needs.length === 0 ? null : <p className={styles.needs} aria-label="Data it needs"><b>It needs</b> {check.needs.map((n) => `${n.on === strike ? 'the option strike' : n.on} ${n.frame}: ${barsOf(n.bars)}`).join(' · ')}</p>}
        <pre className={styles.reads} aria-label="Reads as">{check.reads_as}</pre>
      </details>
    </aside>
  )
}
