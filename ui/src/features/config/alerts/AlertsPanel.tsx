import { useCallback, useEffect, useState } from 'react'
import { fetchAlertsPanel, fetchPreview, type AlertPreview, type AlertsPanel as Panel } from '@/data/settings'
import { mapResult, useFeed } from '@/shared/useFeed'
import { usePageActive } from '@/shared/usePageActive'
import styles from './AlertsPanel.module.css'
function Matrix({ routing }: { routing: Panel['routing'] }) {
  const ids = routing[0]?.channels.map((c) => c.id) ?? []
  return (
    <table className={styles.matrix} aria-label="Which alert goes where">
      <thead><tr><th scope="col">Alert</th><th scope="col">How serious</th>{ids.map((id) => <th key={id} scope="col">{id === 'in-app' ? 'App' : id === 'sms' ? 'Text' : id}</th>)}</tr></thead>
      <tbody>
        {routing.map((r) => (
          <tr key={r.key}>
            <td>{r.label}<small>{r.lane}</small></td><td>{r.severity}</td>
            {r.channels.map((c) => <td key={c.id} className={styles.cell} data-routed={c.routed} data-on={c.on}>{c.routed ? (c.on ? '✓' : '✓ off') : '—'}<span className={styles.sr}>{c.routed ? (c.on ? ' sent' : ' routed but the channel is off') : ' not sent'}</span></td>)}
          </tr>
        ))}
      </tbody>
    </table>
  )
}
function Previews({ events }: { events: Panel['events'] }) {
  const [key, setKey] = useState(events[0]?.key ?? '')
  const [shown, setShown] = useState<AlertPreview | null>(null)
  useEffect(() => { if (key !== '') void fetchPreview(key).then((r) => { if (r.ok) setShown(r.data) }) }, [key])
  return (
    <div>
      <label className={styles.pick}><span>Preview this alert</span><select value={key} onChange={(e) => { setKey(e.target.value) }}>{events.map((e) => <option key={e.key} value={e.key}>{e.label}</option>)}</select></label>
      <div className={styles.previews}>
        {shown?.messages.map((m) => (
          <figure key={m.channel} className={styles.message} aria-label={`${m.channel} message`}>
            <figcaption>{m.channel === 'in-app' ? 'In the app' : m.channel === 'telegram' ? 'Telegram' : 'Email'}</figcaption>
            {m.subject === null ? null : <strong>{m.subject}</strong>}
            <pre>{m.body}</pre>
          </figure>
        ))}
      </div>
    </div>
  )
}
/** The Alerts section's panel (REQ-UI-041): which alert goes where, and what each message would say. Connecting Telegram and email, and testing them, is under Connect. */
export function AlertsPanel() {
  const load = useCallback(async () => mapResult(await fetchAlertsPanel(), (p) => p), [])
  const feed = useFeed(load, 4000, usePageActive())
  if (feed.state === 'loading') return <p className={styles.note} role="status">Loading the alert channels…</p>
  if (feed.state === 'failed') return <p className={styles.problem} role="alert">The alert channels could not be loaded.</p>
  const p = feed.value
  return (
    <div className={styles.panel}>
      <h3 className={styles.title}>Which alert goes where</h3>
      <p className={styles.note}>A ✓ means the alert is routed to that channel. “off” means that channel is not connected or is switched off below. Routing is shown as it is; every alert always reaches the app.</p>
      <div className={styles.scroll}><Matrix routing={p.routing} /></div>
      <h3 className={styles.title}>What a message says</h3>
      <p className={styles.note}>Messages that leave the app follow the privacy and account-masking settings below.</p>
      <Previews events={p.events} />
    </div>
  )
}
