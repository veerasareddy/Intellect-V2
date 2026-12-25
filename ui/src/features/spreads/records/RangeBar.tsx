import type { SpreadRange } from '@/data/spreads'
import { Segmented } from '@/shared/Segmented'
import styles from './Records.module.css'
const PRESETS: readonly { readonly key: SpreadRange['range']; readonly label: string }[] = [{ key: 'today', label: 'Today' }, { key: '7d', label: '7 days' }, { key: '30d', label: '30 days' }, { key: 'all', label: 'All time' }]
/** Which closed spreads the history and the account figures cover: a preset, or the two days chosen. The engine does the narrowing, so both agree. */
export function RangeBar({ range, onChange }: { range: SpreadRange; onChange: (r: SpreadRange) => void }) {
  const set = (from: string | undefined, to: string | undefined): void => { onChange(from === undefined && to === undefined ? { range: 'all' } : { range: 'custom', ...(from ? { from } : {}), ...(to ? { to } : {}) }) }
  return (
    <div className={styles.range}>
      <span className={styles.rangeLabel}>Closed</span>
      <Segmented label="Closed spreads" options={PRESETS} value={range.range} onChange={(k) => { onChange({ range: k }) }} />
      <label>From <input type="date" value={range.from ?? ''} onChange={(e) => { set(e.target.value || undefined, range.to) }} /></label>
      <label>To <input type="date" value={range.to ?? ''} onChange={(e) => { set(range.from, e.target.value || undefined) }} /></label>
    </div>
  )
}
