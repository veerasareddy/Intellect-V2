import { useShell } from '@/shared/shell'
import styles from './SpreadsLine.module.css'

/** Spreads are owned by the Spreads page (REQ-UI-009): here, one line that links to it. The engine has no spreads yet, so the line has no figure. */
export function SpreadsLine() {
  const { go } = useShell()
  return (
    <div className={styles.line}>
      <span className={styles.name}>SPREADS</span>
      <span>— open</span>
      <span>— closed</span>
      <span className={styles.net}>— realized</span>
      <span>Intellect does not count spreads yet.</span>
      <button type="button" className={styles.link} onClick={() => { go('spread-manager') }}>Open Spreads →</button>
    </div>
  )
}
