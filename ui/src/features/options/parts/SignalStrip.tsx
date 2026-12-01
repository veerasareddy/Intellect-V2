import type { Intel } from '@/data/intel'
import { etDate } from '@/shared/etTime'
import { useCssVar } from '@/shared/useCssVar'
import { leanChip } from '../logic/format'
import styles from './Signal.module.css'
function Seg({ n, tone }: { readonly n: number; readonly tone: 'up' | 'down' | 'flat' }) {
  const ref = useCssVar<HTMLSpanElement>('--n', String(n))
  return n === 0 ? null : <span ref={ref} className={styles.seg} data-tone={tone} />
}
/** Today's signal: the vote of the four indicators that can lean, and how they split: up, down, and neither. */
export function SignalStrip({ intel }: { readonly intel: Intel }) {
  const s = intel.signal
  const chip = leanChip(s.verdict)
  return (
    <section className={styles.strip} aria-label="Today's signal">
      <div className={styles.left}><span className={styles.title}>Today's signal</span><b className={styles.symbol}>{intel.symbol}</b><span className={styles.date}>{etDate(Date.parse(intel.generated_at))}</span></div>
      <div className={styles.centre}>
        <b className={styles.verdict} data-tone={chip.tone}>{chip.text}</b>
        <span>{s.text}</span>
      </div>
      <div className={styles.right}>
        <span>Based on {s.used} of {s.of} indicators</span>
        <span className={styles.split} role="img" aria-label={`${String(s.up)} lean up, ${String(s.down)} lean down, ${String(s.flat)} neither`}><Seg n={s.up} tone="up" /><Seg n={s.flat} tone="flat" /><Seg n={s.down} tone="down" /></span>
        <b>{s.up} up · {s.flat} neither · {s.down} down</b>
      </div>
    </section>
  )
}
