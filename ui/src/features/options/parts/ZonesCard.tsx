import type { Intelligence, Lean, StrikeGamma } from '@/contract/types'
import { written } from '@/shared/decimal'
import { leanChip, reasonsOf, valueOf } from '../logic/format'
import { Figure, IntelCard } from './IntelCard'
import styles from './Cards.module.css'

const SAYS: Readonly<Record<Lean, string>> = {
  BULL: 'The price is well below max pain.',
  BEAR: 'The price is well above max pain.',
  NEUTRAL: 'The price is close to max pain, the price at which option buyers lose the most.',
}

function Walls({ title, rows, tone }: { readonly title: string; readonly rows: readonly StrikeGamma[] | null; readonly tone: 'good' | 'bad' }) {
  return (
    <section className={styles.walls} aria-label={title}>
      <h3>{title}</h3>
      {rows === null || rows.length === 0 ? <p className={styles.hint}>{rows === null ? '—' : 'None in range'}</p> : <ul>{rows.map((r) => <li key={r.strike} data-tone={tone}><b>{written(r.strike, 0)}</b><span>Γ {written(r.gamma, 4)}</span></li>)}</ul>}
    </section>
  )
}

/** Where the open interest pulls and where it stops: max pain, and the call and put gamma walls either side of the spot. */
export function ZonesCard({ intel }: { readonly intel: Intelligence }) {
  const zones = intel.zones
  const lean = valueOf(zones.lean)
  return (
    <IntelCard title="Strike zones" headline={lean === null ? '' : 'Spot against max pain'} detail={lean === null ? '' : SAYS[lean]} reasons={reasonsOf([['Max pain', zones.max_pain], ['ATM gamma', zones.atm_gamma], ['Resistance', zones.resistance], ['Support', zones.support], ['Direction', zones.lean]])} chip={lean === null ? null : leanChip(lean)} why="The price is above max pain by more than a quarter of a full day’s expected move: leans down. Below it by as much: leans up.">
      <div className={styles.pair}>
        <Figure label="Max pain" value={written(valueOf(zones.max_pain), 0)} />
        <Figure label="ATM Γ" value={written(valueOf(zones.atm_gamma), 4)} />
      </div>
      <Walls title="Resistance (call gamma walls)" rows={valueOf(zones.resistance)} tone="bad" />
      <p className={styles.spot}>spot {written(intel.spot, 0)}</p>
      <Walls title="Support (put gamma walls)" rows={valueOf(zones.support)} tone="good" />
    </IntelCard>
  )
}
