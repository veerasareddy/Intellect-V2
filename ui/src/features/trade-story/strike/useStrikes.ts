import { useCallback } from 'react'
import { fetchStrikes, type StrikeList } from '@/data/strikes'
import { mapResult, useFeed, type Feed } from '@/shared/useFeed'
import { usePageActive } from '@/shared/usePageActive'
const REFRESH_MS = 60_000
/** The strikes of one instrument. Which strikes exist hardly changes during a day, so this asks once a minute, and not at all while the browser tab is hidden. */
export function useStrikes(symbol: string): Feed<StrikeList> {
  const load = useCallback(async () => mapResult(await fetchStrikes(symbol), (s) => s), [symbol])
  return useFeed(load, REFRESH_MS, usePageActive())
}
