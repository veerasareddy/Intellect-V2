import { useCallback, useMemo, useState } from 'react'
import { decisionLogEngine, type DecisionLogEngine } from '@/data/decisionLog'
import { marketEngine } from '@/data/market'
import { fitted, useAsked } from '@/shared/useAsked'
import { useAskedOnChange } from '@/shared/useAskedOnChange'
import { usePageActive } from '@/shared/usePageActive'
import { useNews } from './news'

/** The market around the instrument is prices, which the engine does not count as use of the session. */
export const CONTEXT_MS = 5000

/** The two engines the Decisions tab reads; null in a browser, where there is none. */
export function useEngines() {
  const [engines] = useState(() => {
    const log = decisionLogEngine()
    const market = marketEngine()
    return log === null || market === null ? null : { log, market }
  })
  return engines
}
export type Engines = NonNullable<ReturnType<typeof useEngines>>

/** The scanners, the signals and the decisions of one instrument, and the market around it. */
export function useLog({ log, market }: Engines, symbol: string) {
  const active = usePageActive()
  const news = useNews()
  const context = useCallback(async () => fitted(await market.context(symbol), (c) => c.symbol === symbol), [market, symbol])
  const decisions = useCallback(
    async () => fitted(await log.decisions(symbol), (list) => list.decisions.every((d) => d.instrument === symbol)),
    [log, symbol],
  )
  return {
    context: useAsked(context, CONTEXT_MS, active),
    scanners: useAskedOnChange(log.scanners, news.scanners, active),
    // A signal is told of on `scanners`, what became of it on `decisions`.
    tape: useAskedOnChange(log.tape, news.scanners + news.decisions, active),
    decisions: useAskedOnChange(decisions, news.decisions, active),
  }
}

/** One decision. It is asked again when a decision changes: its trade can begin while it is looked at. */
export function useDecision(log: DecisionLogEngine, id: string | null) {
  const ask = useMemo(
    () => (id === null ? null : async () => fitted(await log.decision(id), (d) => d.decision_id === id)),
    [log, id],
  )
  return useAskedOnChange(ask, useNews().decisions, usePageActive())
}
