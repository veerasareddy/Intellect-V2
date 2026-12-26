import { useCallback } from 'react'
import type { MarketEngine, QuoteEvent } from '@/data/market'
import { useAsked } from '@/shared/useAsked'
import { useFollowed } from '@/shared/useFollowed'
import { usePageActive } from '@/shared/usePageActive'

export const FIGURES_MS = 5000
export const READINESS_MS = 10_000

/** The figures of the chain of one instrument and its history, each asked on its own, and its price, which the engine sends by itself. */
export function useOptions(engine: MarketEngine, symbol: string) {
  const active = usePageActive()
  const intelligence = useAsked(useCallback(() => engine.intelligence(symbol), [engine, symbol]), FIGURES_MS, active)
  const follow = useCallback((topic: string) => (listener: (event: QuoteEvent) => void) => engine.followQuote(topic, listener), [engine])
  const quote = useFollowed([symbol], follow, active)(symbol)
  const readiness = useAsked(useCallback(() => engine.readiness(), [engine]), READINESS_MS, active)
  return { intelligence, quote, readiness }
}
