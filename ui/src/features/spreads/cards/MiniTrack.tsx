import type { OpenSpread } from '@/data/spreads'
import { useCssVar } from '@/shared/useCssVar'
import { progress } from '../logic/format'
import styles from './MiniTrack.module.css'
/** Where the net price stands between the stop (left, red) and the take-profit (right, green), as a small bar with one live mark. */
export function MiniTrack({ s }: { s: OpenSpread }) {
  const at = progress(s.current_net, s.target_net, s.stop_net)
  const ref = useCssVar<HTMLSpanElement>('--at', `${String(at ?? 50)}%`)
  return (
    <span className={styles.track} title={`Stop ${s.exits.stop_loss_pct}% at ${s.stop_net.toFixed(2)} · take profit ${s.exits.take_profit_pct}% at ${s.target_net.toFixed(2)}`} role="img" aria-label={`Between the stop and the take-profit: ${at === null ? 'unknown' : `${String(Math.round(at))}% of the way to take profit`}`}>
      {at === null ? null : <span ref={ref} className={styles.mark} />}
    </span>
  )
}
