import type { Statistics } from '@/contract/types'
import { Segmented } from '@/shared/Segmented'
import type { Book, Range } from '../useAnalytics'
import styles from './Controls.module.css'

const RANGES = [{ key: 'today', label: 'Today', days: 1 }, { key: '7d', label: '7 days', days: 7 }, { key: '30d', label: '30 days', days: 30 }, { key: 'all', label: 'All time', days: null }] as const
const BOOKS = [{ key: 'PAPER', label: 'Paper' }, { key: 'LIVE', label: 'Live' }, { key: 'DRY', label: '🧪 Dry run' }] as const

interface ControlsProps { readonly days: Range; readonly book: Book | null; readonly data: Statistics | null; readonly onDays: (d: Range) => void; readonly onBook: (b: Book) => void }

const provisionalNote = (n: number): string => (n === 0 ? '' : ` ${String(n)} provisional ${n === 1 ? 'trade is' : 'trades are'} not counted yet.`)
const otherNote = (n: number): string => (n === 0 ? '' : ` ${String(n)} ${n === 1 ? 'trade' : 'trades'} in another currency ${n === 1 ? 'is' : 'are'} left out.`)

/** What to look at: a date range and a book. Below them, in words, what the figures count and what they leave out. */
export function Controls({ days, book, data, onDays, onBook }: ControlsProps) {
  const range = RANGES.find((r) => r.days === days)?.key ?? 'all'
  const currency = data?.summary?.net.currency ?? null
  return (
    <div className={styles.bar}>
      <Segmented label="Date range" options={RANGES} value={range} onChange={(key) => { onDays(RANGES.find((r) => r.key === key)?.days ?? null) }} />
      {book === null ? null : <Segmented label="Book" options={BOOKS} value={book} onChange={onBook} />}
      {data ? (
        <p className={styles.note}>
          Counts final and revised receipts{currency === null ? '' : `, in ${currency}`}.
          {provisionalNote(data.provisional)}
          {otherNote(data.other_currency)}
          {book === 'DRY' ? ' Dry-run trades are simulated and never reach wealth or the broker.' : ''}
        </p>
      ) : null}
    </div>
  )
}
