import type { ChainOption, ChainStrike, OptionChain, Order, Position } from '@/contract/types'
import { written } from '@/shared/decimal'
import { isWorking } from '@/shared/positions/orders'
import { inTheMoney, sideName } from '../logic/market'
import type { EntryKey, Right } from '../logic/ticket'
import { ChainSide, type Marks } from './ChainSide'
import styles from './ChainRows.module.css'

interface RowsProps {
  readonly chain: OptionChain
  readonly strike: number | null
  readonly right: Right
  readonly positions: readonly Position[]
  readonly orders: readonly Order[]
  readonly onLoad: (right: Right, strike: number, entry?: EntryKey) => void
  readonly onChart: (right: Right, strike: number) => void
}
const NONE: Marks = { held: null, working: 0 }
function marksFor(option: ChainOption | null, positions: readonly Position[], orders: readonly Order[]): Marks {
  if (option === null) return NONE
  const here = (row: { readonly contract: Position['contract'] }): boolean => row.contract?.contract_id === option.contract_id
  const held = positions.filter(here).map((p) => p.qty)
  return { held: held.length === 0 ? null : held.join('+'), working: orders.filter((o) => here(o) && isWorking(o)).length }
}

function Side({ row, right, p }: { row: ChainStrike; right: Right; p: RowsProps }) {
  const option = right === 'C' ? row.call : row.put
  const strike = Number(row.strike)
  return (
    <ChainSide
      o={option} right={right} name={`${sideName(right)} ${String(strike)}`} label={`${p.chain.symbol} ${String(strike)} ${sideName(right)}`}
      itm={inTheMoney(right, row.strike, p.chain.spot)} chosen={p.strike === strike && p.right === right} marks={marksFor(option, p.positions, p.orders)}
      onLoad={(entry) => { p.onLoad(right, strike, entry) }} onChart={() => { p.onChart(right, strike) }}
    />
  )
}

function Row({ row, p }: { row: ChainStrike; p: RowsProps }) {
  const strike = Number(row.strike)
  const atm = row.strike === p.chain.atm_strike
  return (
    <div className={styles.row} role="row" data-atm={atm} data-chosen={p.strike === strike} data-strike={strike}>
      <Side row={row} right="C" p={p} />
      <span className={styles.strike} role="gridcell">{strike}{atm ? <em>ATM</em> : null}</span>
      <Side row={row} right="P" p={p} />
    </div>
  )
}

/** Where the market is now: a line between the two strikes it sits between, so in-the-money and out-of-the-money are never a guess. */
function SpotLine({ spot }: { spot: string }) {
  return <div className={styles.spot} role="presentation" data-testid="spot-line"><span>SPOT {written(spot)}</span></div>
}

/** The chain's rows, with the spot line between the strikes either side of the price. */
export function ChainRows(p: RowsProps) {
  const { spot, strikes } = p.chain
  const above = spot === null ? -1 : strikes.findIndex((r) => Number(r.strike) > Number(spot))
  return (
    <>
      {strikes.map((r, i) => (
        <div key={r.strike} className={styles.group}>
          {i === above && spot !== null ? <SpotLine spot={spot} /> : null}
          <Row row={r} p={p} />
        </div>
      ))}
    </>
  )
}
