import type { Intel } from '@/data/intel'
import { useCssVar } from '@/shared/useCssVar'
import { along, leanChip, level, percent, plusMinus } from '../logic/format'
import { Figure, IntelCard } from './IntelCard'
import styles from './Cards.module.css'
function Prior({ at }: { readonly at: number }) {
  const ref = useCssVar<HTMLSpanElement>('--at', `${String(along(at))}%`)
  return <span ref={ref} className={styles.prior} title="The prior close" />
}
function Range({ move }: { readonly move: Intel['move'] }) {
  return (
    <div className={styles.range} role="img" aria-label={`Spot ${level(move.spot)} in the middle of the expected range ${level(move.low)} to ${level(move.high)}; the prior close was ${level(move.prior_close)}`}>
      <div className={styles.rangeBar}><span className={styles.centre} />{move.prior_position === null ? null : <Prior at={move.prior_position} />}</div>
      <div className={styles.rangeText}><span>{level(move.low, 0)}</span><span>Expected range</span><span>{level(move.high, 0)}</span></div>
      <p className={styles.now}>{level(move.spot, 2)} now</p>
      <p className={styles.hint}>Prior close {level(move.prior_close, 2)}{move.prior_position === null ? ', outside the range' : ''}</p>
    </div>
  )
}
/** The expected move to the close, one standard deviation of the time left in the session, around the spot, and where the prior close was. */
export function MoveCard({ move, expiry }: { readonly move: Intel['move']; readonly expiry: string }) {
  return (
    <IntelCard title="Expected move" aside={<span className={styles.aside}>{expiry} · 0DTE</span>} headline={move.headline} detail={move.detail} chip={leanChip(move.lean)} why="Spot against the prior close: more than half a full-day expected move above leans up, below leans down.">
      <Figure label="Expected move to the close" value={plusMinus(move.amount)} note={percent(move.pct, 2)} />
      <Range move={move} />
    </IntelCard>
  )
}
