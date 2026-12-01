import { useState } from 'react'
import type { TradeRow } from '@/data/trades'
import { findTrade } from './logic/findTrade'
/** Looks a typed trade up and opens it. Not found says so, and keeps the person where they are. */
export function useSearch(trades: readonly TradeRow[], open: (id: string) => void): { run: (text: string) => void; error: string | null } {
  const [error, setError] = useState<string | null>(null)
  return {
    error,
    run: (text) => {
      const found = findTrade(trades, text)
      if (found) { setError(null); open(found.trade_id) } else setError(`Trade "${text}" not found`)
    },
  }
}
