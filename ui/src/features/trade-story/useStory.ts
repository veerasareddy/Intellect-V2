import { useCallback } from 'react'
import { fetchStory, type TradeStory } from '@/data/decisions'
import { usePageActive } from '@/shared/usePageActive'
import { mapResult, useFeed, type Feed } from '@/shared/useFeed'
const POLL_MS = 3000
/** A trade's story. It is polled because a working trade keeps adding events. */
export function useStory(tradeId: string): Feed<TradeStory> {
  const load = useCallback(async () => mapResult(await fetchStory(tradeId), (s) => s), [tradeId])
  return useFeed(load, POLL_MS, usePageActive())
}
