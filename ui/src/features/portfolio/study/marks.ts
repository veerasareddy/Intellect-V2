import type { Mark } from '@/shared/chart/chartGeometry'
import { clockSeconds } from '@/shared/chart/chartText'
import { exitView } from '@/shared/exits'
import type { TradeStudy } from '@/data/tradeStudy'
type Fill = TradeStudy['fills'][number]
const price = (n: number): string => n.toFixed(2)
/** One arrow for every fill, at its own moment and price. Nothing is written on the chart; pointing at an arrow says the quantity, the price and the time to the second, and for the last sell why the trade ended. */
function arrows(s: TradeStudy, priceOf: (f: Fill) => number | null): Mark[] {
  const lastSell = s.fills.map((f) => f.side).lastIndexOf('SELL')
  return s.fills.flatMap((f, i) => {
    const at = priceOf(f)
    if (at === null) return []
    const why = i === lastSell ? ` · ${exitView(s.exit_reason).label}` : ''
    return [{ t: f.t, price: at, kind: f.side === 'BUY' ? 'ENTRY' as const : 'EXIT' as const, title: `${f.side} ${String(f.qty)} @ ${price(at)} at ${clockSeconds(f.t, s.zone)}${why}` }]
  })
}
/** The buys and the sells on the instrument's chart, at the instrument's own price when each fill was booked. A fill whose instrument price was not recorded is left out, never guessed. */
export const instrumentMarks = (s: TradeStudy): Mark[] => arrows(s, (f) => f.underlying_price)
/** The buys and the sells on the option's chart, at the prices paid and received. */
export const optionMarks = (s: TradeStudy): Mark[] => arrows(s, (f) => f.option_price)
