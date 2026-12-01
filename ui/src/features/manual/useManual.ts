import { useCallback, useState } from 'react'
import { fetchManual, type Manual } from '@/data/manual'
import { mapResult, useFeed, type Feed } from '@/shared/useFeed'
import { usePageActive } from '@/shared/usePageActive'
const POLL_MS = 1000
/** The instruments, the chain and the route (to the broker the owner picked, or the one set in Config), refreshed every second. `reload` fetches at once, for example after an instrument switch. */
export function useManual(broker: string | null): { feed: Feed<Manual>; reload: () => void } {
  const [version, setVersion] = useState(0)
  const load = useCallback(async () => mapResult(await fetchManual(null, broker), (m) => m), [broker])
  const feed = useFeed(load, POLL_MS, usePageActive(), version)
  return { feed, reload: () => { setVersion((v) => v + 1) } }
}
