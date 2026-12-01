import { useCallback, useEffect, useRef, useState } from 'react'
import { fetchHealth, type HealthSnapshot } from '@/data/health'
import { loadCachedHealth, saveCachedHealth } from './healthCache'
import { startHealthFeed } from './healthFeed'

export interface LiveHealth {
  readonly health: HealthSnapshot | null
  /** The server could not be reached; the last good snapshot is still shown. */
  readonly failing: boolean
  readonly show: (snapshot: HealthSnapshot) => void
  readonly refresh: () => Promise<void>
  readonly retry: () => void
}

/** The current health snapshot, live while `active`. Starts from the cached one so reloads show data at once. */
export function useLiveHealth(active: boolean): LiveHealth {
  const [health, setHealth] = useState<HealthSnapshot | null>(() => loadCachedHealth(Date.now()))
  const [failing, setFailing] = useState(false)
  const [nonce, setNonce] = useState(0)
  const hasData = useRef(health !== null)

  const show = useCallback((snapshot: HealthSnapshot) => {
    hasData.current = true
    setHealth(snapshot)
    setFailing(false)
    saveCachedHealth(snapshot, Date.now())
  }, [])

  const refresh = useCallback(async () => {
    const result = await fetchHealth()
    if (result.ok) show(result.data)
  }, [show])

  useEffect(() => {
    if (!active) return
    return startHealthFeed({ onSnapshot: show, onFailure: () => { setFailing(true) }, hasData: () => hasData.current })
  }, [active, nonce, show])

  const retry = useCallback(() => { setNonce((n) => n + 1) }, [])
  return { health, failing, show, refresh, retry }
}
