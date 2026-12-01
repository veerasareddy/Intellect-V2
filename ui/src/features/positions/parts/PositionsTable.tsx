import type { PositionRow } from '@/data/positions'
import { PositionRowView } from './PositionRowView'
import styles from './PositionsTable.module.css'
const HEAD = ['Trade', 'Contract', 'Qty', 'Entry', 'Bid / Ask', 'Target', 'P/L %', 'P/L', 'Protection', 'Shield', 'Management', 'Exit'] as const
type RowProps = Omit<Parameters<typeof PositionRowView>[0], 'row'>
/** Open single-leg positions. Spreads are not here: they belong to the Spreads page (REQ-UI-009). Working orders have their own panel. */
export function PositionsTable({ rows, ...handlers }: { rows: readonly PositionRow[] } & RowProps) {
  return (
    <div className={styles.wrap}>
      <table className={styles.table}>
        <caption className={styles.caption}>Open positions <span>{rows.length}</span></caption>
        <thead><tr>{HEAD.map((h) => <th key={h} scope="col">{h}</th>)}</tr></thead>
        <tbody>{rows.map((row) => <PositionRowView key={row.allocation_id} row={row} {...handlers} />)}</tbody>
      </table>
    </div>
  )
}
