// Wire shapes (snake_case, 19-api.md) for the Trade Story page's decisions, scanners and trade
// story, built from the mock engine's views. This is the stand-in for the Rust projector.
import { contractShort, parseContractId } from '@engine/contract/contractId'
import type { ConfigReceiptView, DecisionView, ReceiptView, ScannerView } from '@engine/contract/live'
import { buildDissection } from './dissect'
import { buildCards, buildWaterfall, marketContext } from './journey'
import { exitTitle } from './journey/tradeCards'
import { currencyOf, shortContract } from './journey/util'
import { engine, iso, ref } from './adapter'
/** Stand-in for the reason-code registry (05 §5): the plain-words text the engine would serve for a code. */
const REASON_TEXT: Readonly<Record<string, string>> = {
  TRADE_WINDOW_CLOSED: 'The signal came outside the trade window.',
  SIGNAL_COOLING: 'The scanner is cooling down after its last signal.',
  VOG_NO_GO: 'VOG blocked the entry: the option did not pass its check.',
  VOG_INSUFFICIENT_DATA: 'VOG has too few bars for this contract to judge it.',
  UNAFFORDABLE_PREMIUM: 'The premium is too high for the allocation: not even one contract fits.',
  RISK_MAX_QTY: 'The quantity is above the maximum allowed per contract.',
  KILL_SWITCH: 'The kill switch is on: new entries are blocked.',
  ENTRIES_DISABLED: 'New automated entries are switched off.',
  VENUE_NOT_READY: 'The broker connection is not ready for orders.',
}
export const reasonText = (code: string | null): string | null => (code === null ? null : (REASON_TEXT[code] ?? null))
const tradeRefOf = (engineTradeId: string | null): string | null => {
  const trade = engineTradeId ? engine.tradeById(engineTradeId) : null
  return trade ? ref(trade.ref) : null
}
export const decisionWire = (d: DecisionView) => ({
  decision_id: d.decisionId, ts: iso(d.ts), source: d.source, lane: d.lane, contract: d.contract ? contractShort(d.contract) : null, contract_id: d.contract ?? null, instrument: d.contract ? parseContractId(d.contract).symbol : null,
  direction: d.direction, outcome: d.outcome, reason_code: d.reasonCode, reason_text: reasonText(d.reasonCode), vog: d.vog, vog_reasons: d.vogReasons, indicators: d.indicators,
  gates: d.gates, book: d.book, trade_id: tradeRefOf(d.tradeId), trace_us: d.traceUs,
})
export const scannerWire = (s: ScannerView) => ({
  id: s.id, kind: s.kind, enabled: s.enabled, instrument: s.instrument, direction: s.direction, trigger: s.trigger, timeframe: s.timeframe,
  band: s.band, cooldown_remaining_s: s.cooldownRemainingS, last_signal: s.lastSignal, signals_today: s.signalsToday,
})
export const tapeWire = (row: (typeof engine.tape)[number]) => ({
  ts: iso(row.ts), scanner: row.scanner, contract: contractShort(row.contract), contract_id: row.contract, instrument: parseContractId(row.contract).symbol, trigger: row.trigger, price: row.price, outcome: row.outcome, reason_text: reasonText(row.outcome === 'APPROVED' ? null : row.outcome), decision_id: row.decisionId,
})
const receiptWire = (r: ConfigReceiptView) => ({
  trade_id: ref(r.tradeRef), config_version: r.configVersion, decision_id: r.decisionId, origin: r.origin, rows: r.rows,
  adjustments: r.adjustments.map((a) => ({ ts: iso(a.ts), text: a.text })),
})
const cardWire = (c: ReturnType<typeof buildCards>[number]) => ({ ...c, ts: c.ts === null ? null : iso(c.ts) })
/** A price the receipt really holds: zero means "not filled yet", which is unknown and not a price. */
const priced = (value: string | undefined): number | null => (value !== undefined && Number(value) > 0 ? Number(value) : null)
const sideOf = (contract: string | null): 'CALL' | 'PUT' => (contract?.endsWith(':C') === true ? 'CALL' : 'PUT')
type EngineTrade = NonNullable<ReturnType<typeof engine.tradeByRef>>['trade']
function headerWire(trade: EngineTrade, displayed: string, receipt: ReceiptView | null) {
  return {
    trade_id: displayed, contract: shortContract(trade.contract), direction: sideOf(trade.contract), currency: currencyOf(trade.contract),
    state: trade.state, result: trade.exitReason ? exitTitle(trade.exitReason) : null, qty: trade.qtyOrdered, book: trade.book,
    net_pnl: receipt ? Number(receipt.net) : null, return_pct: receipt?.returnPct ?? null, entry_price: priced(receipt?.entryVwap), exit_price: priced(receipt?.exitVwap),
    held_seconds: receipt?.holdS ?? null, receipt_status: receipt?.status ?? null,
  }
}
/** A trade's story, found by the reference the UI shows (S…). Null when there is no such trade. */
export function storyWire(displayed: string) {
  const found = engine.tradeByRef(`T-${displayed.slice(1)}`)
  const configReceipt = engine.configReceipt(`T-${displayed.slice(1)}`)
  if (!found || !configReceipt) return null
  const { trade } = found
  const decision = engine.decisions.find((d) => d.decisionId === trade.decisionId) ?? null
  const trigger = engine.tape.find((row) => row.decisionId === decision?.decisionId)?.trigger ?? null
  const events = engine.timeline(trade.id)
  const receipt = engine.receiptsView().filter((r) => r.tradeId === trade.id).sort((a, b) => b.revision - a.revision)[0] ?? null
  const story = buildDissection(events, decision, trigger)
  const waterfall = buildWaterfall(decision, events)
  return {
    trade_id: displayed,
    header: headerWire(trade, displayed, receipt),
    cards: buildCards({ trade, decision, events, receipt, trigger }).map(cardWire),
    waterfall: { stages: waterfall.stages, total_ms: waterfall.total_ms, decision_us: waterfall.decision_us },
    market: marketContext(decision),
    phases: story.phases.map((p) => ({ key: p.key, title: p.title, icon: p.icon })),
    steps: story.steps.map((x) => ({ n: x.n, ts: iso(x.ts), phase: x.phase, title: x.title, tone: x.tone, bookkeeping: x.bookkeeping, facts: x.facts.map(([label, value]) => ({ label, value })) })),
    decision: decision ? decisionWire(decision) : null,
    receipt: receiptWire(configReceipt),
  }
}
