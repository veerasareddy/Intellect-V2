import type { Analytics, AnalyticsBook, AnalyticsRange } from '@/data/analytics'
import { Segmented } from '@/shared/Segmented'
import styles from './Controls.module.css'
const RANGES = [{ key: 'today', label: 'Today' }, { key: '7d', label: '7 days' }, { key: '30d', label: '30 days' }, { key: 'all', label: 'All time' }] as const
const BOOKS = [{ key: 'PAPER', label: 'Paper' }, { key: 'LIVE', label: 'Live' }, { key: 'DRY', label: '🧪 Dry run' }] as const
interface ControlsProps { readonly range: AnalyticsRange; readonly book: AnalyticsBook; readonly data: Analytics | null; readonly onRange: (r: AnalyticsRange) => void; readonly onBook: (b: AnalyticsBook) => void }
/** What to look at: a date range and a book. Below them, in words, what the figures count and what they leave out. */
export function Controls({ range, book, data, onRange, onBook }: ControlsProps) {
  return (
    <div className={styles.bar}>
      <Segmented label="Date range" options={RANGES} value={range} onChange={onRange} />
      <Segmented label="Book" options={BOOKS} value={book} onChange={onBook} />
      {data ? (
        <p className={styles.note}>
          Counts final and revised receipts, in {data.currency}.
          {data.excluded_pending > 0 ? ` ${String(data.excluded_pending)} provisional ${data.excluded_pending === 1 ? 'trade is' : 'trades are'} not counted yet.` : ''}
          {data.other_currency_trades > 0 ? ` ${String(data.other_currency_trades)} ${data.other_currency_trades === 1 ? 'trade' : 'trades'} in another currency ${data.other_currency_trades === 1 ? 'is' : 'are'} left out.` : ''}
          {book === 'DRY' ? ' Dry-run trades are simulated and never reach wealth or the broker.' : ''}
        </p>
      ) : null}
    </div>
  )
}
