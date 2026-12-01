import styles from './ProtectionNotice.module.css'
/** Which protection survives the machine sleeping and which does not (REQ-REL-013). Shown while exposure is open. */
export function ProtectionNotice() {
  return (
    <p className={styles.notice} role="note">
      <strong>Where protection lives.</strong> A target resting at the broker keeps working if this computer sleeps or loses power. A shield and its stops run in the engine and stop when it does.
    </p>
  )
}
