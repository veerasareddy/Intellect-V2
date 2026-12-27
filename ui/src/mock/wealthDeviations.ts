// PLAN_DEVIATIONs (15 §8.3, REQ-WM-012): every time what was executed differs from what the plan specified, with the
// planned and executed quantity and dollars side by side. Derived only from what the engine journaled with each decision
// and trade; a kind the engine does not yet record (TICK_SNAP, TARGET_CHANGED) is not listed and not invented.
import type { DecisionView } from '@engine/contract/live'
import { instrument } from '@engine/fixtures/instruments'
import { parseContractId } from '@engine/contract/contractId'
import { engine, iso, ref } from './adapter'
import { reasonText } from './reasonText'
type Kind = 'QTY_ROUNDED' | 'CAP_APPLIED' | 'PARTIAL_FILL' | 'RAIL_REFUSED' | 'ENTRY_MISSED'
interface Deviation {
  id: string; kind: Kind; ts: string; decision_id: string; trade_id: string | null; plan: string; currency: string
  planned_qty: number | null; executed_qty: number; planned_dollars: number | null; executed_dollars: number; reason: string
}
const num = (v: unknown): number | null => (typeof v === 'number' && Number.isFinite(v) ? v : null)
const str = (v: unknown): string => (typeof v === 'string' ? v : '')
const MISSED = new Set(['KILL_SWITCH', 'FEED_STALE', 'ENTRIES_DISABLED', 'VENUE_NOT_READY', 'ENTRIES_BLOCKED'])
const planOfLane = (lane: string): string => String(engine.config.get(`lane.${lane}.wealth_plan`))
const sizingOf = (d: DecisionView): Record<string, unknown> | null => d.gates.find((g) => g.gate === 'sizing')?.values ?? null
const currencyOf = (d: DecisionView): string => (d.contract ? instrument(parseContractId(d.contract).symbol).currency : 'USD')
const base = (d: DecisionView, kind: Kind, plan: string): Pick<Deviation, 'id' | 'kind' | 'ts' | 'decision_id' | 'plan' | 'currency'> & { trade_id: string | null } => {
  const trade = d.tradeId ? engine.tradeById(d.tradeId) : null
  return { id: `${d.decisionId}:${kind}`, kind, ts: iso(d.ts), decision_id: d.decisionId, trade_id: trade ? ref(trade.ref) : null, plan, currency: currencyOf(d) }
}
interface Sized { qty: number; raw: number; one: number; uncapped: number; budget: number; rounding: string; cap: number | null; capped: boolean }
/** All of the named numbers, or null when any is missing: a sizing record with a gap is not trusted. */
function numbers<K extends string>(v: Record<string, unknown> | null, keys: readonly K[]): Record<K, number> | null {
  const picked = keys.map((k) => num(v?.[k]))
  return picked.every((x) => x !== null) ? (Object.fromEntries(keys.map((k, i) => [k, picked[i]])) as Record<K, number>) : null
}
/** What the sizer journaled with the decision, or null when it did not size (nothing was bought, so nothing deviated). */
function sizedOf(d: DecisionView): Sized | null {
  const v = sizingOf(d)
  const n = numbers(v, ['qty', 'raw', 'one_contract', 'uncapped_qty', 'budget'] as const)
  if (n === null || n.qty < 1) return null
  return { qty: n.qty, raw: n.raw, one: n.one_contract, uncapped: n.uncapped_qty, budget: n.budget, rounding: str(v?.rounding), cap: num(v?.cap), capped: v?.capped === true }
}
/** Rounding or a cap changed the quantity the budget allowed; both are recorded by the sizer with the decision. */
function sizingDeviations(d: DecisionView, plan: string): Deviation[] {
  const z = sizedOf(d)
  if (z === null) return []
  const rounded: Deviation = { ...base(d, 'QTY_ROUNDED', plan), planned_qty: z.raw, executed_qty: z.uncapped, planned_dollars: z.budget, executed_dollars: z.uncapped * z.one, reason: `Rounded ${z.rounding}: ${z.raw.toFixed(2)} contracts became ${String(z.uncapped)}.` }
  const capped: Deviation = { ...base(d, 'CAP_APPLIED', plan), planned_qty: z.uncapped, executed_qty: z.qty, planned_dollars: z.uncapped * z.one, executed_dollars: z.qty * z.one, reason: `The contract cap of ${String(z.cap)} reduced the order.` }
  return [...(Math.abs(z.raw - z.uncapped) > 0.005 ? [rounded] : []), ...(z.capped ? [capped] : [])]
}
/** A signal the plan sized but the engine refused or could not enter: planned dollars against none executed. */
function refusalDeviation(d: DecisionView, plan: string): Deviation[] {
  const code = d.reasonCode ?? ''
  const kind: Kind | null = code.startsWith('RISK_') ? 'RAIL_REFUSED' : MISSED.has(code) ? 'ENTRY_MISSED' : null
  const v = sizingOf(d)
  const qty = num(v?.qty), one = num(v?.one_contract)
  if (kind === null || d.outcome !== 'SUPPRESSED' || qty === null || one === null) return []
  return [{ ...base(d, kind, plan), planned_qty: qty, executed_qty: 0, planned_dollars: qty * one, executed_dollars: 0, reason: reasonText(code) ?? code }]
}
const WORKING = new Set(['ACKED', 'PARTIAL', 'SUBMITTING', 'CREATED', 'REPLACE_PENDING', 'CANCEL_PENDING'])
/** An entry that ended with fewer contracts than were ordered. */
function partialFills(plan: string): Deviation[] {
  const out: Deviation[] = []
  for (const account of engine.allAccounts()) {
    for (const trade of account.trades.values()) {
      const order = account.orders.get(trade.entryOrderId)
      const ended = order !== undefined && !WORKING.has(order.state) && order.filled > 0 && order.filled < trade.qtyOrdered
      if (trade.wealthPlan !== plan || trade.book === 'DRY' || trade.contract === null || !ended) continue
      const inst = instrument(parseContractId(trade.contract).symbol)
      const one = ((order.limit ?? 0) / 1e6) * inst.multiplier
      out.push({ id: `${trade.id}:PARTIAL_FILL`, kind: 'PARTIAL_FILL', ts: iso(trade.createdTs), decision_id: trade.decisionId ?? '', trade_id: ref(trade.ref), plan, currency: inst.currency,
        planned_qty: trade.qtyOrdered, executed_qty: order.filled, planned_dollars: trade.qtyOrdered * one, executed_dollars: order.filled * one, reason: `${String(order.filled)} of ${String(trade.qtyOrdered)} filled; the rest was cancelled.` })
    }
  }
  return out
}
export function deviationsFor(plan: string): Deviation[] {
  const decisions = engine.decisions.filter((d) => d.book !== 'DRY' && planOfLane(d.lane) === plan)
  return [...decisions.flatMap((d) => [...sizingDeviations(d, plan), ...refusalDeviation(d, plan)]), ...partialFills(plan)].sort((a, b) => b.ts.localeCompare(a.ts))
}
