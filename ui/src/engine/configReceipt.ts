// Builds a trade's ConfigReceipt view: the settings its entry decision used, what each gate
// observed, and every change made after entry. Pure: the engine hands it the facts it holds.
import type { Trade } from './authority'
import { fmtPx } from './contract/money'
import type { ConfigReceiptView, DecisionView, ReceiptRow, TimelineEvent } from './contract/live'
const ADJUSTMENT_TYPES = new Set(['PolicyChanged', 'StopLadder', 'ShieldStateChanged', 'ProtectionChanged', 'SpreadExitsChanged', 'SpreadPriceChanged'])
const text = (value: unknown): string => (typeof value === 'string' || typeof value === 'number' || typeof value === 'boolean' ? String(value) : '—')
const num = (value: unknown): number | null => (typeof value === 'number' ? value : null)
const setting = (t: Trade, key: string): string => text(t.cfg[key])
const percent = (value: unknown): string => (typeof value === 'number' ? `${String(Math.round(value * 100))}%` : '—')
const price = (value: unknown): string => (typeof value === 'number' ? value.toFixed(2) : '—')
/** Why a trade has no sizing: the owner placed it, or its decision record is not stored. */
const unsized = (t: Trade): string => (t.origin === 'MANUAL' ? 'manual order, not sized by the plan' : 'no decision record is stored for this trade')
function sizingRows(t: Trade, d: DecisionView | null): ReceiptRow[] {
  const sizing = d?.gates.find((g) => g.gate === 'sizing')
  const qty = num(sizing?.values.qty) ?? t.qtyOrdered
  const raw = sizing?.values.raw
  const cap = num(t.cfg['wealth.max_contracts_cap'])
  const maxQty = num(t.cfg['risk.max_qty_per_contract'])
  return [
    { setting: 'Allocation per trade', configured: `${percent(t.cfg['wealth.allocation_pct'])} of the wealth level`, observed: sizing ? `capital ${text(sizing.values.capital)} gives ${text(raw)} contracts` : unsized(t), within: null },
    { setting: 'Rounding', configured: setting(t, 'wealth.rounding_mode'), observed: sizing ? `${text(raw)} became ${String(qty)}` : '—', within: null },
    { setting: 'Contract cap', configured: cap === null || cap <= 0 ? 'no cap' : String(cap), observed: `${String(qty)} contracts`, within: cap === null || cap <= 0 ? null : qty <= cap },
    { setting: 'Maximum quantity per contract', configured: text(maxQty), observed: `${String(t.qtyOrdered)} ordered`, within: maxQty === null ? null : t.qtyOrdered <= maxQty },
  ]
}
function exitRows(t: Trade, events: readonly TimelineEvent[]): ReceiptRow[] {
  const placed = t.desiredPx === null ? 'no target placed' : `target sell at ${fmtPx(t.desiredPx)} (${t.desiredReason})`
  const shield = [...events].reverse().find((e) => e.type === 'ShieldStateChanged')
  return [
    { setting: 'Target', configured: `${String(Math.round(t.targetPct * 100))}% of the premium`, observed: placed, within: null },
    { setting: 'Shield', configured: t.shield ?? 'none (manual order)', observed: shield ? shield.text : 'not triggered', within: null },
  ]
}
export function buildConfigReceipt(t: Trade, d: DecisionView | null, events: readonly TimelineEvent[], entryFill: string | null): ConfigReceiptView {
  const entry: ReceiptRow = { setting: 'Entry price', configured: d ? price(d.gates.find((g) => g.gate === 'sizing')?.values.price) : 'limit set by the owner', observed: entryFill === null ? 'not filled' : `filled at ${entryFill}`, within: null }
  return {
    tradeRef: t.ref, configVersion: t.configVersion, decisionId: t.decisionId, origin: t.origin,
    rows: [...sizingRows(t, d), entry, ...exitRows(t, events)],
    adjustments: events.filter((e) => ADJUSTMENT_TYPES.has(e.type) && e.ts > (t.openedTs ?? t.createdTs)).map((e) => ({ ts: e.ts, text: e.text })),
  }
}
