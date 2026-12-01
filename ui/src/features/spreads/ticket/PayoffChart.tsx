import { useId } from 'react'
import { formatMoney } from '@/shared/money'
import { layoutCurve } from '../logic/payoff'
import styles from './PayoffChart.module.css'
interface Props {
  readonly points: readonly { readonly price: number; readonly pnl: number }[]
  readonly spot: number | null
  readonly breakevens: readonly number[]
  readonly currency: string
  readonly maxProfit: number | null
  readonly maxLoss: number
}
const W = 360
const H = 130
const level = (n: number): string => n.toLocaleString('en-US', { minimumFractionDigits: 0, maximumFractionDigits: 2 })
interface Geometry { readonly x: (price: number) => number; readonly zeroY: number }
/** The price now as a dashed line, and each break-even as a ring on the zero line with its price. */
function Marks({ g, spot, breakevens, from, to }: { g: Geometry; spot: number | null; breakevens: readonly number[]; from: number; to: number }) {
  const inside = (p: number): boolean => p >= from && p <= to
  return (
    <>
      {spot !== null && inside(spot) ? <line x1={g.x(spot)} x2={g.x(spot)} y1="4" y2={H - 4} className={styles.spot} /> : null}
      {breakevens.filter(inside).map((b) => <g key={b}><circle cx={g.x(b)} cy={g.zeroY} r="3.5" className={styles.be} /><text x={g.x(b)} y={g.zeroY + 14} className={styles.beText} textAnchor="middle">{level(b)}</text></g>)}
    </>
  )
}
/**
 * What the spread makes or loses at expiry for every price of the underlying: green above zero, red below, the break-evens marked and
 * the price now as a dashed line. The engine works the points out; this only draws them.
 */
export function PayoffChart({ points, spot, breakevens, currency, maxProfit, maxLoss }: Props) {
  const id = useId()
  const g = layoutCurve(points, W, H)
  if (!g) return null
  const first = points[0]?.price ?? 0, last = points[points.length - 1]?.price ?? 0
  return (
    <figure className={styles.figure}>
      <svg viewBox={`0 0 ${String(W)} ${String(H)}`} role="img" aria-label={`Result at expiry: most you can make ${maxProfit === null ? 'not capped' : formatMoney(maxProfit, currency)}, most you can lose ${formatMoney(maxLoss, currency)}`}>
        <defs>
          <clipPath id={`${id}-up`}><rect x="0" y="0" width={W} height={g.zeroY} /></clipPath>
          <clipPath id={`${id}-down`}><rect x="0" y={g.zeroY} width={W} height={H - g.zeroY} /></clipPath>
        </defs>
        <path d={g.area} className={styles.gain} clipPath={`url(#${id}-up)`} />
        <path d={g.area} className={styles.loss} clipPath={`url(#${id}-down)`} />
        <line x1="0" x2={W} y1={g.zeroY} y2={g.zeroY} className={styles.zero} />
        <path d={g.line} className={styles.line} />
        <Marks g={g} spot={spot} breakevens={breakevens} from={first} to={last} />
      </svg>
      <figcaption className={styles.caption}><span>{maxProfit === null ? 'Profit not capped' : `Make up to ${formatMoney(maxProfit, currency)}`}</span><span>{spot === null ? '' : `Now ${level(spot)}`}</span><span>{`Lose up to ${formatMoney(maxLoss, currency)}`}</span></figcaption>
    </figure>
  )
}
