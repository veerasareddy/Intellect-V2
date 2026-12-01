// Reading a spread request: the legs and prices a ticket sent, turned into what pre-flight needs, and the key a pre-flight token is
// bound to so it can only place exactly what was checked (REQ-API-006). Nothing here trusts the shape of the body.
import { parseContractId } from './contract/contractId'
import { parsePx, type Px } from './contract/money'
import type { LegQuote, PriceMode, SpreadInput, SpreadStructure } from './spreadPreflight'
interface QuoteSource { quote: (contract: string) => { bid: Px; ask: Px; mid: Px } | undefined }
export interface RequestedLeg { readonly contract: string; readonly side: 'BUY' | 'SELL'; readonly ratio: number }
const STRUCTURES: readonly SpreadStructure[] = ['CREDIT_SPREAD', 'DEBIT_SPREAD', 'IRON_CONDOR', 'STRADDLE', 'STRANGLE']
const text = (v: unknown): string => (typeof v === 'string' || typeof v === 'number' ? String(v) : '')
const isRecord = (v: unknown): v is Record<string, unknown> => typeof v === 'object' && v !== null
/** The legs of a request, or null when any is not a contract with a side and a whole ratio. */
export function legsOf(value: unknown): RequestedLeg[] | null {
  if (!Array.isArray(value) || value.length === 0) return null
  const legs: RequestedLeg[] = []
  for (const item of value as unknown[]) {
    if (!isRecord(item)) return null
    const side = item.side === 'SELL' ? 'SELL' : item.side === 'BUY' ? 'BUY' : null
    const ratio = Number(item.ratio ?? 1)
    if (side === null || typeof item.contract !== 'string' || !Number.isInteger(ratio) || ratio < 1) return null
    legs.push({ contract: item.contract, side, ratio })
  }
  return legs
}
export const structureOf = (v: unknown): SpreadStructure | null => STRUCTURES.find((s) => s === v) ?? null
function quoteLegs(legs: readonly RequestedLeg[], market: QuoteSource): LegQuote[] | null {
  const out: LegQuote[] = []
  for (const l of legs) {
    const q = market.quote(l.contract)
    if (!q) return null
    const id = parseContractId(l.contract)
    out.push({ contract: l.contract, side: l.side, ratio: l.ratio, right: id.right, strike: id.strike, bid: q.bid, ask: q.ask, mid: q.mid })
  }
  return out
}
/** The pre-flight input for a request body, or the reason it cannot be read. */
export function spreadInputOf(b: Record<string, unknown>, market: QuoteSource, planCapital: number): { ok: true; input: SpreadInput } | { ok: false; code: string; message: string } {
  const structure = structureOf(b.structure)
  const requested = legsOf(b.legs)
  if (!structure) return { ok: false, code: 'UNKNOWN_STRUCTURE', message: 'The structure must be one of the five the spread desk supports' }
  if (!requested) return { ok: false, code: 'INVALID_LEGS', message: 'A spread needs at least one leg, each a contract with a side' }
  const legs = quoteLegs(requested, market)
  if (!legs) return { ok: false, code: 'UNKNOWN_CONTRACT', message: 'A leg has no quote' }
  const mode = b.price_mode === 'NATURAL' || b.price_mode === 'CUSTOM' ? (b.price_mode as PriceMode) : 'MID'
  const custom = text(b.custom_net)
  return {
    ok: true,
    input: { structure, legs, width: parsePx(text(b.width) || '0'), priceMode: mode, customNet: custom === '' ? null : parsePx(custom), qtyMode: b.qty_mode === 'MAN' ? 'MAN' : b.qty_mode === 'AMOUNT' ? 'AMOUNT' : 'AUTO', qty: Number(b.qty ?? 0), planCapital, amount: Math.max(0, Number(b.amount ?? 0)) },
  }
}
/** What a spread token is bound to: the venue, the structure, every leg, the quantity, the net price and the wealth plan. */
export function spreadTokenKey(k: { venue: string; structure: string; legs: readonly RequestedLeg[]; qty: number; net: Px; plan: string }): string {
  const sorted = [...k.legs].map((l) => `${l.side}:${String(l.ratio)}:${l.contract}`).sort()
  return JSON.stringify({ venue: k.venue, structure: k.structure, legs: sorted, qty: k.qty, net: k.net, plan: k.plan })
}
