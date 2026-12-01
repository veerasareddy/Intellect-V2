import type { OpenSpread } from '@/data/spreads'
import { FlashPrice } from '@/shared/FlashPrice'
import styles from './LegChips.module.css'
/** Each leg on the spread's line: short or long, its strike, and its live bid and ask, which update in place and flash softly when they move. */
export function LegChips({ legs }: { legs: OpenSpread['legs'] }) {
  return (
    <span className={styles.legs}>
      {legs.map((l) => (
        <span key={l.contract_id} className={styles.leg} data-side={l.side} title={`${l.side === 'SELL' ? 'Short' : 'Long'} ${l.label}`}>
          {l.short}<FlashPrice value={l.bid} kind="bid" watch inline /><span className={styles.slash}>/</span><FlashPrice value={l.ask} kind="ask" watch inline />
        </span>
      ))}
    </span>
  )
}
