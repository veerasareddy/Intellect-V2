import { useCallback } from 'react'
import { fetchContext, type MarketContext } from '@/data/context'
import { mapResult, useFeed, type Feed } from '@/shared/useFeed'
import { usePageActive } from '@/shared/usePageActive'
const POLL_MS = 5000
/** The market around one instrument, asked for once every five seconds while the tab is open and visible. */
export function useMarketContext(symbol: string, active: boolean): Feed<MarketContext> {
  const load = useCallback(async () => mapResult(await fetchContext(symbol), (c) => c), [symbol])
  return useFeed(load, POLL_MS, usePageActive() && active)
}
