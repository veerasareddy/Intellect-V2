// The words of the Dashboard. They write what the engine said and decide nothing: the safety state
// is the engine's, and a value it has not said is "—" or "not known", never a harmless one.
import type { Measured, Mode, ReadinessItem, Safety, StageLatency } from '@/contract/types'
import { venueName } from '@/shared/figures'
export type Book = 'real' | 'dry_run'
/** The book whose figures stand on the page: the one that automated entries go to. */
export const bookOf = (mode: Mode): Book => (mode.automated_book === 'DRY' ? 'dry_run' : 'real')
export const BOOK_NAMES: Readonly<Record<Book, string>> = { real: 'Real book', dry_run: 'Dry Run book' }
/** What one light of the readiness strip stands for. */
export function itemName(item: ReadinessItem): string {
  switch (item.item) {
    case 'ENGINE': return 'Engine'
    case 'VENUE': return `Broker ${venueName(item.id)}`
    case 'FEED': return `${item.id} feed`
    case 'OPTION_HISTORY': return `${item.id} option history`
  }
}
/** What the state means for new entries (16 §7). */
export const STATE_LINES: Readonly<Record<Safety['state'], string>> = {
  NORMAL: 'No block stands. Automated entries may be made.',
  DEGRADED: 'New entries are held where a block stands. Exits and protection go on.',
  HALTED: 'No new entry until you resume. Exits and protection go on.',
}
const LEVELS: Readonly<Record<Measured['level'], string>> = { ON_TARGET: 'On target', WARNING: 'Warning', CRITICAL: 'Critical', NOT_MEASURED: 'Not measured' }
/** A reading of an invariant: its level, and its value where something measured it. */
export const readingText = (reading: Measured): string => (reading.level === 'NOT_MEASURED' ? LEVELS.NOT_MEASURED : `${LEVELS[reading.level]}: ${reading.value}`)
const STAGES: Readonly<Record<StageLatency['stage'], string>> = {
  feed_rx: 'Feed received', book_published: 'Book published', indicators: 'Indicators', rules: 'Rules', vog: 'VOG',
  proposed: 'Proposed', sized: 'Sized', approved: 'Approved', order_built: 'Order built', journal_committed: 'Journal committed',
  socket_written: 'Sent to the broker', venue_ack: 'Broker acknowledged', first_fill: 'First fill', protect_written: 'Protection sent',
  protect_ack: 'Protection acknowledged',
}
export const stageText = ({ stage, venue }: StageLatency): string => (venue === null ? STAGES[stage] : `${STAGES[stage]} · ${venueName(venue)}`)
