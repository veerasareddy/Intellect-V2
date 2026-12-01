import type { Intel } from '@/data/intel'
import { useCssVar } from '@/shared/useCssVar'
import { dollars, leanChip, percent } from '../logic/format'
import { Figure, IntelCard } from './IntelCard'
import styles from './Cards.module.css'
function Split({ calls }: { readonly calls: number }) {
  const ref = useCssVar<HTMLSpanElement>('--calls', `${String(Math.round(calls * 100))}%`)
  return <span ref={ref} className={styles.split} role="img" aria-label={`Calls ${percent(calls, 0)}, puts ${percent(1 - calls, 0)}`}><span /></span>
}
/** Premium that traded in puts against calls today, between delta 0.10 and 0.70. */
export function FlowCard({ flow }: { readonly flow: Intel['flow'] }) {
  return (
    <IntelCard title="Put / call ratio" headline={flow.headline} detail={flow.detail} chip={leanChip(flow.lean)} why="Put premium over call premium: below 0.80 leans up, above 1.25 leans down.">
      <Figure label="P/C premium ratio" value={flow.ratio === null ? '—' : flow.ratio.toFixed(2)} />
      {flow.call_pct === null ? null : <><div className={styles.splitText}><span>CALLS {percent(flow.call_pct, 0)}</span><span>PUTS {percent(1 - flow.call_pct, 0)}</span></div><Split calls={flow.call_pct} /></>}
      <div className={styles.pair}>
        <Figure label="Call prem" value={dollars(flow.call_premium)} tone="good" />
        <Figure label="Put prem" value={dollars(flow.put_premium)} tone="bad" />
      </div>
    </IntelCard>
  )
}
