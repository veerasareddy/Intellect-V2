import { useNow } from '@/shared/useNow'
import { etClock12 } from '@/shared/time/et'
import styles from './MarketPill.module.css'

/** Eastern time, from the system clock. The market's state is the engine's to say, not this page's. */
export function MarketPill() {
  return (
    <div className={styles.pill}>
      <span className={styles.time}>{etClock12(useNow().getTime())}</span>
    </div>
  )
}
