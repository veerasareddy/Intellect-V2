import type { Intel } from '@/data/intel'
import { leanChip, level, signed } from '../logic/format'
import { Figure, IntelCard } from './IntelCard'
import styles from './Cards.module.css'
function Walls({ title, rows, tone }: { readonly title: string; readonly rows: Intel['zones']['resistance']; readonly tone: 'good' | 'bad' }) {
  return (
    <section className={styles.walls} aria-label={title}>
      <h3>{title}</h3>
      {rows.length === 0 ? <p className={styles.hint}>None in range</p> : <ul>{rows.map((r) => <li key={r.strike} data-tone={tone}><b>{level(r.strike, 0)}</b><span>Γ {signed(r.gamma, 4)}</span></li>)}</ul>}
    </section>
  )
}
/** Where the open interest pulls and where it stops: max pain, and the call and put gamma walls either side of the spot. */
export function ZonesCard({ zones }: { readonly zones: Intel['zones'] }) {
  return (
    <IntelCard title="Strike zones" headline="Spot against max pain" detail={zones.detail} chip={leanChip(zones.lean)} why="Spot more than a quarter of an expected move above max pain leans down; below it leans up.">
      <div className={styles.pair}>
        <Figure label="Max pain" value={level(zones.max_pain, 0)} />
        <Figure label="ATM Γ" value={signed(zones.atm_gamma, 4)} />
      </div>
      <Walls title="Resistance (call gamma walls)" rows={zones.resistance} tone="bad" />
      <p className={styles.spot}>spot {level(zones.spot, 0)}</p>
      <Walls title="Support (put gamma walls)" rows={zones.support} tone="good" />
    </IntelCard>
  )
}
