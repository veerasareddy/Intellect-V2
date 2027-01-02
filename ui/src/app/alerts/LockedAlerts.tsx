// While the app is locked the Login page says how many alerts wait and nothing of what they say (19 §4).
// No topic is served then, so it asks `system.status` every 5 seconds while its window shows.
import { useEffect, useState } from 'react'
import type { OwnerEngine } from '@/data/owner'
import styles from './Alerts.module.css'
export const ASK_EVERY_MS = 5000
export function LockedAlerts({ owner }: { owner: Pick<OwnerEngine, 'status'> }) {
  const [waiting, setWaiting] = useState<number | null>(null)
  useEffect(() => {
    let alive = true
    const ask = async (): Promise<void> => {
      if (document.visibilityState !== 'visible') return
      const answer = await owner.status()
      if (alive && answer.kind === 'answer') setWaiting(answer.data.alerts_waiting ?? null)
    }
    void ask()
    const timer = setInterval(() => { void ask() }, ASK_EVERY_MS)
    return () => {
      alive = false
      clearInterval(timer)
    }
  }, [owner])
  if (waiting === null || waiting === 0) return null
  return (
    <p className={styles.locked} role="status" aria-label="Alerts that wait">
      <strong className={styles.count}>{waiting}</strong> {waiting === 1 ? 'alert waits' : 'alerts wait'} for you. Sign in to read {waiting === 1 ? 'it' : 'them'}.
    </p>
  )
}
