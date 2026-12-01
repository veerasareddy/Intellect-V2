import { useCallback, useState } from 'react'
import { fetchWealth, type Wealth } from '@/data/wealth'
import { mapResult, useFeed, type Feed } from '@/shared/useFeed'
import { usePageActive } from '@/shared/usePageActive'
const POLL_MS = 3000
/** The plan being viewed (the active one until the owner picks another), refreshed every three seconds, and `reload` to refresh at once. */
export function useWealth(): { feed: Feed<Wealth>; viewing: string | null; view: (plan: string | null) => void; reload: () => void } {
  const [viewing, setViewing] = useState<string | null>(null)
  const [version, setVersion] = useState(0)
  const load = useCallback(async () => mapResult(await fetchWealth(viewing), (w) => w), [viewing])
  const feed = useFeed(load, POLL_MS, usePageActive(), version)
  return { feed, viewing, view: setViewing, reload: () => { setVersion((v) => v + 1) } }
}
