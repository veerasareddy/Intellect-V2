import { useCallback, useState } from 'react'
import { fetchPositions, type Positions } from '@/data/positions'
import { mapResult, useFeed, type Feed } from '@/shared/useFeed'
import { usePageActive } from '@/shared/usePageActive'
const POLL_MS = 1500
/** Every position and working order, refreshed every 1.5 seconds. The strip keeps the selected instrument's; the counts stay whole. */
export function useStrip(): { feed: Feed<Positions>; reload: () => void } {
  const [version, setVersion] = useState(0)
  const load = useCallback(async () => mapResult(await fetchPositions(), (p) => p), [])
  const feed = useFeed(load, POLL_MS, usePageActive(), version)
  return { feed, reload: () => { setVersion((v) => v + 1) } }
}
