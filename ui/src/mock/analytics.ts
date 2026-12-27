// Wire shape (snake_case, 19-api.md) of the Analytics page: the closed single-leg trades of a range and a book, and the
// actionable statistics of 28 §5 worked out from them. Stand-in for the Rust projector (research crate).
import { VENUE_LABEL } from '@engine/contract/instrument'
import { parseContractId } from '@engine/contract/contractId'
import { parsePx } from '@engine/contract/money'
import { tickFor } from '@engine/contract/tick'
import type { Book, DecisionView, ReceiptView } from '@engine/contract/live'
import { instrument } from '@engine/fixtures/instruments'
import { real, engine, iso, ref, singleReceipts } from './adapter'
import { blocked, byEntryWindow, byStrategy, byVix, equityCurve, execution, mixBy, summarize, type Closed } from './analyticsStats'
import { reasonText } from './reasonText'
import { wealthWire } from './wealth'
export type Range = 'today' | '7d' | '30d' | 'all'
const DAY = 86_400_000
const RANGES: readonly Range[] = ['today', '7d', '30d', 'all']
const BOOKS: readonly Book[] = ['PAPER', 'LIVE', 'DRY']
export const rangeOf = (text: string | null): Range => RANGES.find((r) => r === text) ?? 'all'
export const bookOf = (text: string | null): Book => BOOKS.find((b) => b === text) ?? (engine.modeView().environment === 'live' ? 'LIVE' : 'PAPER')
const dayIn = (zone: string, ms: number): string => new Intl.DateTimeFormat('en-CA', { timeZone: zone, year: 'numeric', month: '2-digit', day: '2-digit' }).format(ms)
function halfHour(zone: string, ms: number): string {
  const parts = new Intl.DateTimeFormat('en-US', { timeZone: zone, hour: '2-digit', minute: '2-digit', hourCycle: 'h23' }).formatToParts(ms)
  const at = (type: string): number => Number(parts.find((p) => p.type === type)?.value ?? 0)
  return `${String(at('hour') % 24).padStart(2, '0')}:${at('minute') < 30 ? '00' : '30'}`
}
const symbolOf = (r: ReceiptView): string => parseContractId(engine.tradeById(r.tradeId)?.contract ?? '').symbol
const inRange = (r: ReceiptView, range: Range, zone: string): boolean => {
  if (range === 'all') return true
  if (range === 'today') return dayIn(zone, real(r.lastExitTs)) === dayIn(zone, real(engine.market.now))
  return engine.market.now - r.lastExitTs <= (range === '7d' ? 7 : 30) * DAY
}
/** Entry fill minus the entry limit, in ticks of the price the order was filled at. */
function slippageOf(r: ReceiptView, symbol: string): number | null {
  if (r.entryLimit === null) return null
  const fill = parsePx(r.entryVwap)
  return (fill - parsePx(r.entryLimit)) / tickFor(instrument(symbol), fill, r.venue)
}
/** Milliseconds from the first fill to the first protective order the venue acknowledged, read from the trade's own journal. */
function protectionDelay(tradeId: string): number | null {
  const events = engine.timeline(tradeId)
  const fill = events.find((e) => e.type === 'ExecutionConfirmed' && e.data.side === 'BUY')
  const protect = events.find((e) => e.type === 'OrderCreated' && e.data.role === 'PROTECT')
  const acked = protect && events.find((e) => e.type === 'OrderStateChanged' && e.data.order === protect.data.order && e.data.state === 'ACKED')
  return fill && acked ? acked.ts - fill.ts : null
}
const toClosed = (r: ReceiptView, symbol: string): Closed => {
  // Every time on screen is New York time (REQ-UI-047).
  const zone = 'America/New_York'
  return {
    tradeId: ref(r.tradeRef), strategy: r.strategy, direction: r.direction === 'PUT' ? 'PUT' : 'CALL', instrument: symbol, venue: VENUE_LABEL[r.venue], exitReason: r.exitReason || 'UNKNOWN',
    net: parsePx(r.net), returnPct: r.returnPct, enteredAt: r.firstEntryTs, closedAt: r.lastExitTs, holdS: r.holdS, vix: r.vixAtEntry,
    slippageTicks: slippageOf(r, symbol), protectMs: protectionDelay(r.tradeId), zone, bucket: halfHour(zone, real(r.firstEntryTs)),
  }
}
const decisionInRange = (d: DecisionView, range: Range, book: Book): boolean => d.book === book && d.outcome === 'SUPPRESSED' && (range === 'all' || engine.market.now - d.ts <= (range === 'today' ? 1 : range === '7d' ? 7 : 30) * DAY)
function journey() {
  const w = wealthWire(null)
  const row = w.ladder.find((r) => r.state === 'current')
  return {
    plan: w.plan, stage: w.stage, phase: w.progress.phase, currency: w.currency, book: w.capital.book, seed: w.seed, return_pct: w.seed > 0 ? ((w.capital.book - w.seed) / w.seed) * 100 : null,
    week_pnl: w.week.pnl, week_target: w.week.target, week_pct: w.week.pct, next_target: w.progress.next_target, progress_pct: w.progress.pct,
    marks: row ? [{ label: 'T1', value: row.t1 }, { label: 'T2', value: row.t2 }, { label: 'T3', value: row.t3 }, { label: 'Trade start', value: row.trade_start }] : [], capital: w.progress.capital,
  }
}
export function analyticsWire(rangeText: string | null, bookText: string | null) {
  const range = rangeOf(rangeText), book = bookOf(bookText)
  const all = singleReceipts().filter((r) => r.book === book).map((r) => ({ r, symbol: symbolOf(r) })).filter((x) => inRange(x.r, range, instrument(x.symbol).exchangeTz))
  const currencies = [...new Set(all.map((x) => instrument(x.symbol).currency))]
  const currency = currencies.sort((a, b) => all.filter((x) => instrument(x.symbol).currency === b).length - all.filter((x) => instrument(x.symbol).currency === a).length)[0] ?? 'USD'
  const mine = all.filter((x) => instrument(x.symbol).currency === currency)
  const listed = mine.map((x) => ({ r: x.r, c: toClosed(x.r, x.symbol) }))
  const rows = listed.filter((x) => x.r.status !== 'PROVISIONAL').map((x) => x.c)
  const suppressed = engine.decisions.filter((d) => decisionInRange(d, range, book))
  const blockedRows = blocked(suppressed.map((d) => d.reasonCode ?? 'UNKNOWN'))
  return {
    generated_at: iso(), environment: engine.modeView().environment, range, book, currency, other_currency_trades: all.length - mine.length, excluded_pending: listed.length - rows.length,
    summary: summarize(rows), equity: equityCurve(rows).map((p) => ({ ts: iso(p.ts), value: p.value })),
    strategies: byStrategy(rows),
    results: mixBy(rows, (r) => (r.net > 0 ? 'Wins' : r.net < 0 ? 'Losses' : 'Flat')), exits: mixBy(rows, (r) => r.exitReason), directions: mixBy(rows, (r) => r.direction),
    windows: byEntryWindow(rows), vix: byVix(rows),
    blocked: { ...blockedRows, reasons: blockedRows.reasons.map((x) => ({ ...x, reason_text: reasonText(x.reason_code) })) },
    execution: execution(rows), journey: journey(),
  }
}
