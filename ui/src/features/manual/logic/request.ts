// The ticket as `orders.preflight` takes it (19 §4). The price is a price of the chain or the one the owner
// typed, word for word; the engine judges it against the tick grid. Nothing is worked out but the writing
// of a percent as a share.
import type { ChainOption, OrderTicket } from '@/contract/types'
import { parsePrice, parseQuantity } from '@/shared/price'
import type { EntryKey, Ticket } from './ticket'

export type Built =
  /** `choices`: what the owner chose, apart from the price the market gives. A staged order is dropped when it changes. */
  | { readonly ok: true; readonly ticket: OrderTicket; readonly choices: string }
  | { readonly ok: false; readonly reason: string }

const PRICE_OF: Readonly<Record<Exclude<EntryKey, 'CUSTOM'>, 'ask' | 'mid' | 'bid'>> = { ASK: 'ask', MID: 'mid', BID: 'bid' }

/** "25" percent as the share "0.25", by moving the point. Null where it is not a percent above zero. */
export function share(percent: string): string | null {
  const found = /^(\d{0,6})(?:\.(\d{0,4}))?$/.exec(percent.trim())
  if (found === null) return null
  const [, whole = '', part = ''] = found
  const digits = `${whole.padStart(3, '0')}${part}`
  const at = digits.length - part.length - 2
  const done = `${digits.slice(0, at).replace(/^0+(?=\d)/, '')}.${digits.slice(at)}`.replace(/\.?0+$/, '')
  return /[1-9]/.test(done) ? done : null
}

/** The limit price of the order, or why there is none. */
export function limitOf(t: Ticket, option: ChainOption): { readonly price: string } | { readonly reason: string } {
  if (t.entry === 'CUSTOM') {
    const parsed = parsePrice(t.customPrice)
    return parsed.ok ? { price: t.customPrice.trim() } : { reason: parsed.message }
  }
  const price = option[PRICE_OF[t.entry]]
  return price === null ? { reason: `The contract has no ${PRICE_OF[t.entry]} price now.` } : { price }
}

export function buildTicket(t: Ticket, option: ChainOption | null, account: string | null): Built {
  if (option === null) return { ok: false, reason: 'Choose a contract.' }
  const qty = parseQuantity(t.qty)
  if (!qty.ok) return { ok: false, reason: qty.message }
  const limit = limitOf(t, option)
  if ('reason' in limit) return { ok: false, reason: limit.reason }
  const pct = t.targetOn ? share(t.targetPct) : '0'
  if (pct === null) return { ok: false, reason: 'Choose a profit target, or switch TRG off.' }
  if (account === null) return { ok: false, reason: 'There is no account to order on.' }
  const ticket: OrderTicket = {
    account, contract: option.contract_id, side: 'BUY', qty: t.qty.trim(), type: 'LMT', limit_px: limit.price,
    target: { enabled: t.targetOn, pct },
  }
  const own = t.entry === 'CUSTOM' ? limit.price : t.entry
  return { ok: true, ticket, choices: JSON.stringify([account, option.contract_id, ticket.qty, ticket.target, own]) }
}

export const sameTicket = (a: OrderTicket | null, b: OrderTicket | null): boolean => JSON.stringify(a) === JSON.stringify(b)
