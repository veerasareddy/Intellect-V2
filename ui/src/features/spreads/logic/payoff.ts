// Where the result-at-expiry curve is drawn. The engine gives the points (price, result); this only maps them onto a picture.
interface CurvePoint { readonly price: number; readonly pnl: number }
interface Layout {
  /** The curve as an SVG path. */
  readonly line: string
  /** The curve closed down to the zero line, for the green and red fills. */
  readonly area: string
  readonly zeroY: number
  readonly x: (price: number) => number
  readonly y: (pnl: number) => number
}
const PAD_X = 10
const PAD_Y = 14
const at = (n: number): string => n.toFixed(1)
/** The picture's coordinates for a curve in a box, with the zero line placed where zero falls between the worst and the best result. Null when there is no curve. */
export function layoutCurve(points: readonly CurvePoint[], width: number, height: number): Layout | null {
  const first = points[0], last = points[points.length - 1]
  if (!first || !last || last.price <= first.price) return null
  const low = Math.min(0, ...points.map((p) => p.pnl)), high = Math.max(0, ...points.map((p) => p.pnl))
  const span = high - low > 0 ? high - low : 1
  const x = (price: number): number => PAD_X + ((price - first.price) / (last.price - first.price)) * (width - 2 * PAD_X)
  const y = (pnl: number): number => PAD_Y + ((high - pnl) / span) * (height - 2 * PAD_Y)
  const zeroY = y(0)
  const line = points.map((p, i) => `${i === 0 ? 'M' : 'L'}${at(x(p.price))},${at(y(p.pnl))}`).join(' ')
  return { line, area: `${line} L${at(x(last.price))},${at(zeroY)} L${at(x(first.price))},${at(zeroY)} Z`, zeroY, x, y }
}
