import { useId } from 'react'
import { formatMoney } from './money'
import { growthGeometry } from './growth'
import styles from './GrowthChart.module.css'
const WIDTH = 320
const HEIGHT = 90
const PAD = 4
interface GrowthChartProps {
  readonly title: string
  readonly seed: number
  /** The balance after each closed trade, oldest first. */
  readonly balances: readonly number[]
  readonly currency: string
}
/** The account's balance from its starting figure through every closed trade. */
export function GrowthChart({ title, seed, balances, currency }: GrowthChartProps) {
  const gradient = useId()
  const geometry = growthGeometry([seed, ...balances], WIDTH, HEIGHT, PAD)
  const now = balances[balances.length - 1] ?? seed
  const change = now - seed
  return (
    <figure className={styles.chart} data-tone={change >= 0 ? 'good' : 'bad'}>
      <figcaption className={styles.title}>{title}</figcaption>
      <div className={styles.hero}>
        <span className={styles.now}>{formatMoney(now, currency, { whole: true })}</span>
        <span className={styles.change}>{formatMoney(change, currency, { sign: true, whole: true })}</span>
      </div>
      {geometry ? (
        <svg className={styles.svg} viewBox={`0 0 ${String(WIDTH)} ${String(HEIGHT)}`} preserveAspectRatio="none" role="img" aria-label={`${title}: ${String(balances.length)} closed trades`}>
          <defs>
            <linearGradient id={gradient} x1="0" y1="0" x2="0" y2="1"><stop offset="0%" className={styles.stop} stopOpacity="0.3" /><stop offset="100%" className={styles.stop} stopOpacity="0" /></linearGradient>
          </defs>
          <line className={styles.baseline} x1={PAD} x2={WIDTH - PAD} y1={geometry.baseline} y2={geometry.baseline} />
          <polygon points={geometry.area} fill={`url(#${gradient})`} />
          <polyline className={styles.line} points={geometry.line} />
          <circle className={styles.dot} cx={geometry.last.x} cy={geometry.last.y} r="3.5" />
        </svg>
      ) : <p className={styles.empty}>The curve starts with the first closed trade.</p>}
      <div className={styles.foot}><span>{formatMoney(seed, currency, { whole: true })}</span><span>{balances.length} closed {balances.length === 1 ? 'trade' : 'trades'}</span></div>
    </figure>
  )
}
