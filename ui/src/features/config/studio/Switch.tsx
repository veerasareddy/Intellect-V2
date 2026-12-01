import styles from './Studio.module.css'
/** An on/off switch that says what it will do when pressed: "Pause SPX strikes" while it is on, "Resume SPX strikes" while it is off. */
export function Switch({ on, name, busy, onToggle }: { readonly on: boolean; readonly name: string; readonly busy: boolean; readonly onToggle: () => void }) {
  return (
    <button type="button" role="switch" aria-checked={on} aria-label={`${on ? 'Pause' : 'Resume'} ${name}`} className={styles.switch} disabled={busy} onClick={onToggle}>
      <span aria-hidden="true" />
    </button>
  )
}
