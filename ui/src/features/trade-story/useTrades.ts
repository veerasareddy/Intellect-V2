import { useCallback } from 'react'
import { fetchTrades, type TradeRow } from '@/data/trades'
import { usePageActive } from '@/shared/usePageActive'
import { useFeed, type Feed } from '@/shared/useFeed'
const TRADES_POLL_MS = 3000
const TRADES_LIMIT = 200
export function useTrades(): Feed<readonly TradeRow[]> {
  const load = useCallback(async () => {
    const result = await fetchTrades(TRADES_LIMIT)
    return result.ok ? { ok: true as const, data: result.data.trades } : { ok: false as const }
  }, [])
  return useFeed(load, TRADES_POLL_MS, usePageActive())
}
