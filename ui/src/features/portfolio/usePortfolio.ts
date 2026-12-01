import { useCallback } from 'react'
import { fetchPortfolio, type Portfolio } from '@/data/portfolio'
import { mapResult, useFeed, type Feed } from '@/shared/useFeed'
import { usePageActive } from '@/shared/usePageActive'
const POLL_MS = 2000
export function usePortfolio(): Feed<Portfolio> {
  const load = useCallback(async () => mapResult(await fetchPortfolio(), (p) => p), [])
  return useFeed(load, POLL_MS, usePageActive())
}
