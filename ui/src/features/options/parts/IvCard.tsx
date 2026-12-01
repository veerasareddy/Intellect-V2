import type { Intel } from '@/data/intel'
import { cents, percent, priceChip, signed, times } from '../logic/format'
import { Figure, IntelCard } from './IntelCard'
import styles from './Cards.module.css'
/** Implied against realised volatility at the money, the quote spread and the at-the-money greeks, and what that says about the price of options. */
export function IvCard({ iv }: { readonly iv: Intel['iv'] }) {
  const hv = iv.hv
  return (
    <IntelCard title="IV regime" headline={iv.headline} detail={iv.detail} action={iv.action} chip={priceChip(iv.lean)} why="Implied over realised volatility: below 0.95 favours buyers, above 1.05 favours sellers, in between is fair." aside={<span className={styles.live}>● at the money</span>}>
      <div className={styles.pair}>
        <Figure label="Call IV" value={percent(iv.call_iv)} note={iv.call_tag} />
        <Figure label="Put IV" value={percent(iv.put_iv)} note={iv.put_tag} />
      </div>
      <div className={styles.grid3}>
        <Figure label={hv === null ? 'HV' : `HV ${String(hv.days)}D`} value={percent(hv?.value ?? null)} />
        <Figure label="IV / RV" value={times(iv.iv_rv)} />
        <Figure label="Spread" value={cents(iv.spread)} />
        <Figure label="Gamma" value={signed(iv.gamma, 4)} />
        <Figure label="Theta /day" value={signed(iv.theta, 2)} />
        <Figure label="Vega" value={signed(iv.vega, 3)} />
      </div>
      <p className={styles.hint}>IV rank: {iv.iv_rank === null ? iv.iv_rank_note : String(iv.iv_rank)}</p>
    </IntelCard>
  )
}
