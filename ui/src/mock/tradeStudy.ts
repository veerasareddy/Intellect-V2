// A closed trade laid out to learn from: the instrument's 15-minute chart and the option's 2-minute chart around the trade, each with the
// moment it was bought and the moment it was sold, and a short account of how it was taken. Stand-in for the Rust projector: the engine
// holds the fills, the bars and the decision; this only cuts a window of bars around the trade and says where the fills fall.
import { contractShort, parseContractId } from '@engine/contract/contractId'
import { fmtPx } from '@engine/contract/money'
import { instrument } from '@engine/fixtures/instruments'
import { engine, iso, real } from './adapter'
import { manualBars } from './manualBars'
type Wire = ReturnType<typeof manualBars>
const PAD_BEFORE = { '15m': 14, '2m': 30 } as const
const PAD_AFTER = { '15m': 8, '2m': 20 } as const
/** The index of the last bar that had started by the engine's time `simMs` (a bar's stamp is its start, on the same shifted clock as every instant on the wire), or -1 when that is before the first bar. */
const barIndexAt = (bars: readonly { t: string }[], simMs: number): number => bars.reduce((found, b, i) => (Date.parse(b.t) <= real(simMs) ? i : found), -1)
const cut = <T>(list: readonly T[], from: number, to: number): T[] => list.slice(from, to)
/** The same window of every series, so lines stay lined up with the candles. The indicators were worked out over all the bars first, so a line is already warm at the window's edge. */
function windowed(w: Wire, from: number, to: number) {
  return {
    ...w, bars: cut(w.bars, from, to), ha: cut(w.ha, from, to), sma18: cut(w.sma18, from, to), vwap: cut(w.vwap, from, to),
    ema: Object.fromEntries(Object.entries(w.ema).map(([k, v]) => [k, cut(v, from, to)])), hma: Object.fromEntries(Object.entries(w.hma).map(([k, v]) => [k, cut(v, from, to)])),
    moxy: { ...w.moxy, points: cut(w.moxy.points, from, to) },
  }
}
/** The window around the trade: a little before the buy and a little after the sell, never outside the bars that exist. */
function around(w: Wire, frame: '15m' | '2m', entryMs: number, exitMs: number) {
  const first = barIndexAt(w.bars, entryMs), last = barIndexAt(w.bars, exitMs)
  const from = Math.max(0, (first < 0 ? 0 : first) - PAD_BEFORE[frame])
  const to = Math.min(w.bars.length, (last < 0 ? w.bars.length : last) + PAD_AFTER[frame] + 1)
  return { chart: windowed(w, from, to), covered: first >= 0 }
}
/** Every fill of the trade, in the order it happened, with the option's price and the instrument's own price at that moment (recorded by the engine when the fill was booked, not looked up later). */
function fillsWire(tradeId: string) {
  const execs = engine.allAccounts().flatMap((a) => [...a.execs.values()]).filter((e) => e.tradeId === tradeId).sort((x, y) => x.ts - y.ts)
  return execs.map((e) => ({ t: iso(e.ts), side: e.side, qty: e.qty, option_price: Number(fmtPx(e.px)), underlying_price: e.ux }))
}
function howWire(tradeId: string) {
  const trade = engine.tradeById(tradeId)
  const decision = engine.decisions.find((d) => d.decisionId === trade?.decisionId) ?? null
  const trigger = engine.tape.find((row) => row.decisionId === decision?.decisionId)?.trigger ?? null
  const target = trade === null ? null : Math.round(trade.targetPct * 1000) / 10
  return { by_hand: decision === null, scanner: decision?.source ?? null, trigger, vog: decision?.vog ?? null, shield: trade?.shield ?? null, target_pct: target }
}
export function studyWire(displayed: string) {
  const found = engine.tradeByRef(`T-${displayed.slice(1)}`)
  const receipt = found ? engine.receiptsView().filter((r) => r.tradeId === found.trade.id).sort((a, b) => b.revision - a.revision)[0] ?? null : null
  if (!found || !receipt || found.trade.structure !== 'SINGLE' || found.trade.contract === null) return null
  const { trade } = found
  const contract = trade.contract ?? ''
  const symbol = parseContractId(contract).symbol
  const inst = instrument(symbol)
  const slow = manualBars(symbol, '15m', null)
  const under = around(slow, '15m', receipt.firstEntryTs, receipt.lastExitTs)
  const option = around(manualBars(symbol, '2m', contract), '2m', receipt.firstEntryTs, receipt.lastExitTs)
  return {
    trade_id: displayed, symbol, contract_id: contract, contract_label: contractShort(contract), currency: inst.currency, zone: inst.exchangeTz, direction: receipt.direction, qty: receipt.qty, strategy: receipt.strategy,
    exit_reason: receipt.exitReason || null, pnl: Number(receipt.net), return_pct: receipt.returnPct,
    entry: { t: iso(receipt.firstEntryTs), option_price: Number(receipt.entryVwap) },
    exit: { t: iso(receipt.lastExitTs), option_price: Number(receipt.exitVwap) },
    fills: fillsWire(trade.id),
    underlying: { frame: '15m', covered: under.covered, bars: under.chart }, option: { frame: '2m', covered: option.covered, bars: option.chart }, how: howWire(trade.id),
  }
}
