// The configured limits that stop a NEW entry before an order exists (REQ-CFG-011: each is read from the configuration at the moment of use).
// None of them ever blocks an exit or a protective order. Pure: the account supplies its own figures, this decides.
import { toPx } from './contract/money'
import type { ConfigAuthority } from './config'
export interface Refusal { readonly status: number; readonly code: string; readonly message: string; readonly evidence: Record<string, unknown> }
export interface EntryFigures {
  readonly symbol: string
  /** A Dry Run book is simulated: money and rate limits are for real accounts. */
  readonly simulated: boolean
  readonly now: number
  /** When each earlier order was sent from this account, newest last. */
  readonly sentAt: readonly number[]
  /** Net result today (realized minus fees), in price units, for every real account and for this one. */
  readonly dayNetAll: number
  readonly dayNetThis: number
}
const usd = (px: number): string => `$${(px / 1e6).toFixed(2)}`
function instrumentRefusal(cfg: ConfigAuthority, symbol: string): Refusal | null {
  if (!cfg.bool(`instrument.${symbol}.enabled`)) return { status: 422, code: 'INSTRUMENT_NOT_WATCHED', message: `${symbol} is switched off under Instruments & data (Watch ${symbol}).`, evidence: { symbol } }
  if (!cfg.bool(`instrument.${symbol}.tradeable`)) return { status: 422, code: 'INSTRUMENT_NOT_TRADEABLE', message: `Orders on ${symbol} are switched off under Instruments & data (Allow orders on ${symbol}).`, evidence: { symbol } }
  return null
}
function lossRefusal(cfg: ConfigAuthority, f: EntryFigures): Refusal | null {
  const owner = toPx(cfg.num('risk.max_daily_loss_owner'))
  if (owner > 0 && -f.dayNetAll >= owner) return { status: 423, code: 'RISK_DAILY_LOSS', message: `Today's result is ${usd(f.dayNetAll)}, at or past your daily loss limit of ${usd(-owner)}. New entries stop for the day. Exits are never blocked.`, evidence: { net: f.dayNetAll / 1e6, limit: owner / 1e6 } }
  const account = toPx(cfg.num('risk.max_daily_loss_account'))
  if (account > 0 && -f.dayNetThis >= account) return { status: 423, code: 'RISK_ACCOUNT_DAILY_LOSS', message: `This broker account is down ${usd(-f.dayNetThis)} today, at or past its limit of ${usd(account)}. New entries stop for the day.`, evidence: { net: f.dayNetThis / 1e6, limit: account / 1e6 } }
  return null
}
/** The first configured limit that refuses this entry, or null. */
export function entryRefusal(cfg: ConfigAuthority, f: EntryFigures): Refusal | null {
  const found = instrumentRefusal(cfg, f.symbol)
  if (found || f.simulated) return found
  const loss = lossRefusal(cfg, f)
  if (loss) return loss
  const perSecond = cfg.num('risk.max_orders_per_second')
  const lastSecond = f.sentAt.filter((t) => t > f.now - 1000).length
  return lastSecond >= perSecond ? { status: 429, code: 'RISK_ORDER_RATE', message: `${String(lastSecond)} orders already left in the last second; the limit is ${String(perSecond)} a second. Try again in a moment.`, evidence: { sent: lastSecond, limit: perSecond } } : null
}
