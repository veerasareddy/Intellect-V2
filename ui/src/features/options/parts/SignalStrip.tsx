import type { Intelligence, Lean } from '@/contract/types'
import { etDate } from '@/shared/etTime'
import { useCssVar } from '@/shared/useCssVar'
import { leanChip } from '../logic/format'
import styles from './Signal.module.css'

const SAYS: Readonly<Record<Lean, string>> = {
  BULL: 'At least two more indicators point up than down.',
  BEAR: 'At least two more indicators point down than up.',
  NEUTRAL: 'The indicators give no clear direction.',
}

function Seg({ n, tone }: { readonly n: number; readonly tone: 'up' | 'down' | 'flat' }) {
  const ref = useCssVar<HTMLSpanElement>('--n', String(n))
  return n === 0 ? null : <span ref={ref} className={styles.seg} data-tone={tone} />
}

/** Today's signal: the vote of the indicators that can lean, and how they split: up, down, and neither. */
export function SignalStrip({ intel }: { readonly intel: Intelligence }) {
  const s = intel.signal
  // With too few votes the engine says NEUTRAL, to be labelled as not enough to say (11 §6b).
  const chip = s.enough ? leanChip(s.lean) : { text: leanChip(s.lean).text, tone: 'muted' as const }
  return (
    <section className={styles.strip} aria-label="Today's signal">
      <div className={styles.left}><span className={styles.title}>Today's signal</span><b className={styles.symbol}>{intel.symbol}</b><span className={styles.date}>{etDate(Date.parse(intel.now))}</span></div>
      <div className={styles.centre}>
        <b className={styles.verdict} data-tone={chip.tone}>{chip.text}</b>
        <span>{s.enough ? SAYS[s.lean] : 'Not enough to say'}</span>
      </div>
      <div className={styles.right}>
        <span>{s.voted} {s.voted === 1 ? 'indicator' : 'indicators'} voted</span>
        <span className={styles.split} role="img" aria-label={`${String(s.up)} lean up, ${String(s.down)} lean down, ${String(s.neither)} neither`}><Seg n={s.up} tone="up" /><Seg n={s.neither} tone="flat" /><Seg n={s.down} tone="down" /></span>
        <b>{s.up} up · {s.neither} neither · {s.down} down</b>
      </div>
    </section>
  )
}
