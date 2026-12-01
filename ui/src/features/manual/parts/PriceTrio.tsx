import type { OptionView, Preflight } from '@/data/manual'
import { dollars } from '../logic/format'
import styles from './PriceTrio.module.css'
interface TrioProps { readonly option: OptionView | null; readonly resolved: Preflight['resolved'] | null; readonly currency: string; readonly market: boolean; readonly entryLabel: string }
/** BID, then the ENTRY price the order will be sent at, then the TARGET it will sell at (REQ-UI-017). Only the numbers change as the market moves. */
export function PriceTrio({ option, resolved, currency, market, entryLabel }: TrioProps) {
  return (
    <div className={styles.trio} aria-label="Bid, entry and target">
      <div className={styles.card} data-kind="bid"><span>BID</span><strong>{option ? option.bid.toFixed(2) : '—'}</strong><small>{option ? `ask ${option.ask.toFixed(2)} · mid ${option.mid.toFixed(2)}` : 'no contract'}</small></div>
      <span className={styles.arrow} aria-hidden="true">→</span>
      <div className={styles.card} data-kind="entry"><span>ENTRY</span><strong>{resolved ? Number(resolved.price).toFixed(2) : '—'}</strong><small>{market ? 'at market' : entryLabel}</small></div>
      <span className={styles.arrow} aria-hidden="true">→</span>
      <div className={styles.card} data-kind="target"><span>TARGET</span><strong>{resolved?.target_px ? Number(resolved.target_px).toFixed(2) : '—'}</strong><small>{resolved?.target_gain ? `+${dollars(resolved.target_gain, currency)}` : 'no target'}</small></div>
    </div>
  )
}
