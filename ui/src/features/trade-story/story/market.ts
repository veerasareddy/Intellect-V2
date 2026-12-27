// The market at the decision as labelled figures. Every figure is the engine's; one that no record
// holds is "—".
import type { DecisionMarket, EntryGreeks } from '@/contract/types'
import { percentWritten, written } from '@/shared/decimal'
import { etClock } from '@/shared/etTime'
import { priceText } from '../logic/values'
import type { Chip } from './view'

const NO_GREEKS: EntryGreeks = { delta: null, gamma: null, theta: null, vega: null, iv: null }
const NOTHING: Omit<DecisionMarket, 'at'> = {
  underlying: null, atm_strike: null, bid: null, ask: null, greeks: null, vix: null, atm_iv: null, iv_rank: null,
  expected_move: null, put_call: null, net_gex: null, max_pain: null,
}
const move = (text: string | null): string => (text === null ? '—' : `±${written(text)}`)

/** `currency`: of the option's own prices; the underlying and its levels are numbers of the index. */
export function marketChips(market: DecisionMarket | null, currency: string | null): readonly Chip[] {
  const m = market ?? NOTHING
  const g = m.greeks ?? NO_GREEKS
  const rows: readonly (readonly [string, string])[] = [
    ['Read at', market === null ? '—' : etClock(market.at)],
    ['Underlying', written(m.underlying)], ['At the money', written(m.atm_strike)], ['Bid', priceText(m.bid, currency)], ['Ask', priceText(m.ask, currency)],
    ['Delta', written(g.delta, 4)], ['Gamma', written(g.gamma, 4)], ['Theta', written(g.theta)], ['Vega', written(g.vega, 4)], ['IV', percentWritten(g.iv)],
    ['VIX', written(m.vix)], ['ATM IV', percentWritten(m.atm_iv)], ['IV rank', written(m.iv_rank, 0)], ['Expected move', move(m.expected_move)],
    ['Put/call', written(m.put_call)], ['Net GEX', written(m.net_gex, 0)], ['Max pain', written(m.max_pain)],
  ]
  return rows.map(([label, value]) => ({ label, value }))
}
