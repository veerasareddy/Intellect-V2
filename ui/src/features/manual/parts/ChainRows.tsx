import type { ChainRowView } from '@/data/manual'
import type { PositionRow, WorkingOrder } from '@/data/positions'
import type { EntryKey, Right } from '../logic/ticket'
import { ChainSide, type Marks } from './ChainSide'
import styles from './ChainRows.module.css'
interface RowsProps {
  readonly rows: readonly ChainRowView[]
  readonly spot: number
  readonly strike: number | null
  readonly right: Right
  readonly positions: readonly PositionRow[]
  readonly orders: readonly WorkingOrder[]
  readonly onLoad: (right: Right, strike: number, entry?: EntryKey) => void
  readonly onChart: (right: Right, strike: number) => void
}
function marksFor(contract: string, positions: readonly PositionRow[], orders: readonly WorkingOrder[]): Marks {
  return { qty: positions.filter((p) => p.contract_id === contract).reduce((n, p) => n + p.qty, 0), working: orders.filter((o) => o.contract_id === contract).length }
}
function Row({ row, p }: { row: ChainRowView; p: RowsProps }) {
  const chosenRow = p.strike === row.strike
  return (
    <div className={styles.row} role="row" data-atm={row.atm} data-chosen={chosenRow} data-strike={row.strike}>
      <ChainSide o={row.call} right="C" row={row} chosen={chosenRow && p.right === 'C'} marks={marksFor(row.call.contract_id, p.positions, p.orders)} onLoad={p.onLoad} onChart={p.onChart} />
      <span className={styles.strike}>{row.strike}{row.atm ? <em>ATM</em> : null}</span>
      <ChainSide o={row.put} right="P" row={row} chosen={chosenRow && p.right === 'P'} marks={marksFor(row.put.contract_id, p.positions, p.orders)} onLoad={p.onLoad} onChart={p.onChart} />
    </div>
  )
}
/** Where the market is now: a line between the two strikes it sits between, so in-the-money and out-of-the-money are never a guess. */
function SpotLine({ spot }: { spot: number }) {
  return <div className={styles.spot} role="presentation" data-testid="spot-line"><span>SPOT {spot.toFixed(2)}</span></div>
}
/** The chain's rows, with the spot line between the strikes either side of the price. */
export function ChainRows(p: RowsProps) {
  const above = p.rows.findIndex((r) => r.strike > p.spot)
  return (
    <>
      {p.rows.map((r, i) => (
        <div key={r.strike} className={styles.group}>
          {i === above ? <SpotLine spot={p.spot} /> : null}
          <Row row={r} p={p} />
        </div>
      ))}
    </>
  )
}
