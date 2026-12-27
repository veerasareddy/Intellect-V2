// Closed spreads as a list a person can narrow, page through and take away as a file. Every figure was worked out by the engine from the receipts; this only chooses which rows to show.
import type { SpreadClosedLeg, SpreadHistoryRow } from '@/data/spreads'
import { toCsv } from '@/shared/csv'
import { closeReason } from './format'
export type ResultFilter = 'all' | 'wins' | 'losses' | 'unbooked'
export interface HistoryFilter { readonly symbol: string; readonly direction: string; readonly exit: string; readonly result: ResultFilter }
export const NO_FILTER: HistoryFilter = { symbol: 'ALL', direction: 'ALL', exit: 'ALL', result: 'all' }
/** A spread whose result counts: final receipt, not a dry run (REQ-SPR-011). The rest are listed, and named "not booked". */
export const isBooked = (h: SpreadHistoryRow): boolean => h.book !== 'DRY' && h.receipt_status !== 'PROVISIONAL'
const wanted = (value: string, chosen: string): boolean => chosen === 'ALL' || value === chosen
const byResult = (h: SpreadHistoryRow, result: ResultFilter): boolean => (result === 'all' ? true : result === 'unbooked' ? !isBooked(h) : isBooked(h) && (result === 'wins' ? h.net > 0 : h.net <= 0))
export function filterHistory(rows: readonly SpreadHistoryRow[], f: HistoryFilter): SpreadHistoryRow[] {
  return rows.filter((h) => wanted(h.symbol, f.symbol) && wanted(h.direction, f.direction) && wanted(h.exit_reason, f.exit) && byResult(h, f.result))
}
/** The choices of the lists. What is chosen stays in its list, also when no row has it now: it still narrows. */
export const optionsOf = (rows: readonly SpreadHistoryRow[], chosen: HistoryFilter): { symbols: string[]; exits: string[] } => {
  const list = (found: string[], kept: string): string[] => [...new Set(kept === 'ALL' ? found : [...found, kept])].sort()
  return { symbols: list(rows.map((h) => h.symbol), chosen.symbol), exits: list(rows.map((h) => h.exit_reason), chosen.exit) }
}
export const PAGE_SIZES = [10, 25, 50, 100] as const
/** One page of a list, with the page number held inside what exists. */
export function pageOf<T>(rows: readonly T[], page: number, per: number): { rows: T[]; page: number; pages: number } {
  const pages = Math.max(1, Math.ceil(rows.length / per))
  const at = Math.min(Math.max(0, page), pages - 1)
  return { rows: rows.slice(at * per, at * per + per), page: at, pages }
}
const fill = (n: number | null): string => (n === null ? '—' : n.toFixed(2))
/** "S7425C 17.90→9.60": the leg, the price it was filled at going in, and coming out. */
export const legText = (l: SpreadClosedLeg): string => `${l.short} ${fill(l.fill_in)}→${fill(l.fill_out)}`
const HEADER = ['Trade', 'Closed', 'Symbol', 'Direction', 'Structure', 'Quantity', 'Legs (fill in→out)', 'Entry net', 'Close net', 'Gross', 'Fees', 'Net', 'Return on risk %', 'Risk', 'Credit kept %', 'Held (s)', 'Broker', 'Exit', 'Receipt', 'Book', 'Currency']
const rowOf = (h: SpreadHistoryRow): (string | number | null)[] => [
  h.trade_id, h.closed_at, h.symbol, h.direction, h.structure_label, h.qty, h.legs.map(legText).join(' | '), h.entry_net, h.close_net, h.gross, h.fees, h.net, h.return_pct, h.risk, h.credit_captured_pct,
  h.held_s, h.venue, closeReason(h.exit_reason), h.receipt_status, h.book, h.currency,
]
/** The rows as CSV text, one line per closed spread, as they stand after the filters. */
export const historyCsv = (rows: readonly SpreadHistoryRow[]): string => toCsv(HEADER, rows.map(rowOf))
const escapeHtml = (t: string): string => t.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;')
/** A page of its own, with no script and no link out, that opens anywhere and prints. */
export function historyHtml(rows: readonly SpreadHistoryRow[], title: string, made: string): string {
  const head = HEADER.map((h) => `<th>${escapeHtml(h)}</th>`).join('')
  const body = rows.map((h) => `<tr>${rowOf(h).map((c) => `<td>${escapeHtml(c === null ? '' : String(c))}</td>`).join('')}</tr>`).join('\n')
  return `<!doctype html><html lang="en"><head><meta charset="utf-8"><title>${escapeHtml(title)}</title><style>body{font:13px system-ui,sans-serif;margin:24px;color:#111}table{border-collapse:collapse;width:100%}th,td{border:1px solid #ccc;padding:4px 6px;text-align:left;white-space:nowrap}th{background:#f1f5f9}</style></head><body><h1>${escapeHtml(title)}</h1><p>${escapeHtml(made)} · ${String(rows.length)} closed spreads · simulated data</p><table><thead><tr>${head}</tr></thead><tbody>\n${body}\n</tbody></table></body></html>`
}
