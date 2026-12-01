import styles from './SimulatedBanner.module.css'

/** The exact wording is fixed by REQ-UI-005. */
const SIMULATED_TEXT = 'SIMULATED DATA — NO LIVE TRADING / NO MESSAGES SENT'

/** Permanent notice shown on every screen while the data is simulated. Never dismissible. */
export function SimulatedBanner() {
  return <div className={styles.banner} role="note" aria-label="Simulated data notice">{SIMULATED_TEXT}</div>
}
