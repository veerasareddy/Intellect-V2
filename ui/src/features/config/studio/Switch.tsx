import { useCommandLock } from '@/shared/locks'
import styles from './Studio.module.css'

/**
 * An on/off switch that says what it will do when pressed: "Pause SPX strikes" while it is on,
 * "Resume SPX strikes" while it is off. While busy it takes no press and keeps the focus.
 */
export function Switch({ on, name, busy, onToggle }: { readonly on: boolean; readonly name: string; readonly busy: boolean; readonly onToggle: () => void }) {
  const { disabled, title } = useCommandLock()(busy)
  return (
    <button type="button" role="switch" aria-checked={on} aria-label={`${on ? 'Pause' : 'Resume'} ${name}`} className={styles.switch} aria-disabled={disabled || undefined} title={title} onClick={() => { if (!disabled) onToggle() }}>
      <span aria-hidden="true" />
    </button>
  )
}
