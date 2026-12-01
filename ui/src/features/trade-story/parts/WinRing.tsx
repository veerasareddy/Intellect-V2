import styles from './WinRing.module.css'
const RADIUS = 30
const CIRCUMFERENCE = 2 * Math.PI * RADIUS
const toneOf = (rate: number): 'good' | 'warn' | 'bad' => (rate >= 70 ? 'good' : rate >= 50 ? 'warn' : 'bad')
/** The share of completed trades that were wins. With nothing completed it shows "—", not 0%. */
export function WinRing({ rate, trades }: { rate: number | null; trades: number }) {
  const filled = rate === null ? 0 : (rate / 100) * CIRCUMFERENCE
  return (
    <div className={styles.card} data-tone={rate === null ? 'none' : toneOf(rate)}>
      <svg width="68" height="68" viewBox="0 0 68 68" className={styles.ring} role="img" aria-label={rate === null ? 'Win rate unknown' : `Win rate ${rate.toFixed(0)} percent`}>
        <circle cx="34" cy="34" r={RADIUS} className={styles.track} />
        <circle cx="34" cy="34" r={RADIUS} className={styles.arc} strokeDasharray={`${String(filled)} ${String(CIRCUMFERENCE - filled)}`} strokeDashoffset={CIRCUMFERENCE * 0.25} />
        <text x="34" y="37" textAnchor="middle" className={styles.pct}>{rate === null ? '—' : `${rate.toFixed(0)}%`}</text>
      </svg>
      <div>
        <div className={styles.label}>Win Rate</div>
        <div className={styles.sub}>{trades} {trades === 1 ? 'trade' : 'trades'}</div>
      </div>
    </div>
  )
}
