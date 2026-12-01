import styles from './RingGauge.module.css'
const RADIUS = 26
const CIRCUMFERENCE = 2 * Math.PI * RADIUS
interface RingProps { readonly fraction: number; readonly tone: 'good' | 'warn' | 'bad' | 'cool' | 'muted'; readonly centre: string; readonly caption: string; readonly title: string }
/** A ring that fills from 0 to 1 with a number in the middle and a word under it: the VIX level, or the trend verdict. */
export function RingGauge({ fraction, tone, centre, caption, title }: RingProps) {
  const filled = Math.max(0, Math.min(1, fraction)) * CIRCUMFERENCE
  return (
    <div className={styles.ring} data-tone={tone} title={title} role="img" aria-label={title}>
      <svg viewBox="0 0 64 64" aria-hidden="true">
        <circle className={styles.track} cx="32" cy="32" r={RADIUS} />
        <circle className={styles.fill} cx="32" cy="32" r={RADIUS} strokeDasharray={`${String(filled)} ${String(CIRCUMFERENCE)}`} transform="rotate(-90 32 32)" />
      </svg>
      <strong>{centre}</strong>
      <span>{caption}</span>
    </div>
  )
}
