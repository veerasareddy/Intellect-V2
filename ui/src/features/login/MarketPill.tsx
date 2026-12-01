import { Icon } from '@/shared/Icon'
import { useNow } from '@/shared/useNow'
import { marketClock } from '@/shared/marketClock'
import styles from './MarketPill.module.css'

/** Exchange status and Eastern time. Read from the system clock; never an invented price. */
export function MarketPill() {
  const clock = marketClock(useNow())
  return (
    <div className={styles.pill}>
      <span className={styles.status} data-tone={clock.tone}>
        <span className={styles.dot} />
        {clock.status}
      </span>
      <span className={styles.rule}>│</span>
      <span className={styles.time}>{clock.time}</span>
      <span className={styles.rule}>│</span>
      <span className={styles.route}><Icon name="link" size={10} strokeWidth={2.2} /> IBKR DIRECT</span>
    </div>
  )
}
