import { Segmented } from '@/shared/Segmented'
import { closeReason } from '../logic/format'
import { PAGE_SIZES, type HistoryFilter, type ResultFilter } from '../logic/history'
import styles from './Records.module.css'
const RESULTS: readonly { readonly key: ResultFilter; readonly label: string }[] = [{ key: 'all', label: 'All' }, { key: 'wins', label: 'Wins' }, { key: 'losses', label: 'Losses' }, { key: 'unbooked', label: 'Not booked' }]
const DIRECTIONS = [['ALL', 'All'], ['BULLISH', 'Bullish'], ['BEARISH', 'Bearish'], ['NEUTRAL', 'Neutral']] as const
interface Props {
  readonly filter: HistoryFilter
  readonly symbols: readonly string[]
  readonly exits: readonly string[]
  readonly per: number
  readonly onFilter: (f: HistoryFilter) => void
  readonly onPer: (n: number) => void
}
/** Narrow the closed spreads by instrument, direction, how they closed and whether the result counts. "Not booked" is the dry runs and the receipts that are not final. */
export function HistoryFilters({ filter, symbols, exits, per, onFilter, onPer }: Props) {
  return (
    <div className={styles.filters}>
      <label>Symbol <select value={filter.symbol} onChange={(e) => { onFilter({ ...filter, symbol: e.target.value }) }}><option value="ALL">All</option>{symbols.map((s) => <option key={s} value={s}>{s}</option>)}</select></label>
      <label>Direction <select value={filter.direction} onChange={(e) => { onFilter({ ...filter, direction: e.target.value }) }}>{DIRECTIONS.map(([k, l]) => <option key={k} value={k}>{l}</option>)}</select></label>
      <label>Exit <select value={filter.exit} onChange={(e) => { onFilter({ ...filter, exit: e.target.value }) }}><option value="ALL">All</option>{exits.map((x) => <option key={x} value={x}>{closeReason(x)}</option>)}</select></label>
      <Segmented label="Result" options={RESULTS} value={filter.result} onChange={(result) => { onFilter({ ...filter, result }) }} />
      <label>Per page <select value={per} onChange={(e) => { onPer(Number(e.target.value)) }}>{PAGE_SIZES.map((n) => <option key={n} value={n}>{n}</option>)}</select></label>
    </div>
  )
}
