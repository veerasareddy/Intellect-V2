// The inbox (17 §1a): what waits for the owner first, then the finished alerts of the window that the
// engine keeps, in pages. It is read again whenever the engine's list of what waits has changed, so after a
// lost link it is complete again.
import { useEffect, useState } from 'react'
import type { Alert } from '@/contract/types'
import type { AlertsEngine } from '@/data/alerts'
import { Drawer } from '@/shared/Drawer'
import { etDateTime } from '@/shared/etTime'
import styles from './Alerts.module.css'
interface InboxProps {
  readonly engine: Pick<AlertsEngine, 'inbox'>
  readonly open: boolean
  /** The alerts that wait now; the inbox is read again when this changes. */
  readonly waiting: readonly Alert[] | null
  readonly acknowledge: (alert: Alert) => Promise<string | null>
  readonly onClose: () => void
}
const UNREAD = 'The inbox could not be read. Close it and open it again.'
/** What the engine says of the end of an alert. */
function standing(alert: Alert): string {
  if (alert.waits_for_owner) return alert.closed === null ? 'Waiting for you' : `Waiting for you; its cause is over since ${etDateTime(alert.closed)}`
  if (alert.acknowledged !== null) return `Acknowledged ${etDateTime(alert.acknowledged)}`
  return alert.closed === null ? 'Nothing waits' : `Its cause is over since ${etDateTime(alert.closed)}`
}
function Row({ alert, acknowledge }: { alert: Alert; acknowledge: InboxProps['acknowledge'] }) {
  const [problem, setProblem] = useState<string | null>(null)
  return (
    <li className={styles.row} data-severity={alert.severity}>
      <p className={styles.head}><strong>{alert.severity}</strong> <span>{alert.key}</span></p>
      <p className={styles.body}>{alert.text}</p>
      <p className={styles.meta}>{alert.times > 1 ? `${alert.times} times, ` : ''}first {etDateTime(alert.first)}, last {etDateTime(alert.last)}. {standing(alert)}.</p>
      {alert.waits_for_owner && (
        <button type="button" className={styles.action} onClick={() => { void acknowledge(alert).then(setProblem) }}>Acknowledge</button>
      )}
      {problem !== null && <p className={styles.problem}>{problem}</p>}
    </li>
  )
}
export function Inbox({ engine, open, waiting, acknowledge, onClose }: InboxProps) {
  const [rows, setRows] = useState<readonly Alert[] | null>(null)
  const [problem, setProblem] = useState<string | null>(null)
  const [more, setMore] = useState(true)
  useEffect(() => {
    if (!open) return
    let alive = true
    void engine.inbox(null).then((answer) => {
      if (!alive) return
      setProblem(answer.kind === 'answer' ? null : UNREAD)
      if (answer.kind === 'answer') {
        setRows(answer.data.alerts)
        setMore(answer.data.alerts.length > 0)
      }
    })
    return () => { alive = false }
  }, [engine, open, waiting])
  const older = async (): Promise<void> => {
    const last = rows?.at(-1)
    if (last === undefined) return
    const answer = await engine.inbox(last.alert_id)
    if (answer.kind !== 'answer') { setProblem(UNREAD); return }
    setRows((held) => [...(held ?? []), ...answer.data.alerts])
    setMore(answer.data.alerts.length > 0)
  }
  return (
    <Drawer open={open} title="Alert inbox" onClose={onClose}>
      {problem !== null && <p className={styles.problem} role="alert">{problem}</p>}
      {rows === null ? <p className={styles.meta}>Reading the inbox.</p> : rows.length === 0 ? <p className={styles.meta}>No alerts.</p> : (
        <ul className={styles.list} aria-label="Alerts">
          {rows.map((alert) => <Row key={alert.alert_id} alert={alert} acknowledge={acknowledge} />)}
        </ul>
      )}
      {more && rows !== null && rows.length > 0 && <button type="button" className={styles.action} onClick={() => { void older() }}>Show older alerts</button>}
    </Drawer>
  )
}
