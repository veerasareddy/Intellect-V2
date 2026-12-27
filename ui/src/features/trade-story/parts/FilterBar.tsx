import { isFiltered, NO_FILTERS, type Filters } from '../logic/filters'
import styles from './FilterBar.module.css'

interface Named { readonly id: string; readonly name: string }
interface FilterBarProps {
  readonly filters: Filters
  readonly today: string
  readonly strategies: readonly Named[]
  readonly scanners: readonly Named[]
  readonly onChange: (next: Filters) => void
}

const options = (list: readonly Named[]) => list.map((d) => <option key={d.id} value={d.id}>{d.name}</option>)

export function FilterBar({ filters, today, strategies, scanners, onChange }: FilterBarProps) {
  const set = (more: Partial<Filters>): void => { onChange({ ...filters, ...more }) }
  return (
    <div className={styles.bar} role="group" aria-label="Filters">
      <span className={styles.caption}>Filter</span>
      <input type="date" aria-label="Session date" className={styles.field} value={filters.date ?? today} onChange={(e) => { set({ date: e.target.value }) }} />
      <select aria-label="Strategy" className={styles.field} value={filters.strategy} onChange={(e) => { set({ strategy: e.target.value }) }}>
        <option value="">All strategies</option>{options(strategies)}
      </select>
      <select aria-label="Scanner" className={styles.field} value={filters.scanner} onChange={(e) => { set({ scanner: e.target.value }) }}>
        <option value="">All scanners</option>{options(scanners)}
      </select>
      <select aria-label="Direction" className={styles.field} value={filters.side} onChange={(e) => { set({ side: e.target.value === 'CALL' ? 'CALL' : e.target.value === 'PUT' ? 'PUT' : '' }) }}>
        <option value="">All Dir</option><option value="CALL">Bullish</option><option value="PUT">Bearish</option>
      </select>
      <select aria-label="Outcome" className={styles.field} value={filters.result} onChange={(e) => { set({ result: e.target.value === 'WIN' ? 'WIN' : e.target.value === 'LOSS' ? 'LOSS' : '' }) }}>
        <option value="">All P&amp;L</option><option value="WIN">Wins</option><option value="LOSS">Losses</option>
      </select>
      {isFiltered(filters) ? <button type="button" className={styles.clear} onClick={() => { onChange(NO_FILTERS) }}>✕ Clear</button> : null}
    </div>
  )
}
