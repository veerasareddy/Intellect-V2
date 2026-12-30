// A CRITICAL alert stands under the top bar of every page until it is acknowledged, also when its cause
// has gone (17 §1a). Acknowledging changes nothing but the alert.
import { useState } from 'react'
import type { Alert } from '@/contract/types'
import { etDateTime } from '@/shared/etTime'
import { useAlerts } from './context'
import styles from './Alerts.module.css'
function Standing({ alert, acknowledge, onInbox }: { alert: Alert; acknowledge: (alert: Alert) => Promise<string | null>; onInbox: () => void }) {
  const [problem, setProblem] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const press = async (): Promise<void> => {
    setBusy(true)
    setProblem(await acknowledge(alert))
    setBusy(false)
  }
  return (
    <div className={styles.standing} role="alert">
      <strong className={styles.severity}>CRITICAL</strong>
      <span className={styles.text}>{alert.text}</span>
      {alert.times > 1 && <span className={styles.meta}>{alert.times} times since {etDateTime(alert.first)}</span>}
      {alert.closed !== null && <span className={styles.meta}>Its cause is over since {etDateTime(alert.closed)}. It waits for you all the same.</span>}
      <button type="button" className={styles.action} disabled={busy} onClick={() => { void press() }}>Acknowledge</button>
      <button type="button" className={styles.action} onClick={onInbox}>Inbox</button>
      {problem !== null && <span className={styles.problem}>{problem}</span>}
    </div>
  )
}
export function StandingAlerts() {
  const alerts = useAlerts()
  const critical = alerts?.waiting?.filter((one) => one.severity === 'CRITICAL') ?? []
  if (alerts === null || critical.length === 0) return null
  return (
    <section className={styles.standings} aria-label="Alerts that wait for you">
      {critical.map((alert) => <Standing key={alert.alert_id} alert={alert} acknowledge={alerts.acknowledge} onInbox={alerts.openInbox} />)}
    </section>
  )
}
