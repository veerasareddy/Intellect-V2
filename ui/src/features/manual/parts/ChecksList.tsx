import type { PreflightCheck } from '@/data/manual'
import type { PreflightState } from '../usePreflight'
import parts from './TicketParts.module.css'
import styles from './ChecksList.module.css'
const ICON = { PASS: '✓', WARN: '!', FAIL: '✕' } as const
function Item({ c }: { c: PreflightCheck }) {
  return (
    <li data-result={c.result}>
      <span className={styles.icon} aria-hidden="true">{ICON[c.result]}</span>
      <span><strong>{c.label}</strong>{c.result === 'PASS' ? null : <em>{c.detail}</em>}<span className={styles.sr}> {c.result}</span></span>
    </li>
  )
}
/**
 * Every pre-flight check, inline, in the order they are applied (REQ-UI-018). A check that warns or fails is shown at once, with a
 * sentence saying why. The ones that pass are one click away, so the BUY button stays in view.
 */
export function ChecksList({ state }: { state: PreflightState }) {
  if (state.status !== 'ready') return <div className={parts.section}><span className={parts.label}>Checks</span><p className={parts.hint} role="status">{state.status === 'failed' ? state.message : state.status === 'checking' ? 'Checking the order…' : 'Checks appear once the ticket is complete.'}</p></div>
  const checks = state.result.checks
  const loud = checks.filter((c) => c.result !== 'PASS')
  const passed = checks.length - loud.length
  return (
    <div className={parts.section}>
      <span className={parts.label}>Checks</span>
      {loud.length > 0 ? <ul className={styles.list} aria-label="Checks needing attention">{loud.map((c) => <Item key={c.name} c={c} />)}</ul> : null}
      <details className={styles.details}>
        <summary>{loud.length === 0 ? `All ${String(checks.length)} checks pass` : `${String(passed)} more ${passed === 1 ? 'check passes' : 'checks pass'}`}</summary>
        <ul className={styles.list} aria-label="Checks that pass">{checks.filter((c) => c.result === 'PASS').map((c) => <Item key={c.name} c={c} />)}</ul>
      </details>
    </div>
  )
}
