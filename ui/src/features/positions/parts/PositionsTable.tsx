import type { Position } from '@/contract/types'
import { PositionRowView, type RowHandlers } from './PositionRowView'
import styles from './PositionsTable.module.css'

const HEAD = ['Trade', 'Contract', 'Qty', 'Entry', 'Bid / Ask', 'Target', 'P/L %', 'P/L', 'Protection', 'Shield', 'Management', 'Exit'] as const

/** Open single-leg positions. Spreads are not here (REQ-UI-009). Working orders have their own panel. */
export function PositionsTable({ positions, ...handlers }: { positions: readonly Position[] } & RowHandlers) {
  return (
    <div className={styles.wrap} tabIndex={0} role="group" aria-label="Open positions table">
      <table className={styles.table}>
        <caption className={styles.caption}>Open positions <span>{positions.length}</span></caption>
        <thead><tr>{HEAD.map((h) => <th key={h} scope="col">{h}</th>)}</tr></thead>
        <tbody>{positions.map((p) => <PositionRowView key={p.trade_id} position={p} {...handlers} />)}</tbody>
      </table>
    </div>
  )
}
