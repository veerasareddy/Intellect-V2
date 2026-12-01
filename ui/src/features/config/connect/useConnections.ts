import { useCallback, useState } from 'react'
import { fetchConnections, type Connections } from '@/data/settings'
import { mapResult, useFeed, type Feed } from '@/shared/useFeed'
import { usePageActive } from '@/shared/usePageActive'
const POLL_MS = 2000
/** The brokers and channels with their states, refreshed every two seconds while the tab is visible (a pairing is noticed by itself), and `reload` to refresh at once. */
export function useConnections(): { feed: Feed<Connections>; reload: () => void } {
  const [version, setVersion] = useState(0)
  const load = useCallback(async () => mapResult(await fetchConnections(), (c) => c), [])
  const feed = useFeed(load, POLL_MS, usePageActive(), version)
  return { feed, reload: () => { setVersion((v) => v + 1) } }
}
