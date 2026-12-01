import type { ReactNode } from 'react'
import { ConfirmDialog } from '@/shared/ConfirmDialog'
import type { Verdict } from '../logic/verdict'
import type { useKillSwitch } from './useKillSwitch'
import styles from './Command.module.css'
interface Props {
  readonly verdict: Verdict
  /** The environment and Dry Run, in words: PAPER, LIVE, DRY RUN. */
  readonly mode: string
  readonly killSwitch: boolean | null
  readonly kill: ReturnType<typeof useKillSwitch>
  /** The feeds strip, shown under "What was checked". */
  readonly checked: ReactNode
}
const DIALOG = {
  engage: { title: 'Engage the kill switch?', message: 'New entries stop at once. Exits, cancels and protection keep working. You can release it at any time.', confirm: 'Engage kill switch' },
  release: { title: 'Release the kill switch?', message: 'New entries may start again once everything else is ready.', confirm: 'Release kill switch' },
} as const
/** Is it safe to trade, and if not, why not: one verdict, each thing that holds up entries with what it holds up, the mode, the kill switch, and the checks behind it folded under. */
export function VerdictCard({ verdict, mode, killSwitch, kill, checked }: Props) {
  const dialog = kill.asking === null ? null : DIALOG[kill.asking]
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
      <div className={styles.kill}>
        <span className={styles.killState} data-on={killSwitch === true}>Kill switch {killSwitch === null ? 'not known' : killSwitch ? 'ON' : 'off'}</span>
        {killSwitch === null ? null : <button type="button" disabled={kill.busy} data-on={killSwitch} onClick={() => { kill.ask(killSwitch ? 'release' : 'engage') }}>{killSwitch ? 'Release kill switch' : 'Engage kill switch'}</button>}
        <small>Stops new entries. Exits and cancels keep working.</small>
        {kill.problem ? <p className={styles.problem} role="alert">{kill.problem}</p> : null}
      </div>
      <details className={styles.checked}><summary>What was checked</summary>{checked}</details>
      {dialog === null ? null : <ConfirmDialog open title={dialog.title} message={dialog.message} confirmLabel={dialog.confirm} danger={kill.asking === 'engage'} onConfirm={kill.confirm} onCancel={kill.cancel} />}
    </section>
  )
}
