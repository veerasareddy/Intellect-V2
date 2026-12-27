import { Panel } from '@/shared/Panel'
import styles from './Connecting.module.css'

interface ConnectingProps {
  readonly failing: boolean
  readonly onRetry: () => void
}

const message = (failing: boolean): string => (failing ? 'Unable to connect. Retrying automatically.' : 'Fetching live system status…')

/** Shown until the first snapshot arrives. */
export function Connecting({ failing, onRetry }: ConnectingProps) {
  return (
    <Panel title="Connecting" className={styles.panel} bodyClassName={styles.body}>
      <span className={styles.dots} aria-hidden="true"><i /><i /><i /></span>
      <div className={styles.headline}>Connecting to dashboard services</div>
      <div className={styles.detail}>{message(failing)}</div>
      <button type="button" className={styles.retry} onClick={onRetry}>Retry Now</button>
    </Panel>
  )
}
