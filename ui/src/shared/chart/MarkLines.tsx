import type { MarkShape } from './chartGeometry'
import styles from './CandleChart.module.css'
const SIZE = 5
/** One fill: a small soft arrow whose tip is at the exact moment and price (up from below for a buy, down from above for a sell). Nothing is printed; pointing at it says the price and the time. */
function MarkArrow({ mark }: { readonly mark: MarkShape }) {
  const buy = mark.kind === 'ENTRY'
  const tip = buy ? mark.y + 1.5 : mark.y - 1.5
  const base = buy ? mark.y + 1.5 + SIZE * 2 : mark.y - 1.5 - SIZE * 2
  return (
    <g className={styles.mark} data-kind={mark.kind} data-mark={mark.kind}>
      <title>{mark.title}</title>
      <polygon className={styles.arrow} points={`${String(mark.x)},${String(tip)} ${String(mark.x - SIZE)},${String(base)} ${String(mark.x + SIZE)},${String(base)}`} />
    </g>
  )
}
/** The buys and the sells of a trade, drawn over the candles. */
export function MarksLayer({ shapes }: { readonly shapes: readonly MarkShape[] }) {
  return <>{shapes.map((m, i) => <MarkArrow key={`${m.kind}:${String(i)}`} mark={m} />)}</>
}
