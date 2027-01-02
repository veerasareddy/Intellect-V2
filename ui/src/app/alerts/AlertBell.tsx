// The bell of the top bar with the count of the alerts that wait, on every page (REQ-UI-061).
import { Icon } from '@/shared/Icon'
import { useAlerts } from './context'
import styles from './Alerts.module.css'
export function AlertBell() {
  const alerts = useAlerts()
  if (alerts === null) return null
  const { waiting } = alerts
  // A missing count is not zero.
  const count = waiting === null ? '—' : String(waiting.length)
  const said = waiting === null ? 'how many wait is not known' : `${count} wait`
  return (
    <button type="button" className={styles.bell} data-waiting={waiting === null ? 'unknown' : waiting.length > 0} aria-label={`Alerts, ${said}`}
      title="Open the alert inbox" onClick={alerts.openInbox}>
      <Icon name="bell" size={13} strokeWidth={2.2} />
      <span className={styles.count}>{count}</span>
    </button>
  )
}
