// The filters of the Trade List. The engine filters by all but the view, which only hides rows of the
// page it sent.
import type { Trade, TradesRequest } from '@/contract/types'
import { stateOf } from './tradeWords'

export type ViewMode = 'all' | 'executed' | 'active' | 'rejected'

export interface Filters {
  /** Null: the engine's day. Empty: every day. */
  readonly date: string | null
  readonly strategy: string
  readonly scanner: string
  readonly side: '' | 'CALL' | 'PUT'
  readonly result: '' | 'WIN' | 'LOSS'
}

export const NO_FILTERS: Filters = { date: null, strategy: '', scanner: '', side: '', result: '' }
export const isFiltered = (f: Filters): boolean => f.date !== null || Boolean(f.strategy || f.scanner || f.side || f.result)

export function asked(f: Filters, today: string): TradesRequest {
  const day = (f.date ?? today).replaceAll('-', '')
  return {
    day: day === '' ? null : day, book: null, side: f.side === '' ? null : f.side, strategy: f.strategy === '' ? null : f.strategy,
    scanner: f.scanner === '' ? null : f.scanner, result: f.result === '' ? null : f.result, before: null,
  }
}

export function inView(trades: readonly Trade[], mode: ViewMode): readonly Trade[] {
  if (mode === 'all') return trades
  if (mode === 'executed') return trades.filter((t) => t.entry_px !== null || stateOf(t).group === 'completed')
  return trades.filter((t) => stateOf(t).group === mode)
}
