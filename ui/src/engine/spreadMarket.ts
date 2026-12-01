// What a combo order sees in the market. A combo is a limit on the NET price of all its legs together (14 §3). The natural price
// crosses every leg's market (sells at the bid, buys at the ask); the mid price sits between the legs' two sides.
import type { Px } from './contract/money'
interface Leg { readonly contract: string; readonly side: 'BUY' | 'SELL'; readonly ratio: number }
type Quote = { readonly bid: Px; readonly ask: Px } | undefined
/** The net price that crosses every leg's market, as a positive number: what you receive for a sell combo, what you pay for a buy combo. */
export function naturalNet(legs: readonly Leg[], quote: (contract: string) => Quote): Px {
  let net = 0
  for (const l of legs) {
    const q = quote(l.contract)
    if (q) net += (l.side === 'SELL' ? q.bid : -q.ask) * l.ratio
  }
  return Math.abs(net)
}
/** How likely a combo resting at or better than the mid is to be filled on one tick. The simulated broker only; a real venue decides for itself. */
export const FILL_CHANCE_AT_MID = 0.3
