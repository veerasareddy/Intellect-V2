import type { Mark } from '@/shared/chart/chartGeometry'
import { clockSeconds } from '@/shared/chart/chartText'
import { exitView } from '@/shared/exits'
import type { StudyFill, StudyView } from './view'

/** How many decimals a price is written with: two, or all it has. */
export const priceDecimals = (n: number): number => Math.max(2, (String(n).split('.')[1] ?? '').length)
const price = (n: number): string => n.toFixed(priceDecimals(n))

/** One arrow for every fill, at its own moment and price. Nothing is written on the chart; pointing at an arrow says the quantity, the price and the time to the second, and for the last sell why the trade ended. */
function arrows(s: StudyView, priceOf: (f: StudyFill) => number | null): Mark[] {
  const lastSell = s.fills.map((f) => f.side).lastIndexOf('SELL')
  return s.fills.flatMap((f, i) => {
    const at = priceOf(f)
    if (at === null) return []
    const why = i === lastSell && s.exit !== null ? ` · ${exitView(s.exitReason).label}` : ''
    return [{ t: f.t, price: at, kind: f.side === 'BUY' ? 'ENTRY' as const : 'EXIT' as const, title: `${f.side} ${String(f.qty)} @ ${price(at)} at ${clockSeconds(f.t, s.zone)}${why}` }]
  })
}

/** The buys and the sells on the instrument's chart, at the instrument's own price when each fill was booked. A fill whose instrument price was not recorded is left out, never guessed. */
export const instrumentMarks = (s: StudyView): Mark[] => arrows(s, (f) => f.instrumentPrice)

/** The buys and the sells on the option's chart, at the prices paid and received. */
export const optionMarks = (s: StudyView): Mark[] => arrows(s, (f) => f.price)
