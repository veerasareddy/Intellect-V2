import { useShell } from '@/shared/shell'
import styles from './SpreadLine.module.css'
/** Spreads live on their own page (REQ-UI-009). Here, one line says whether any are open and goes there. */
export function SpreadLine({ open }: { open: number }) {
  const { go } = useShell()
  return (
    <p className={styles.line}>
      <span>Spreads</span> {open === 0 ? 'none open' : `${String(open)} open`}
      <button type="button" onClick={() => { go('spread-manager') }}>Open Spreads →</button>
    </p>
  )
}
