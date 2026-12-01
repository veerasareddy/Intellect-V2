import { useCallback } from 'react'
import { fetchStudy, type TradeStudy } from '@/data/tradeStudy'
import { mapResult, useFeed, type Feed } from '@/shared/useFeed'
import { usePageActive } from '@/shared/usePageActive'
const POLL_MS = 15_000
/** One closed trade's study. It never changes once the trade is final, so it is read again only now and then. */
export function useStudy(tradeId: string): Feed<TradeStudy> {
  const load = useCallback(async () => mapResult(await fetchStudy(tradeId), (s) => s), [tradeId])
  return useFeed(load, POLL_MS, usePageActive())
}
