import { useCallback } from 'react'
import { fetchBars, type Bars } from '@/data/manual'
import { mapResult, useFeed, type Feed } from '@/shared/useFeed'
import { usePageActive } from '@/shared/usePageActive'
/** A strike chart does not need a second-by-second update: the newest bar moves and the rest is stored, so it asks every five seconds, and not while the browser tab is hidden. */
const EVERY_MS = 5000
/** The bars of one option contract, from the same bars endpoint as the Manual page's charts. */
export function useStrikeBars(symbol: string, timeframe: string, contractId: string): Feed<Bars> {
  const load = useCallback(async () => mapResult(await fetchBars(symbol, timeframe, contractId), (b) => b), [symbol, timeframe, contractId])
  return useFeed(load, EVERY_MS, usePageActive())
}
