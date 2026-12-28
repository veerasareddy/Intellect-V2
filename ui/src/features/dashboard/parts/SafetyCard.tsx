import type { Safety, Today } from '@/contract/types'
import { haltText, scopeText } from '@/shared/stopWords'
import { STATE_LINES } from '../logic/words'
import styles from './Board.module.css'
/** Whether every open position has its protective order. A position without one is never shown as safe. */
function Protection({ today }: { readonly today: Today | null }) {
  if (today === null) return <p className={styles.warn}>⚠ Whether every open position is protected is not known.</p>
  const { open_positions: open, protected_positions: covered } = today
  if (open === 0) return <p className={styles.quiet}>No position is open.</p>
  if (covered < open) return <p className={styles.bad} role="alert">⚠ {covered} of {open} open positions are protected. A position without protection is not safe.</p>
  return <p className={styles.quiet}>✓ Every open position is protected ({open}).</p>
}
function Blocks({ safety }: { readonly safety: Safety }) {
  if (safety.blocks.length === 0) return null
  return (
    <ul className={styles.blocks} aria-label="What holds up new entries">
      {safety.blocks.map((block) => (
        <li key={`${block.scope}:${'key' in block ? JSON.stringify(block.key) : ''}:${block.reason_code}`}>
          <b>{scopeText(block)}</b> {block.message} <small>{block.reason_code}</small>
        </li>
      ))}
    </ul>
  )
}
/** Is it safe to trade, and if not, why not: the engine's safety state with every block, its scope and reason, and what is open without protection. Nothing here is worked out by the page. */
export function SafetyCard({ safety, today }: { readonly safety: Safety | null; readonly today: Today | null }) {
  return (
    <section className={styles.safety} data-state={safety?.state ?? 'UNKNOWN'} aria-label="Is it safe to trade">
      <div className={styles.badge}><b role="status">{safety?.state ?? 'NOT KNOWN'}</b><span>safety state</span></div>
      <div className={styles.why}>
        <p>{safety === null ? 'Intellect has not said its safety state. Take it as not safe.' : STATE_LINES[safety.state]}</p>
        {safety?.halt ? <p className={styles.bad}>{haltText(safety.halt)}</p> : null}
        {safety === null ? null : <Blocks safety={safety} />}
        <Protection today={today} />
      </div>
    </section>
  )
}
