import { useCallback, useMemo, useState } from 'react'
import type { BarsRequest, ChartBars, HistoryReadiness, Strikes } from '@/contract/types'
import { marketEngine, type MarketEngine } from '@/data/market'
import { strikesEngine, type StrikesEngine } from '@/data/strikes'
import { fitted, useAsked, type Asked } from '@/shared/useAsked'
import { usePageActive } from '@/shared/usePageActive'

/** A strike chart does not need a second-by-second update: the newest bar moves and the rest is stored. */
export const BARS_MS = 5000
export const STRIKES_MS = 60_000
/** The window of sessions an option's history is kept for (REQ-MD-018). */
const SESSIONS = 5

export function useStrikeEngines() {
  const [engines] = useState(() => {
    const strikes = strikesEngine()
    const market = marketEngine()
    return strikes === null || market === null ? null : { strikes, market }
  })
  return engines
}
export type StrikeEngines = NonNullable<ReturnType<typeof useStrikeEngines>>

/** The strikes of one instrument. Which exist hardly changes during a day. */
export function useStrikes(engine: StrikesEngine, symbol: string): Asked<Strikes> {
  const ask = useMemo(() => async () => fitted(await engine.strikes(symbol), (d) => d.symbol === symbol), [engine, symbol])
  return useAsked(ask, STRIKES_MS, usePageActive())
}

/** The bars of exactly the contract asked for. */
export function useStrikeBars(engine: MarketEngine, contractId: string, tf: BarsRequest['tf']): Asked<ChartBars> {
  const ask = useCallback(
    async () => fitted(await engine.bars({ contract_id: contractId, tf, sessions: SESSIONS }), (d) => d.contract_id === contractId && d.tf === tf),
    [engine, contractId, tf],
  )
  return useAsked(ask, BARS_MS, usePageActive())
}

/** Where the figures come from: nothing is drawn before that is known. */
export function useSources(engine: MarketEngine): Asked<HistoryReadiness> {
  const ask = useCallback(() => engine.readiness(), [engine])
  return useAsked(ask, STRIKES_MS, usePageActive())
}
