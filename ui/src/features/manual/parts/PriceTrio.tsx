import type { ChainOption, Preflight } from '@/contract/types'
import { written } from '@/shared/decimal'
import { money, price } from '@/shared/positions/words'
import type { EntryKey } from '../logic/ticket'
import styles from './PriceTrio.module.css'

const ENTRY_WORDS: Readonly<Record<EntryKey, string>> = { ASK: 'limit at the ask', MID: 'limit at the mid', BID: 'limit at the bid', CUSTOM: 'your price' }

interface TrioProps { readonly option: ChainOption | null; readonly entry: string | null; readonly entryKey: EntryKey; readonly summary: Preflight['summary'] | null }

/** BID, then the ENTRY price the order will be sent at, then the TARGET it will sell at (REQ-UI-017). The target is the engine's. */
export function PriceTrio({ option, entry, entryKey, summary }: TrioProps) {
  return (
    <div className={styles.trio} aria-label="Bid, entry and target">
      <div className={styles.card} data-kind="bid"><span>BID</span><strong>{written(option?.bid ?? null)}</strong><small>{option ? `ask ${written(option.ask)} · mid ${written(option.mid)}` : 'no contract'}</small></div>
      <span className={styles.arrow} aria-hidden="true">→</span>
      <div className={styles.card} data-kind="entry"><span>ENTRY</span><strong>{written(entry)}</strong><small>{ENTRY_WORDS[entryKey]}</small></div>
      <span className={styles.arrow} aria-hidden="true">→</span>
      <div className={styles.card} data-kind="target"><span>TARGET</span><strong>{price(summary?.target_px ?? null)}</strong><small>{summary?.target_gain ? money(summary.target_gain, { sign: true }) : '—'}</small></div>
    </div>
  )
}
