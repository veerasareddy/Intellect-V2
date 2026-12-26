import type { GammaExposure, GammaRegime, Intelligence } from '@/contract/types'
import { Bar } from '@/shared/Bar'
import { written } from '@/shared/decimal'
import { reasonsOf, regimeChip, valueOf } from '../logic/format'
import { Figure, IntelCard } from './IntelCard'
import styles from './Cards.module.css'

const MILLION = 1_000_000
const SAYS: Readonly<Record<GammaRegime, readonly [string, string]>> = {
  SHORT: ['Moves can speed up', 'The big dealers’ own trades tend to push the price further the way it already goes.'],
  LONG: ['Moves tend to be held back', 'The big dealers’ own trades tend to pull the price back.'],
}
const millions = (text: string): string => written(String(Number(text) / MILLION), 3)

/** The bars show each strike against the largest, which the engine lists first. */
function TopCalls({ top }: { readonly top: GammaExposure['top_calls'] }) {
  const largest = Number(top[0]?.gex ?? 0)
  return (
    <ul className={styles.bars} aria-label="Top call strikes by gamma exposure">
      {top.map((t) => <li key={t.strike}><span>{written(t.strike, 0)}</span><Bar pct={largest === 0 ? 0 : (Number(t.gex) / largest) * 100} tone="good" /></li>)}
    </ul>
  )
}

const unitOf = (gamma: GammaExposure | null): string => (gamma === null || gamma.currency === 'USD' ? '$M' : `${gamma.currency} M`)

function Figures({ gamma }: { readonly gamma: GammaExposure | null }) {
  const regime = gamma === null ? null : valueOf(gamma.regime)
  const unit = unitOf(gamma)
  const tone = regime === null ? {} : { tone: regime === 'SHORT' ? 'bad' as const : 'good' as const }
  return (
    <>
      <Figure label={`Net GEX, ${unit} per 1%`} value={gamma === null ? '—' : millions(gamma.net_gex)} {...tone} />
      <div className={styles.pair}>
        <Figure label="Call wall" value={written(gamma?.call_wall ?? null, 0)} tone="good" />
        <Figure label="Put wall" value={written(gamma?.put_wall ?? null, 0)} tone="bad" />
      </div>
      <TopCalls top={gamma?.top_calls ?? []} />
    </>
  )
}

/** Dealer gamma exposure from open interest, in millions per 1% move, with the walls and the strikes that carry the most. */
export function GammaCard({ intel }: { readonly intel: Intelligence }) {
  const gamma = valueOf(intel.gamma)
  const regime = gamma === null ? null : valueOf(gamma.regime)
  const [headline, detail] = regime === null ? ['', ''] : SAYS[regime]
  const reasons = gamma === null ? reasonsOf([['Gamma exposure', intel.gamma]]) : reasonsOf([['Regime', gamma.regime]])
  return (
    <IntelCard title="Gamma exposure" headline={headline} detail={detail} reasons={reasons} chip={regime === null ? null : regimeChip(regime)} why="Net gamma below zero means dealers are short gamma and moves accelerate; above zero they are long and moves are damped. It says nothing about direction.">
      <Figures gamma={gamma} />
    </IntelCard>
  )
}
