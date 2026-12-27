import type { ReactNode } from 'react'
import type { Verdict } from '../logic/verdict'
import styles from './Command.module.css'
interface Props {
  readonly verdict: Verdict
  /** How fresh the figures behind the verdict are. */
  readonly mode: string
  /** The feeds strip, shown under "What was checked". */
  readonly checked: ReactNode
}
/** Is it safe to trade, and if not, why not: one verdict, each thing that holds up entries with what it holds up, and the checks behind it folded under. The environment and the kill switch are in the top bar. */
export function VerdictCard({ verdict, mode, checked }: Props) {
  return (
    <section className={styles.verdict} data-kind={verdict.kind} aria-label="Is it safe to trade">
      <div className={styles.badge}><b role="status">{verdict.headline}</b><span>{mode}</span></div>
      <div className={styles.why}>
        <p>{verdict.lead}</p>
        {verdict.blockers.length === 0 ? null : (
          <ul aria-label="What holds up new entries">
            {verdict.blockers.map((b) => <li key={`${b.label}:${b.text}`}><b>{b.label}</b> {b.text}<small>holds up {b.scope}</small></li>)}
          </ul>
        )}
        {verdict.attention.length === 0 ? null : <ul className={styles.attention} aria-label="Needs attention">{verdict.attention.map((a) => <li key={a}>⚠ {a}</li>)}</ul>}
      </div>
      <details className={styles.checked}><summary>What was checked</summary>{checked}</details>
    </section>
  )
}
