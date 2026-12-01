import { useCallback, useState } from 'react'
import { fetchPositions, type Positions } from '@/data/positions'
import { mapResult, useFeed, type Feed } from '@/shared/useFeed'
import { usePageActive } from '@/shared/usePageActive'
const POLL_MS = 2000
/** The positions, refreshed every two seconds, and `reload` to refresh at once after a command. */
export function usePositions(): { feed: Feed<Positions>; reload: () => void } {
  const [version, setVersion] = useState(0)
  const load = useCallback(async () => mapResult(await fetchPositions(), (p) => p), [])
  const feed = useFeed(load, POLL_MS, usePageActive(), version)
  return { feed, reload: () => { setVersion((v) => v + 1) } }
}
