// Wire shape (snake_case, 19-api.md /v1/spreads, /v1/spreads/closed, /v1/stats/spreads) of the Spreads page: working combo orders,
// open spreads with their legs and exit levels, spread history from receipts, and the spread statistics of 28 §5. Single-leg
// trades never appear here (REQ-UI-009). Stand-in for the Rust projector; every figure is worked out here.
import { contractShort, parseContractId } from '@engine/contract/contractId'
import { VENUE_LABEL } from '@engine/contract/instrument'
import type { ReceiptView, SpreadView } from '@engine/contract/live'
import { parsePx, type Px } from '@engine/contract/money'
import { tickFor } from '@engine/contract/tick'
import { instrument, TRADEABLE } from '@engine/fixtures/instruments'
import { SESSION_CLOSE } from '@engine/market'
import { payoffCurve } from '@engine/spreadPayoff'
import { breakevens, type LegQuote, type SpreadStructure } from '@engine/spreadPreflight'
import { engine, iso, real, ref } from './adapter'
import { accountWire, inRange, streakWire, type Booked, type Days, type RangeQuery } from './spreadAccount'
import { widthPresets } from './spreadBuilder'
export const STRUCTURE_LABEL: Readonly<Record<string, string>> = { CREDIT_SPREAD: 'Credit spread', DEBIT_SPREAD: 'Debit spread', IRON_CONDOR: 'Iron condor', STRADDLE: 'Straddle', STRANGLE: 'Strangle' }
const STATE_TEXT: Readonly<Record<string, string>> = { ENTRY_WORKING: 'Entering', OPEN: 'Open', EXITING: 'Closing', FLAT_PENDING_FINAL: 'Settling' }
const dollars = (micro: number): number => micro / 1e6
const px = (dec: string): number => parsePx(dec)
const symbolOf = (contract: string): string => parseContractId(contract).symbol
/** Which way the structure leans: a put credit spread or a call debit spread is bullish, the mirror images bearish, the rest neutral. */
function bias(structure: string, legs: readonly { side: string; right: 'C' | 'P' }[]): 'BULLISH' | 'BEARISH' | 'NEUTRAL' {
  if (structure !== 'CREDIT_SPREAD' && structure !== 'DEBIT_SPREAD') return 'NEUTRAL'
  const credit = structure === 'CREDIT_SPREAD'
  const right = legs[0]?.right
  return (credit && right === 'P') || (!credit && right === 'C') ? 'BULLISH' : 'BEARISH'
}
const legText = (contract: string, action: string): string => `${action === 'SELL' ? 'S' : 'B'}${contractShort(contract).split(' ')[1] ?? ''}`
type LegOf = SpreadView['legs'][number]
const strikeOf = (contract: string): number => dollars(parseContractId(contract).strike)
/** How far the market is from a short strike on its safe side, in points and in expected moves. Long legs have no cushion. */
function cushion(l: LegOf, spot: number | null, move: number | null): { pts: number | null; em: number | null } {
  if (l.side !== 'SELL' || spot === null) return { pts: null, em: null }
  const pts = parseContractId(l.contract).right === 'P' ? spot - strikeOf(l.contract) : strikeOf(l.contract) - spot
  return { pts, em: move !== null && move > 0 ? pts / move : null }
}
function legWire(l: LegOf, spot: number | null, move: number | null) {
  const c = cushion(l, spot, move)
  const bid = Number(l.bid), ask = Number(l.ask)
  return {
    contract_id: l.contract, label: contractShort(l.contract), short: legText(l.contract, l.side), side: l.side, right: parseContractId(l.contract).right, strike: strikeOf(l.contract), qty: l.qty,
    fill_px: Number(l.fillPx), bid, ask, mid: (bid + ask) / 2, pnl: Number(l.pnl), cushion_pts: c.pts, cushion_em: c.em,
  }
}
function quoteOf(l: LegOf): LegQuote {
  const id = parseContractId(l.contract)
  const bid: Px = px(l.bid), ask: Px = px(l.ask)
  return { contract: l.contract, side: l.side, ratio: 1, right: id.right, strike: id.strike, bid, ask, mid: Math.round((bid + ask) / 2) }
}
/** The net price that would close the whole spread by crossing every leg's market: buy back the shorts at the ask, sell the longs at the bid. */
function closeNatural(legs: readonly LegOf[]): Px {
  const received = legs.filter((l) => l.side === 'BUY').reduce((n, l) => n + px(l.bid), 0)
  const paid = legs.filter((l) => l.side === 'SELL').reduce((n, l) => n + px(l.ask), 0)
  return Math.abs(received - paid)
}
const exitsWire = (v: SpreadView) => ({ take_profit_pct: v.exits.takeProfitPct, stop_loss_pct: v.exits.stopLossPct, eod: v.exits.eod, armed: v.state === 'OPEN' && v.book !== 'DRY' })
function openWire(v: SpreadView) {
  const symbol = symbolOf(v.legs[0]?.contract ?? '')
  const inst = instrument(symbol)
  const mult = inst.multiplier
  const entry = px(v.netEntry), now = px(v.netNow), width = px(v.width)
  const exits = v.exits
  const spot = engine.market.underlying(symbol)?.px ?? null
  const move = engine.intelView(symbol)?.expectedMove ?? null
  const legs = v.legs.map((l) => legWire(l, spot, move))
  const quotes: LegQuote[] = v.legs.map((l) => quoteOf(l))
  const unlimited = v.structure === 'STRADDLE' || v.structure === 'STRANGLE'
  return {
    trade_id: ref(v.tradeRef), symbol, currency: inst.currency, structure: v.structure, structure_label: STRUCTURE_LABEL[v.structure] ?? v.structure, bias: bias(v.structure, legs),
    legs, leg_text: legs.map((l) => l.short).join(' '), qty: v.qty, multiplier: mult, credit: v.credit, entry_net: dollars(entry), current_net: dollars(now),
    close_natural_net: dollars(closeNatural(v.legs)), tick: dollars(tickFor(inst, now)), target_net: dollars(px(exits.takeProfitNet)), stop_net: dollars(px(exits.stopLossNet)), spot, expected_move: move, breakevens: breakevens(v.structure as SpreadStructure, quotes, entry).map(dollars),
    pnl: Number(v.pnl), pct_of_max: v.pctOfMax, max_loss: Number(v.maxLoss), max_profit: unlimited ? null : dollars(Math.round(v.credit ? entry * v.qty * mult : (width - entry) * v.qty * mult)), width: dollars(width),
    held_s: Math.max(0, Math.round((engine.market.now - v.openedTs) / 1000)), venue: VENUE_LABEL[v.venue], origin: 'MANUAL', state: v.state, state_text: STATE_TEXT[v.state] ?? v.state,
    exits: exitsWire(v), wealth_plan: v.wealthPlan, book: v.book, opened_at: iso(v.openedTs), working: v.working !== null,
    payoff: payoffCurve(v.legs.map((l) => { const id = parseContractId(l.contract); return { side: l.side, ratio: 1, right: id.right, strike: id.strike } }), entry, v.credit, v.qty, mult).map((p) => ({ price: dollars(p.price), pnl: dollars(p.pnl) })),
  }
}
function workingWire(v: SpreadView) {
  const o = v.working
  if (!o) return null
  const symbol = symbolOf(v.legs[0]?.contract ?? '')
  return {
    order_id: o.orderId, trade_id: ref(v.tradeRef), symbol, structure_label: STRUCTURE_LABEL[v.structure] ?? v.structure, qty: v.qty, side: o.side, role: o.role === 'EXIT' ? 'EXIT' : 'ENTRY',
    net: Number(o.net), market_net: Number(o.marketNet), natural_net: Number(o.naturalNet), tick: Number(o.tick), width: dollars(px(v.width)), credit: v.credit, state: o.state, age_s: Math.round(o.ageMs / 1000),
    venue: VENUE_LABEL[v.venue], book: v.book, currency: instrument(symbol).currency, legs: v.legs.map((l) => legWire(l, null, null)), leg_text: v.legs.map((l) => legText(l.contract, l.side)).join(' '),
  }
}
interface Closed { r: ReceiptView; spread: NonNullable<ReturnType<typeof engine.tradeById>>['spread'] & object; structure: string; qty: number; symbol: string }
/** The latest revision of every closed spread receipt, newest first. A provisional one is listed, and left out of the statistics. */
function closedReceipts(): Closed[] {
  const latest = new Map<string, ReceiptView>()
  for (const r of engine.receiptsView('SPREAD')) {
    const kept = latest.get(r.receiptId)
    if (!kept || kept.revision < r.revision) latest.set(r.receiptId, r)
  }
  return [...latest.values()].sort((a, b) => b.lastExitTs - a.lastExitTs).flatMap((r) => {
    const t = engine.tradeById(r.tradeId)
    return t?.spread ? [{ r, spread: t.spread, structure: t.structure, qty: t.qtyOrdered, symbol: symbolOf(t.spread.legs[0]?.contract ?? '') }] : []
  })
}
/** Each leg of a closed spread with the price it was filled at going in and coming out, from the receipt's lots (REQ-SPR-006, REQ-UI-031). */
function legFills(c: Closed) {
  return c.spread.legs.map((l) => {
    const lot = c.r.lots.find((x) => x.contract === l.contract)
    const id = parseContractId(l.contract)
    return { short: legText(l.contract, l.side), label: contractShort(l.contract), side: l.side, right: id.right, strike: strikeOf(l.contract), qty: c.qty * l.ratio, fill_in: lot ? Number(lot.costPx) : null, fill_out: lot?.exitVwap == null ? null : Number(lot.exitVwap) }
  })
}
function historyWire(c: Closed) {
  const { r, spread } = c
  const inst = instrument(c.symbol)
  const entry = spread.netEntry, units = c.qty * inst.multiplier
  const gross = px(r.gross)
  const close = Math.max(0, spread.credit ? entry - gross / units : entry + gross / units)
  const net = px(r.net)
  const lossTotal = spread.credit ? (spread.width - entry) * units : entry * units
  return {
    trade_id: ref(r.tradeRef), symbol: c.symbol, currency: inst.currency, structure: c.structure, structure_label: STRUCTURE_LABEL[c.structure] ?? c.structure, qty: c.qty, credit: spread.credit,
    direction: bias(c.structure, spread.legs.map((l) => ({ side: l.side, right: parseContractId(l.contract).right }))), width: dollars(spread.width), risk: dollars(lossTotal), legs: legFills(c),
    entry_net: dollars(entry), close_net: dollars(Math.round(close)), gross: dollars(gross), fees: dollars(px(r.fees)), net: dollars(net), return_pct: lossTotal > 0 ? (net / lossTotal) * 100 : null,
    credit_captured_pct: spread.credit && entry > 0 ? ((entry - close) / entry) * 100 : null, held_s: r.holdS, venue: VENUE_LABEL[r.venue], exit_reason: r.exitReason || 'UNKNOWN',
    closed_at: iso(r.lastExitTs), receipt_status: r.status, wealth_plan: r.wealthPlan, book: r.book,
  }
}
const dayIn = (zone: string, ms: number): string => new Intl.DateTimeFormat('en-CA', { timeZone: zone, year: 'numeric', month: '2-digit', day: '2-digit' }).format(ms)
type History = ReturnType<typeof historyWire>
const mean = (xs: readonly number[]): number | null => (xs.length ? xs.reduce((a, b) => a + b, 0) / xs.length : null)
/** Per structure: trades, win rate, how much of the credit was kept, how many exits were breaches, and the net result. */
function statsWire(rows: readonly History[]) {
  const counted = rows.filter((h) => h.book !== 'DRY' && h.receipt_status !== 'PROVISIONAL')
  const structures = [...new Set(counted.map((h) => h.structure))]
  return {
    by_structure: structures.map((s) => {
      const mine = counted.filter((h) => h.structure === s)
      const kept = mine.flatMap((h) => (h.credit_captured_pct === null ? [] : [h.credit_captured_pct]))
      return { structure: s, label: STRUCTURE_LABEL[s] ?? s, trades: mine.length, win_rate: (mine.filter((h) => h.net > 0).length / mine.length) * 100, avg_credit_kept_pct: mean(kept), breaches: mine.filter((h) => h.exit_reason.includes('BREACH')).length, net: mine.reduce((a, h) => a + h.net, 0) }
    }),
    exits: [...new Set(counted.map((h) => h.exit_reason))].map((reason) => {
      const mine = counted.filter((h) => h.exit_reason === reason)
      return { reason, count: mine.length, share: (mine.length / counted.length) * 100, avg_net: mean(mine.map((h) => h.net)) }
    }).sort((a, b) => b.count - a.count),
    counted: counted.length, dry_run_left_out: rows.filter((h) => h.book === 'DRY').length, provisional_left_out: rows.filter((h) => h.book !== 'DRY' && h.receipt_status === 'PROVISIONAL').length,
  }
}
function setupWire() {
  const cfg = engine.config
  return {
    structures: Object.entries(STRUCTURE_LABEL).map(([key, label]) => ({ key, label, enabled: cfg.bool(`spread.structure.${key.toLowerCase()}.enabled`) })),
    venues: engine.venuesView().map((v) => ({ id: v.venue, label: VENUE_LABEL[v.venue], state: v.state, linked: v.state !== 'NOT_LINKED', combo: v.combo })),
    instruments: TRADEABLE.map((i) => ({ symbol: i.symbol, width_presets: widthPresets(i.symbol), multiplier: i.multiplier, currency: i.currency })),
    defaults: { symbol: engine.focus, width: cfg.num('spread.default_width'), delta: cfg.num('spread.default_delta'), price_mode: String(cfg.get('spread.price_mode')).toUpperCase(), take_profit_pct: cfg.num('spread.take_profit_pct') * 100, stop_loss_pct: cfg.num('spread.stop_loss_pct') * 100 },
    wealth_plans: Object.keys(engine.wealth.ladders).map((plan) => ({ plan, active: plan === engine.wealth.active })),
    sizing: { amounts: [250, 500, 1000, 2500, 5000], quantities: [1, 2, 5, 10, 25], default_amount: 500 },
  }
}
/** The one currency the headline figures are in; null when open and closed spreads are in more than one, so no figure is added across currencies. */
function kpiCurrency(rows: readonly { currency: string }[]): string | null {
  const seen = [...new Set(rows.map((r) => r.currency))]
  return seen.length === 0 ? instrument(engine.focus).currency : seen.length === 1 ? (seen[0] ?? null) : null
}
const DAY_MS = 86_400_000
/** A closed spread's day, and the day `n` days before today, in the market zone of its instrument. */
const days: Days<History> = {
  of: (h) => dayIn(instrument(h.symbol).exchangeTz, Date.parse(h.closed_at)),
  ago: (h, n) => dayIn(instrument(h.symbol).exchangeTz, real(engine.market.now) - n * DAY_MS),
}
const counts = (h: History): boolean => h.book !== 'DRY' && h.receipt_status !== 'PROVISIONAL'
const booked = (h: History): Booked => ({ net: h.net, held_s: h.held_s, closed_at: h.closed_at, direction: h.direction, width: h.width })
/** What the open book risks: the most it could make, and the short strike nearest the market, in points and in expected moves. */
function riskWire(open: readonly ReturnType<typeof openWire>[]) {
  const shorts = open.flatMap((o) => o.legs.filter((l) => l.side === 'SELL' && l.cushion_pts !== null).map((l) => ({ trade_id: o.trade_id, label: l.label, pts: l.cushion_pts, em: l.cushion_em })))
  const nearest = [...shorts].sort((a, b) => (a.em ?? a.pts ?? 0) - (b.em ?? b.pts ?? 0))[0]
  return {
    max_profit: open.some((o) => o.max_profit === null) ? null : open.reduce((a, o) => a + (o.max_profit ?? 0), 0),
    nearest_short: nearest === undefined || nearest.pts === null ? null : { trade_id: nearest.trade_id, label: nearest.label, cushion_pts: nearest.pts, cushion_em: nearest.em },
  }
}
const NO_RANGE: RangeQuery = { range: null, from: null, to: null }
export function spreadsWire(query: RangeQuery = NO_RANGE) {
  const live = engine.spreadsView()
  const everything = closedReceipts().map(historyWire)
  const history = everything.filter((h) => inRange(h, query, days))
  const closedToday = everything.filter((h) => days.of(h) === days.ago(h, 0))
  const open = live.filter((v) => v.state === 'OPEN' || v.state === 'EXITING').map(openWire)
  const mode = engine.modeView()
  const unrealized = open.reduce((a, o) => a + o.pnl, 0), realizedToday = closedToday.reduce((a, h) => a + h.net, 0)
  return {
    generated_at: iso(), environment: mode.environment.toUpperCase(), real_money: mode.environment === 'live', dry_run: mode.dryRun[mode.environment], kill_switch: mode.killSwitch,
    kpis: { currency: kpiCurrency([...open, ...closedToday]), open: open.length, unrealized, at_risk: open.reduce((a, o) => a + o.max_loss, 0), closed_today: closedToday.length, closed_today_pnl: realizedToday, total_today: unrealized + realizedToday, session_seconds_left: Math.max(0, Math.round((SESSION_CLOSE - engine.market.now) / 1000)) },
    working: live.flatMap((v) => { const w = workingWire(v); return w ? [w] : [] }), open, history, stats: statsWire(history), account: accountWire(history.filter(counts).map(booked)),
    streak: streakWire(everything.filter(counts).map(booked)), risk: riskWire(open), range: { range: query.range ?? 'all', from: query.from, to: query.to }, setup: setupWire(),
  }
}
