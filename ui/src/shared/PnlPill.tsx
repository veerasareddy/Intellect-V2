import { pnlTone } from './tone'
import styles from './PnlPill.module.css'
/** A trade result. Zero is shown plainly, not in green: it is neither a win nor a loss. */
export function PnlPill({ pnl, text }: { pnl: number | null | undefined; text: string }) {
  return <span className={styles.pill} data-tone={pnlTone(pnl)}>{text}</span>
}
