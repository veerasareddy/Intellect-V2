import type { Intelligence, Lean } from '@/contract/types'
import { percentWritten, written } from '@/shared/decimal'
import { formatMoney } from '@/shared/money'
import { useCssVar } from '@/shared/useCssVar'
import { leanChip, reasonsOf, valueOf } from '../logic/format'
import { Figure, IntelCard } from './IntelCard'
import styles from './Cards.module.css'

const SAYS: Readonly<Record<Lean, readonly [string, string]>> = {
  BULL: ['Calls take more money', 'More money went into calls than into puts today.'],
  BEAR: ['Puts take more money', 'More money went into puts than into calls today.'],
  NEUTRAL: ['Even between calls and puts', 'Neither side takes clearly more premium today.'],
}

function Split({ calls }: { readonly calls: string }) {
  const ref = useCssVar<HTMLSpanElement>('--calls', `${String(Number(calls) * 100)}%`)
  return <span ref={ref} className={styles.split} role="img" aria-label={`Calls ${percentWritten(calls, 0)} of the premium`}><span /></span>
}

/** Premium that traded in puts against calls today, between delta 0.10 and 0.70. */
export function FlowCard({ intel }: { readonly intel: Intelligence }) {
  const flow = valueOf(intel.put_call)
  const [headline, detail] = flow === null ? ['', ''] : SAYS[flow.lean]
  const premium = (text: string | null): string => (text === null ? '—' : formatMoney(Number(text), intel.currency, { whole: true }))
  return (
    <IntelCard title="Put / call ratio" headline={headline} detail={detail} reasons={reasonsOf([['Ratio and premiums', intel.put_call]])} chip={flow === null ? null : leanChip(flow.lean)} why="Put premium over call premium: below 0.80 leans up, above 1.25 leans down.">
      <Figure label="P/C premium ratio" value={written(flow?.ratio ?? null)} />
      {flow === null ? null : <><div className={styles.splitText}><span>CALLS {percentWritten(flow.call_share, 0)} of the premium</span></div><Split calls={flow.call_share} /></>}
      <div className={styles.pair}>
        <Figure label="Call prem" value={premium(flow?.call_premium ?? null)} tone="good" />
        <Figure label="Put prem" value={premium(flow?.put_premium ?? null)} tone="bad" />
      </div>
    </IntelCard>
  )
}
