import { percentWritten } from '@/shared/decimal'
import styles from './WinRing.module.css'
const RADIUS = 30
const CIRCUMFERENCE = 2 * Math.PI * RADIUS
const toneOf = (share: number): 'good' | 'warn' | 'bad' => (share >= 0.7 ? 'good' : share >= 0.5 ? 'warn' : 'bad')

/** The share of completed trades that were wins. With nothing completed it shows "—", not 0%. */
export function WinRing({ share, trades }: { readonly share: string | null; readonly trades: number }) {
  const drawn = share === null ? 0 : Number(share)
  const words = percentWritten(share, 0)
  return (
    <div className={styles.card} data-tone={share === null ? 'none' : toneOf(drawn)}>
      <svg width="68" height="68" viewBox="0 0 68 68" className={styles.ring} role="img" aria-label={share === null ? 'Win rate unknown' : `Win rate ${words}`}>
        <circle cx="34" cy="34" r={RADIUS} className={styles.track} />
        <circle cx="34" cy="34" r={RADIUS} className={styles.arc} strokeDasharray={`${String(drawn * CIRCUMFERENCE)} ${String((1 - drawn) * CIRCUMFERENCE)}`} strokeDashoffset={CIRCUMFERENCE * 0.25} />
        <text x="34" y="37" textAnchor="middle" className={styles.pct}>{words}</text>
      </svg>
      <div>
        <div className={styles.label}>Win Rate</div>
        <div className={styles.sub}>{trades} {trades === 1 ? 'trade' : 'trades'}</div>
      </div>
    </div>
  )
}
