import type { Portfolio } from '@/data/portfolio'
import { formatMoney } from '@/shared/money'
import { useShell } from '@/shared/shell'
import { pnlTone } from '@/shared/tone'
import styles from './SpreadsLine.module.css'
/** Spreads are owned by the Spreads page (REQ-UI-009): here, one line that says what is there and links to it. */
export function SpreadsLine({ spreads, currency }: { spreads: Portfolio['spreads']; currency: string }) {
  const { go } = useShell()
  return (
    <div className={styles.line}>
      <span className={styles.name}>SPREADS</span>
      <span>{spreads.open} open</span>
      <span>{spreads.closed} closed</span>
      <span className={styles.net} data-tone={pnlTone(spreads.net_pnl)}>{formatMoney(spreads.net_pnl, currency, { sign: true })} realized</span>
      <button type="button" className={styles.link} onClick={() => { go('spread-manager') }}>Open Spreads →</button>
    </div>
  )
}
