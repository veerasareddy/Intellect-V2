import type { PreflightCheck, ShownReason } from '@/contract/types'
import { CHECK_NAMES } from '../logic/checks'
import type { CheckState } from '../usePreflight'
import parts from './TicketParts.module.css'
import styles from './ChecksList.module.css'

const ICON = { PASS: '✓', WARN: '!', FAIL: '✕' } as const

function Item({ result, label, detail }: { readonly result: keyof typeof ICON; readonly label: string; readonly detail: string | null }) {
  return (
    <li data-result={result}>
      <span className={styles.icon} aria-hidden="true">{ICON[result]}</span>
      <span><strong>{label}</strong>{detail === null ? null : <em>{detail}</em>}<span className={styles.sr}> {result}</span></span>
    </li>
  )
}

const failed = (checks: readonly PreflightCheck[]) => checks.flatMap((c) => (c.result === 'FAIL' ? [c] : []))

function Loud({ checks, warnings }: { readonly checks: readonly PreflightCheck[]; readonly warnings: readonly ShownReason[] }) {
  if (failed(checks).length + warnings.length === 0) return null
  return (
    <ul className={styles.list} aria-label="Checks needing attention">
      {failed(checks).map((c) => <Item key={c.name} result="FAIL" label={CHECK_NAMES[c.name]} detail={c.message} />)}
      {warnings.map((w) => <Item key={w.reason_code} result="WARN" label="Warning" detail={w.message} />)}
    </ul>
  )
}

const waiting = (state: CheckState): string => (state.status === 'failed' ? state.message : state.status === 'checking' ? 'Checking the order…' : 'Checks appear once the ticket is complete.')

/**
 * Every pre-flight check, inline, in the order the engine gives them (REQ-UI-018). One that fails or warns is shown at once, with a
 * sentence saying why. The ones that pass are one click away, so the BUY button stays in view.
 */
export function ChecksList({ state, old }: { readonly state: CheckState; readonly old: boolean }) {
  if (state.status !== 'ready') return <div className={parts.section}><span className={parts.label}>Checks</span><p className={parts.hint} role="status">{waiting(state)}</p></div>
  const { checks, warnings } = state.result
  const passed = checks.filter((c) => c.result === 'PASS')
  const all = passed.length === checks.length
  return (
    <div className={parts.section}>
      <span className={parts.label}>Checks</span>
      {old ? <p className={parts.problem} role="status">These checks are old. A new one has not been answered.</p> : null}
      <Loud checks={checks} warnings={warnings} />
      <details className={styles.details}>
        <summary>{all ? `All ${String(checks.length)} checks pass` : `${String(passed.length)} more ${passed.length === 1 ? 'check passes' : 'checks pass'}`}</summary>
        <ul className={styles.list} aria-label="Checks that pass">{passed.map((c) => <Item key={c.name} result="PASS" label={CHECK_NAMES[c.name]} detail={null} />)}</ul>
      </details>
    </div>
  )
}
