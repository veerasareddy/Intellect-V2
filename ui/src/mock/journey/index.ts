// The journey of a trade for the Trade Story page: stage cards, where the time went, and the market
// at entry. Stand-in for the Rust projector (REQ-UI-039).
import type { DecisionView, ReceiptView, TimelineEvent } from '@engine/contract/live'
import type { Trade } from '@engine/authority'
import { optionCard, signalCard, sizingCard, strategyCard, vogCard } from './decisionCards'
import { entryCard, exitCard, planCard, protectionCard, settlementCard } from './tradeCards'
import { num, pct, type Card, type Chip } from './types'
import { fills, firstTs, last } from './util'
export interface JourneyInput { trade: Trade; decision: DecisionView | null; events: readonly TimelineEvent[]; receipt: ReceiptView | null; trigger: string | null }
export function buildCards(i: JourneyInput): Card[] {
  const { trade, decision, events, receipt, trigger } = i
  const decided = decision ? [signalCard(decision, trigger), strategyCard(decision), vogCard(decision), optionCard(decision), sizingCard(decision, trade)] : []
  const all = [...decided, planCard(trade, decision !== null), entryCard(trade, events, decision), protectionCard(trade, events), exitCard(trade, events, receipt), settlementCard(trade, events)]
  return all.filter((c): c is Card => c !== null)
}
export interface Stage { key: string; label: string; ms: number }
const span = (a: number | null, b: number | null): number | null => (a === null || b === null || b < a ? null : b - a)
interface Marks { decision: number | null; created: number | null; acked: number | null; firstBuy: number | null; lastBuy: number | null; protect: number | null; firstSell: number | null; lastSell: number | null; closed: number | null }
function marks(d: DecisionView | null, events: readonly TimelineEvent[]): Marks {
  const buys = fills(events, 'BUY'), sells = fills(events, 'SELL')
  return {
    decision: d?.ts ?? null,
    created: firstTs(events, (e) => e.type === 'OrderCreated' && e.data.role === 'ENTRY'),
    acked: firstTs(events, (e) => e.type === 'OrderStateChanged' && e.data.state === 'ACKED'),
    protect: firstTs(events, (e) => e.type === 'OrderCreated' && e.data.role === 'PROTECT'),
    closed: firstTs(events, (e) => e.type === 'TradeStateChanged' && e.data.state === 'CLOSED_FINAL'),
    firstBuy: buys[0]?.ts ?? null, lastBuy: last(buys)?.ts ?? null, firstSell: sells[0]?.ts ?? null, lastSell: last(sells)?.ts ?? null,
  }
}
/** Where the time went, from the journal's own timestamps. A stage is listed only when both of its ends were recorded. */
export function buildWaterfall(d: DecisionView | null, events: readonly TimelineEvent[]): { stages: Stage[]; total_ms: number | null; decision_us: number | null } {
  const m = marks(d, events)
  const rows: { key: string; label: string; ms: number | null }[] = [
    { key: 'send', label: 'Decision to order sent', ms: span(m.decision, m.created) },
    { key: 'ack', label: 'Order sent to acknowledged', ms: span(m.created, m.acked) },
    { key: 'first', label: 'Acknowledged to first fill', ms: span(m.acked, m.firstBuy) },
    { key: 'complete', label: 'First fill to entry complete', ms: span(m.firstBuy, m.lastBuy) },
    { key: 'protect', label: 'First fill to protection placed', ms: span(m.firstBuy, m.protect) },
    { key: 'hold', label: 'Entry complete to exit', ms: span(m.lastBuy, m.firstSell) },
    { key: 'settle', label: 'Exit to final receipt', ms: span(m.lastSell, m.closed) },
  ]
  return { stages: rows.flatMap((r) => (r.ms === null ? [] : [{ key: r.key, label: r.label, ms: r.ms }])), total_ms: span(m.decision ?? m.created, m.firstBuy), decision_us: d?.traceUs.total ?? null }
}
/** The market when the decision was made, as it was journaled with it. */
export function marketContext(d: DecisionView | null): Chip[] {
  const snap = d?.snapshot
  if (!snap) return []
  const vixTone = snap.vix === null ? undefined : snap.vix > 25 ? 'bad' : snap.vix > 20 ? 'warn' : 'good'
  return [
    ...(snap.spot ? [num(snap.spot.symbol, snap.spot.px, 2, 'cyan'), num('ATM strike', snap.spot.atm, 0)] : []),
    num('VIX', snap.vix, 2, vixTone),
    ...(snap.intel ? [pct('ATM IV', snap.intel.atmIv, 1), num('IV rank', snap.intel.ivRank, 0), num('Expected move', snap.intel.expectedMove, 2), num('Put/call ratio', snap.intel.pcr, 2), num('Max pain', snap.intel.maxPain, 0), num('Net GEX', snap.intel.netGex, 0)] : []),
  ]
}
