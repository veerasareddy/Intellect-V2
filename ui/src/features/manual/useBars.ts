import { useCallback } from 'react'
import { fetchBars, type Bars } from '@/data/manual'
import { mapResult, useFeed, type Feed } from '@/shared/useFeed'
import { usePageActive } from '@/shared/usePageActive'
const POLL_MS = 2000
/** Bars for the chart: the underlying, or one contract when `contractId` is given. A chart that needs no second-by-second update asks less often with `everyMs`. */
export function useBars(symbol: string, timeframe: string, contractId: string | null, everyMs = POLL_MS): Feed<Bars> {
  const load = useCallback(async () => mapResult(await fetchBars(symbol, timeframe, contractId), (b) => b), [symbol, timeframe, contractId])
  return useFeed(load, everyMs, usePageActive())
}
