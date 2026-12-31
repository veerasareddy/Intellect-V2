import { useShell } from '@/shared/shell'
import styles from './SpreadLine.module.css'

/** Spreads live on their own page (REQ-UI-009). The engine holds none yet, so no number is given: one line goes there. */
export function SpreadLine() {
  const { go } = useShell()
  return (
    <p className={styles.line}>
      <span>Spreads</span> — open
      <button type="button" onClick={() => { go('spread-manager') }}>Open Spreads →</button>
    </p>
  )
}
