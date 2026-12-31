import type { Position } from '@/contract/types'
import { Bar } from '@/shared/Bar'
import { Panel } from '@/shared/Panel'
import { contractName, money, price } from '@/shared/positions/words'
import styles from './TargetDistance.module.css'

/** How far each position is from its target: the bar fills as the bid climbs from the entry toward the target. */
export function TargetDistance({ positions }: { positions: readonly Position[] }) {
  return (
    <Panel title="Target distance">
      {positions.length === 0 ? <p className={styles.none}>No open positions.</p> : (
        <ul className={styles.list} aria-label="Distance to target">
          {positions.map((p) => (
            <li key={p.trade_id} className={styles.item}>
              <div className={styles.head}>
                <span className={styles.name}>{contractName(p)}</span>
                <span className={styles.togo}>{p.target === null ? 'no target' : `${price(p.target.to_go)} to go`}</span>
              </div>
              <Bar pct={p.target?.progress == null ? 0 : Number(p.target.progress) * 100} tone="good" />
              <div className={styles.foot}>
                <span>entry {price(p.avg_cost)} · now {price(p.quote.bid)}</span>
                <span className={styles.fill}>{p.target === null ? '' : `${money(p.target.if_fills, { sign: true, whole: true })} if it fills`}</span>
              </div>
            </li>
          ))}
        </ul>
      )}
    </Panel>
  )
}
