import type { TradeRow } from '@/data/trades'
import { groupOf } from './stages'
export type ViewMode = 'all' | 'executed' | 'active' | 'rejected'
export interface Filters {
  readonly date: string
  readonly strategy: string
  readonly scanner: string
  readonly direction: '' | 'bullish' | 'bearish'
  readonly outcome: '' | 'win' | 'loss'
}
export const emptyFilters = (date: string): Filters => ({ date, strategy: '', scanner: '', direction: '', outcome: '' })
const has = (value: string | null | undefined, needle: string): boolean => (value ?? '').toLowerCase().includes(needle.toLowerCase())
export function applyFilters(trades: readonly TradeRow[], f: Filters): TradeRow[] {
  return trades.filter((t) =>
    (!f.date || t.session_date === f.date) && has(t.strategy_name, f.strategy) && has(t.scanner_name, f.scanner)
    && (!f.direction || t.direction.toLowerCase() === f.direction)
    && (!f.outcome || (f.outcome === 'win' ? (t.realized_pnl ?? 0) > 0 : (t.realized_pnl ?? 0) < 0)))
}
/** An executed trade started trading: it has an entry price or has completed. */
const executed = (t: TradeRow): boolean => t.entry_price != null || groupOf(t) === 'completed'
export function inView(trades: readonly TradeRow[], mode: ViewMode): TradeRow[] {
  if (mode === 'all') return [...trades]
  if (mode === 'executed') return trades.filter(executed)
  return trades.filter((t) => groupOf(t) === mode)
}
export const isFiltered = (f: Filters, date: string): boolean => f.date !== date || Boolean(f.strategy || f.scanner || f.direction || f.outcome)
