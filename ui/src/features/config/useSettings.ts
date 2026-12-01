import { useCallback, useState } from 'react'
import { fetchSettings, type Settings } from '@/data/settings'
import { mapResult, useFeed, type Feed } from '@/shared/useFeed'
import { usePageActive } from '@/shared/usePageActive'
const POLL_MS = 3000
/** The settings, refreshed every three seconds while the tab is visible, and `reload` to refresh at once. */
export function useSettings(): { feed: Feed<Settings>; reload: () => void } {
  const [version, setVersion] = useState(0)
  const load = useCallback(async () => mapResult(await fetchSettings(), (s) => s), [])
  const feed = useFeed(load, POLL_MS, usePageActive(), version)
  return { feed, reload: () => { setVersion((v) => v + 1) } }
}
