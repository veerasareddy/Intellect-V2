import type { Wealth } from '@/data/wealth'
import { Panel } from '@/shared/Panel'
import { JOURNEY_TEXT } from '../logic/format'
import styles from './JourneyPanel.module.css'
/** Where the plan stands. A state is named only when postings alone prove it; otherwise the page says it is not claiming one. */
export function JourneyPanel({ w }: { w: Wealth }) {
  const state = w.journey.state
  return (
    <Panel title="Journey state">
      <div className={styles.state} data-claimed={state !== null}>{state === null ? 'No state claimed' : (JOURNEY_TEXT[state] ?? state)}</div>
      <p className={styles.detail}>{w.journey.detail}</p>
      <p className={styles.promise}>The plan is tracked to the cent. It promises arithmetic, never profit.</p>
    </Panel>
  )
}
