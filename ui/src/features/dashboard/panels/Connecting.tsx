import { Panel } from '@/shared/Panel'
import styles from './Connecting.module.css'

interface ConnectingProps {
  readonly restarting: boolean
  readonly failing: boolean
  readonly onRetry: () => void
}

function message(restarting: boolean, failing: boolean): string {
  if (failing) return restarting ? 'System restart in progress. Dashboard services are reconnecting automatically.' : 'Unable to connect. Retrying automatically.'
  return restarting ? 'Connecting to the core services and warming live feeds.' : 'Fetching live system status…'
}

/** Shown until the first snapshot arrives. */
export function Connecting({ restarting, failing, onRetry }: ConnectingProps) {
  return (
    <Panel title={restarting ? 'System Startup' : 'Connecting'} className={styles.panel} bodyClassName={styles.body}>
      <span className={styles.dots} aria-hidden="true"><i /><i /><i /></span>
      <div className={styles.headline}>{restarting ? 'Loading live dashboard data' : 'Connecting to dashboard services'}</div>
      <div className={styles.detail}>{message(restarting, failing)}</div>
      <button type="button" className={styles.retry} onClick={onRetry}>Retry Now</button>
    </Panel>
  )
}
