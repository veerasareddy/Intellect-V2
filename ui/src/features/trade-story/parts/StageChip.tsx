import type { Trade } from '@/contract/types'
import { stateOf } from '../logic/tradeWords'
import styles from './StageChip.module.css'
export function StageChip({ trade }: { readonly trade: Pick<Trade, 'state'> }) {
  const meta = stateOf(trade)
  return <span className={styles.chip} data-tone={meta.tone}>{meta.label}</span>
}
