import styles from './StreakBadge.module.css'
/** Consecutive wins or losses, most recent first. Nothing when the latest trade was flat or there are none. */
export function StreakBadge({ streak }: { streak: number }) {
  if (streak === 0) return null
  const win = streak > 0
  return (
    <div className={styles.badge} data-win={win}>
      <span aria-hidden="true">{win ? '🔥' : '❄️'}</span>
      <span className={styles.count}>{Math.abs(streak)} {win ? 'Win' : 'Loss'} Streak</span>
      <span className={styles.hint}>· {win ? 'Keep pushing' : 'Review & adapt'}</span>
    </div>
  )
}
