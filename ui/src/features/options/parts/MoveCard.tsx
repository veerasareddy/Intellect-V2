import type { Intelligence, Lean, MoveCard as Move } from '@/contract/types'
import { dateWritten, percentWritten, written } from '@/shared/decimal'
import { formatMoney } from '@/shared/money'
import { useCssVar } from '@/shared/useCssVar'
import { leanChip, placed, reasonsOf, valueOf } from '../logic/format'
import { Figure, IntelCard } from './IntelCard'
import styles from './Cards.module.css'

const SAYS: Readonly<Record<Lean, readonly [string, string]>> = {
  BULL: ['Above yesterday', 'The price is well above the prior close for a day like this.'],
  BEAR: ['Below yesterday', 'The price is well below the prior close for a day like this.'],
  NEUTRAL: ['Near yesterday', 'The price is still close to the prior close for a day like this.'],
}

function Prior({ at }: { readonly at: number }) {
  const ref = useCssVar<HTMLSpanElement>('--at', `${String(at)}%`)
  return <span ref={ref} className={styles.prior} title="The prior close" />
}

function Range({ move, spot }: { readonly move: Move; readonly spot: string | null }) {
  const prior = valueOf(move.prior_close)
  const at = prior === null ? null : placed(prior, move.low, move.high)
  return (
    <div className={styles.range} role="img" aria-label={`Spot ${written(spot)} in the middle of the expected range ${written(move.low)} to ${written(move.high)}; the prior close was ${written(prior)}`}>
      <div className={styles.rangeBar}><span className={styles.centre} />{at === null ? null : <Prior at={at} />}</div>
      <div className={styles.rangeText}><span>{written(move.low, 0)}</span><span>Expected range</span><span>{written(move.high, 0)}</span></div>
      <p className={styles.now}>{written(spot)} now</p>
      <p className={styles.hint}>Prior close {written(prior)}{prior !== null && at === null ? ', outside the range' : ''}</p>
    </div>
  )
}

/** The expected move to the close, one standard deviation of the time left in the session, around the spot, and where the prior close was. */
export function MoveCard({ intel }: { readonly intel: Intelligence }) {
  const move = valueOf(intel.expected_move)
  const lean = move === null ? null : valueOf(move.lean)
  const [headline, detail] = lean === null ? ['', ''] : SAYS[lean]
  const reasons = move === null ? reasonsOf([['Expected move', intel.expected_move]]) : reasonsOf([['Prior close', move.prior_close], ['Direction', move.lean]])
  return (
    <IntelCard title="Expected move" aside={<span className={styles.aside}>{intel.expiry === null ? '—' : `${dateWritten(intel.expiry)} · 0DTE`}</span>} headline={headline} detail={detail} reasons={reasons} chip={lean === null ? null : leanChip(lean)} why="Spot against the prior close: more than half a full-day expected move above leans up, below leans down.">
      <Figure label="Expected move to the close" value={move === null ? '—' : `\u00b1${formatMoney(Number(move.amount), intel.currency)}`} note={move === null ? null : percentWritten(move.pct, 2)} />
      {move === null ? null : <Range move={move} spot={intel.spot} />}
    </IntelCard>
  )
}
