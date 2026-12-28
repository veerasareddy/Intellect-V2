import { useCallback, useState } from 'react'
import { fetchSpreads, type SpreadRange, type Spreads } from '@/data/spreads'
import { mapResult, useFeed, type Feed } from '@/shared/useFeed'
import { usePageActive } from '@/shared/usePageActive'
const POLL_MS = 1000
/** The spreads page, refreshed every second while the tab is visible, and `reload` to refresh at once. */
export function useSpreads(range: SpreadRange): { feed: Feed<Spreads>; reload: () => void } {
  const [version, setVersion] = useState(0)
  const { range: kind, from, to } = range
  const load = useCallback(async () => mapResult(await fetchSpreads({ range: kind, ...(from ? { from } : {}), ...(to ? { to } : {}) }), (s) => s), [kind, from, to])
  const feed = useFeed(load, POLL_MS, usePageActive(), version)
  return { feed, reload: () => { setVersion((v) => v + 1) } }
}
