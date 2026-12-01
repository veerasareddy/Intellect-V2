import type { TradeRow } from '@/data/trades'
import { StorySections } from './StorySections'
import styles from './TradeDetail.module.css'
interface TradeDetailProps { readonly trade: TradeRow | null; readonly tradeText: string; readonly onBack: () => void }
/** One trade: the hero, the journey, the timing and every step. The record comes from the trade's own story. */
export function TradeDetail({ trade, tradeText, onBack }: TradeDetailProps) {
  const back = <button type="button" className={styles.back} onClick={onBack}>← Back to Story</button>
  if (!trade) return <div>{back}<p className={styles.missing} role="alert">Trade “{tradeText}” was not found.</p></div>
  return <div>{back}<StorySections tradeId={trade.trade_id} /></div>
}
