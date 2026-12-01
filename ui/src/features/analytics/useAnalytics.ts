import { useCallback } from 'react'
import { fetchAnalytics, type Analytics, type AnalyticsBook, type AnalyticsRange } from '@/data/analytics'
import { mapResult, useFeed, type Feed } from '@/shared/useFeed'
import { usePageActive } from '@/shared/usePageActive'
const POLL_MS = 5000
/** The statistics for a range and a book, refreshed every five seconds. Changing either fetches at once. */
export function useAnalytics(range: AnalyticsRange, book: AnalyticsBook): Feed<Analytics> {
  const load = useCallback(async () => mapResult(await fetchAnalytics(range, book), (a) => a), [range, book])
  return useFeed(load, POLL_MS, usePageActive())
}
