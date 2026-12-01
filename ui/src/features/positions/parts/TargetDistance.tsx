import type { PositionRow } from '@/data/positions'
import { Panel } from '@/shared/Panel'
import { formatMoney } from '@/shared/money'
import { priceText } from '../logic/money'
import { Bar } from '@/shared/Bar'
import styles from './TargetDistance.module.css'
/** How far each position is from its target: the bar fills as the bid climbs from the entry toward the target. */
export function TargetDistance({ rows }: { rows: readonly PositionRow[] }) {
  return (
    <Panel title="Target distance">
      {rows.length === 0 ? <p className={styles.none}>No open positions.</p> : (
        <ul className={styles.list} aria-label="Distance to target">
          {rows.map((r) => (
            <li key={r.allocation_id} className={styles.item}>
              <div className={styles.head}><span className={styles.name}>{r.contract}</span><span className={styles.togo}>{r.target ? `${formatMoney(r.target.to_go, r.currency)} to go` : 'no target'}</span></div>
              <Bar pct={r.target?.progress_pct ?? 0} tone="good" />
              <div className={styles.foot}>
                <span>entry {priceText(r.avg_cost, r.currency)} · now {formatMoney(r.bid, r.currency)}</span>
                <span className={styles.fill}>{r.target ? `${formatMoney(r.target.if_fills, r.currency, { sign: true, whole: true })} if it fills` : ''}</span>
              </div>
            </li>
          ))}
        </ul>
      )}
    </Panel>
  )
}
