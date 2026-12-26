import type { Favours, IvRegime } from '@/contract/types'
import { percentWritten, written } from '@/shared/decimal'
import { formatMoney } from '@/shared/money'
import { favoursChip, reasonsOf, valueOf } from '../logic/format'
import { Figure, IntelCard } from './IntelCard'
import styles from './Cards.module.css'

const SAYS: Readonly<Record<Favours, readonly [string, string]>> = {
  SELLERS: ['Options are expensive', 'Option prices expect bigger moves than the market has made lately.'],
  BUYERS: ['Options are cheap', 'Option prices expect smaller moves than the market has made lately.'],
  FAIR: ['Options are fairly priced', 'Implied and realised volatility are close to each other.'],
}
const share = (figure: IvRegime['call_iv']): string => percentWritten(valueOf(figure))
const number = (figure: IvRegime['gamma'], places: number): string => written(valueOf(figure), places)

/** Implied against realised volatility at the money, the quote spread and the at-the-money greeks, and what that says about the price of options. */
export function IvCard({ iv, currency }: { readonly iv: IvRegime; readonly currency: string }) {
  const favours = valueOf(iv.favours)
  const realised = valueOf(iv.realised)
  const [headline, detail] = favours === null ? ['', ''] : SAYS[favours]
  const spread = valueOf(iv.spread)
  const ratio = valueOf(iv.iv_to_realised)
  const reasons = reasonsOf([['Call IV', iv.call_iv], ['Put IV', iv.put_iv], ['HV', iv.realised], ['IV / RV', iv.iv_to_realised], ['Who it favors', iv.favours],
    ['IV rank', iv.iv_rank], ['Spread', iv.spread], ['Gamma', iv.gamma], ['Theta', iv.theta], ['Vega', iv.vega]])
  return (
    <IntelCard title="IV regime" headline={headline} detail={detail} reasons={reasons} chip={favours === null ? null : favoursChip(favours)} why="Implied over realised volatility: below 0.95 favours buyers, above 1.05 favours sellers, in between is fair." aside={<span className={styles.live}>● at the money</span>}>
      <div className={styles.pair}>
        <Figure label="Call IV" value={share(iv.call_iv)} />
        <Figure label="Put IV" value={share(iv.put_iv)} />
      </div>
      <div className={styles.grid3}>
        <Figure label={realised === null ? 'HV' : `HV ${String(realised.sessions)}D`} value={percentWritten(realised?.value ?? null)} />
        <Figure label="IV / RV" value={ratio === null ? '—' : `${written(ratio)}\u00d7`} />
        <Figure label="Spread" value={spread === null ? '—' : formatMoney(Number(spread), currency)} />
        <Figure label="Gamma" value={number(iv.gamma, 4)} />
        <Figure label="Theta /day, per share" value={number(iv.theta, 2)} />
        <Figure label="Vega" value={number(iv.vega, 3)} />
      </div>
      <p className={styles.hint}>IV rank: {written(valueOf(iv.iv_rank), 0)}</p>
    </IntelCard>
  )
}
