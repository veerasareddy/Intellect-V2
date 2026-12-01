import { isFiltered, type Filters } from '../logic/filters'
import styles from './FilterBar.module.css'
interface FilterBarProps { readonly filters: Filters; readonly today: string; readonly onChange: (next: Filters) => void; readonly onClear: () => void }
export function FilterBar({ filters, today, onChange, onClear }: FilterBarProps) {
  return (
    <div className={styles.bar} role="group" aria-label="Filters">
      <span className={styles.caption}>Filter</span>
      <input type="date" aria-label="Session date" className={styles.field} value={filters.date} onChange={(e) => { onChange({ ...filters, date: e.target.value }) }} />
      <input aria-label="Strategy" placeholder="Strategy..." className={styles.field} value={filters.strategy} onChange={(e) => { onChange({ ...filters, strategy: e.target.value }) }} />
      <input aria-label="Scanner" placeholder="Scanner..." className={styles.field} value={filters.scanner} onChange={(e) => { onChange({ ...filters, scanner: e.target.value }) }} />
      <select aria-label="Direction" className={styles.field} value={filters.direction} onChange={(e) => { onChange({ ...filters, direction: e.target.value === 'bullish' ? 'bullish' : e.target.value === 'bearish' ? 'bearish' : '' }) }}>
        <option value="">All Dir</option><option value="bullish">Bullish</option><option value="bearish">Bearish</option>
      </select>
      <select aria-label="Outcome" className={styles.field} value={filters.outcome} onChange={(e) => { onChange({ ...filters, outcome: e.target.value === 'win' ? 'win' : e.target.value === 'loss' ? 'loss' : '' }) }}>
        <option value="">All P&amp;L</option><option value="win">Wins</option><option value="loss">Losses</option>
      </select>
      {isFiltered(filters, today) ? <button type="button" className={styles.clear} onClick={onClear}>✕ Clear</button> : null}
    </div>
  )
}
