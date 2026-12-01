import { useCallback, useState } from 'react'
import { fetchSpreads, type Spreads } from '@/data/spreads'
import { mapResult, useFeed, type Feed } from '@/shared/useFeed'
import { usePageActive } from '@/shared/usePageActive'
const POLL_MS = 1000
/** The spreads page, refreshed every second while the tab is visible, and `reload` to refresh at once. */
export function useSpreads(): { feed: Feed<Spreads>; reload: () => void } {
  const [version, setVersion] = useState(0)
  const load = useCallback(async () => mapResult(await fetchSpreads(), (s) => s), [])
  const feed = useFeed(load, POLL_MS, usePageActive(), version)
  return { feed, reload: () => { setVersion((v) => v + 1) } }
}
