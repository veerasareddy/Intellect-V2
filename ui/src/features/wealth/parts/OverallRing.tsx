import styles from './OverallRing.module.css'
const RADIUS = 30
const CIRCUMFERENCE = 2 * Math.PI * RADIUS
/** Overall progress through every stage of the plan, as a ring. */
export function OverallRing({ pct, stage, stages }: { pct: number; stage: number; stages: number }) {
  const shown = Math.max(0, Math.min(100, pct))
  return (
    <div className={styles.ring} role="img" aria-label={`Overall progress ${shown.toFixed(1)} percent, stage ${String(stage)} of ${String(stages)}`}>
      <svg viewBox="0 0 80 80" className={styles.svg}>
        <circle className={styles.track} cx="40" cy="40" r={RADIUS} />
        <circle className={styles.fill} cx="40" cy="40" r={RADIUS} strokeDasharray={`${String((shown / 100) * CIRCUMFERENCE)} ${String(CIRCUMFERENCE)}`} transform="rotate(-90 40 40)" />
      </svg>
      <div className={styles.text}><strong>{shown.toFixed(0)}%</strong><span>{`S${String(stage)}/${String(stages)}`}</span></div>
      <div className={styles.label}>Overall</div>
    </div>
  )
}
