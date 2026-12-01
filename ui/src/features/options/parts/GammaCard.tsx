import type { Intel } from '@/data/intel'
import { Bar } from '@/shared/Bar'
import { level, regimeChip, signed } from '../logic/format'
import { Figure, IntelCard } from './IntelCard'
import styles from './Cards.module.css'
/** Dealer gamma exposure from open interest, in millions of dollars per 1% move, with the walls and the strikes that carry the most. */
export function GammaCard({ gamma }: { readonly gamma: Intel['gamma'] }) {
  return (
    <IntelCard title="Gamma exposure" headline={gamma.headline} detail={gamma.detail} chip={regimeChip(gamma.regime)} why="Net gamma below zero means dealers are short gamma and moves accelerate; above zero they are long and moves are damped. It says nothing about direction.">
      <Figure label="Net GEX, $M per 1%" value={signed(gamma.net_gex_m, 3)} tone={gamma.regime === 'SHORT' ? 'bad' : 'good'} />
      <div className={styles.pair}>
        <Figure label="Call wall" value={level(gamma.call_wall, 0)} tone="good" />
        <Figure label="Put wall" value={level(gamma.put_wall, 0)} tone="bad" />
      </div>
      <ul className={styles.bars} aria-label="Top call strikes by gamma exposure">
        {gamma.top_calls.map((t) => <li key={t.strike}><span>{level(t.strike, 0)}</span><Bar pct={t.share * 100} tone="good" /></li>)}
      </ul>
    </IntelCard>
  )
}
