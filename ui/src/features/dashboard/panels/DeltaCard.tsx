import type { Delta50Leg, SymbolInfo } from '@/data/health'
import { formatMoney } from '@/shared/money'
import { reasonFor } from '../logic/deltaReason'
import styles from './DeltaCard.module.css'

const GOOD_STATUS = ['live', 'exact', 'approx', 'near_atm']

type Freshness = 'fresh' | 'aging' | 'stale'

const freshness = (age: number): Freshness => (age < 5 ? 'fresh' : age > 30 ? 'stale' : 'aging')

function Quote({ leg, currency }: { leg: Delta50Leg; currency: string | null }) {
  const hasBoth = leg.bid != null && leg.ask != null
  return (
    <>
      <div className={styles.strike}>{leg.strike}</div>
      <div className={styles.delta}>δ {leg.delta != null ? leg.delta.toFixed(3) : '—'}</div>
      <div className={styles.quote}>
        <div><div className={styles.cap}>Bid</div><div className={styles.bid}>{leg.bid != null ? formatMoney(leg.bid, currency) : '—'}</div></div>
        <div className={styles.divider} />
        <div className={styles.right}><div className={styles.cap}>Ask</div><div className={styles.ask}>{leg.ask != null ? formatMoney(leg.ask, currency) : '—'}</div></div>
      </div>
      {hasBoth ? <div className={styles.spread}>spread {formatMoney((leg.ask ?? 0) - (leg.bid ?? 0), currency)}</div> : null}
    </>
  )
}

export function DeltaCard({ side, leg, info, currency }: { side: 'C' | 'P'; leg: Delta50Leg | undefined; info: SymbolInfo; currency: string | null }) {
  const exact = leg?.strike != null && GOOD_STATUS.includes(leg.status)
  const age = leg?.age_sec
  return (
    <div className={styles.card} data-side={side} data-exact={exact}>
      <div className={styles.head}>
        <div className={styles.title}>{side === 'C' ? 'CALL' : 'PUT'} Δ50</div>
        {exact && age != null ? <div className={styles.age} data-fresh={freshness(age)}><span />{age.toFixed(1)}s</div> : null}
      </div>
      {exact ? <Quote leg={leg} currency={currency} /> : (
        <>
          <div className={styles.reason}>{reasonFor(leg, info)}</div>
          {info.greeks_range && info.atm_band?.atm ? <div className={styles.cached}>cached: {info.greeks_range} · ATM: {info.atm_band.atm}</div> : null}
        </>
      )}
    </div>
  )
}
