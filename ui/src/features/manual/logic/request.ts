import type { OptionView, TicketRequest } from '@/data/manual'
import { parsePrice, parseQuantity } from '@/shared/price'
import type { Ticket } from './ticket'
/** `choices` is what the owner chose: the request with the way the price is chosen (or the typed price) in place of the price, so a price that moves by itself leaves it unchanged. */
export type Built = { readonly ok: true; readonly request: TicketRequest; readonly price: string | null; readonly choices: string } | { readonly ok: false; readonly reason: string }
const MONEY = /^\d+(\.\d{1,2})?$/
const MAX_TARGET_PCT = 500
const MONEY_RE = /^\d+(\.\d{1,2})?$/
const refuse = (reason: string): Built => ({ ok: false, reason })
/** The limit price the ticket would send: one of the contract's own entry prices, or the price the owner typed. Null for a market order. */
function priceOf(t: Ticket, option: OptionView): { ok: true; text: string | null } | { ok: false; reason: string } {
  if (t.type === 'MKT') return { ok: true, text: null }
  if (t.entry === 'CUSTOM') {
    const typed = parsePrice(t.customPrice)
    return typed.ok ? { ok: true, text: t.customPrice.trim() } : { ok: false, reason: typed.message }
  }
  const offered = option.entry_prices.find((e) => e.key === t.entry)
  return offered ? { ok: true, text: String(offered.price) } : { ok: false, reason: 'That price is not offered for this contract.' }
}
const reasonFor = (t: Ticket): string | null => {
  const capital = t.capital.trim()
  if (!MONEY.test(capital) || Number(capital) <= 0) return 'Enter the capital for this ticket as an amount above zero, up to two decimals.'
  if (!t.targetOn) return null
  if (t.targetBy === 'usd') return MONEY_RE.test(t.targetUsd.trim()) && Number(t.targetUsd) > 0 ? null : 'Enter the target as dollars to make, above zero, up to two decimals.'
  const pct = Number(t.targetPct)
  if (!(t.targetPct.trim() !== '' && Number.isFinite(pct) && pct > 0 && pct <= MAX_TARGET_PCT)) return `Enter the target as a percent above zero, up to ${String(MAX_TARGET_PCT)}.`
  return null
}
/** The quantity part of a ticket: none to send in automatic mode, a whole number of at least 1 in manual mode. */
function quantityOf(t: Ticket): { ok: true; qty: number } | { ok: false; reason: string } {
  if (t.qtyMode === 'AUTO') return { ok: true, qty: 0 }
  const typed = parseQuantity(t.qty)
  return typed.ok ? { ok: true, qty: typed.value } : { ok: false, reason: typed.message }
}
/**
 * What the ticket would send to pre-flight and to place, or the plain-words reason it cannot be built yet. This only checks that
 * the typed fields are numbers in the right shape; whether the order is allowed is the engine's call.
 */
export function buildRequest(t: Ticket, option: OptionView | null, broker: string | null = null): Built {
  if (option === null) return refuse('Choose a contract: click a bid or ask in the chain.')
  const price = priceOf(t, option)
  if (!price.ok) return refuse(price.reason)
  const qty = quantityOf(t)
  if (!qty.ok) return refuse(qty.reason)
  const reason = reasonFor(t)
  if (reason !== null) return refuse(reason)
  const pct = Number(t.targetPct)
  const target = t.targetOn && t.targetBy === 'usd' ? { enabled: true, pct: 0, gain: Number(t.targetUsd.trim()) } : { enabled: t.targetOn, pct: t.targetOn ? pct : 0 }
  const request: TicketRequest = {
    ...(broker === null ? {} : { broker }), contract_id: option.contract_id, order_type: t.type, ...(price.text === null ? {} : { limit_px: price.text }), qty_mode: t.qtyMode, qty: qty.qty, capital: Number(t.capital.trim()),
    target,
  }
  return { ok: true, price: price.text, request, choices: choicesOf(t, request) }
}
/** A market order chooses no price; a typed price is itself the choice; otherwise the choice is which offered price to follow. */
function choicesOf(t: Ticket, request: TicketRequest): string {
  const price = t.type === 'MKT' ? null : t.entry === 'CUSTOM' ? request.limit_px : t.entry
  return JSON.stringify({ ...request, limit_px: price })
}
/** Two requests are the same order when every field matches: the arm and the pre-flight token are tied to exactly this. */
export const sameRequest = (a: TicketRequest | null, b: TicketRequest | null): boolean => a !== null && b !== null && JSON.stringify(a) === JSON.stringify(b)
