// The questions the upper half of the page asks the engine, each on its own timer.
import { useCallback, useMemo, useState } from 'react'
import type { BarsRequest, ChartBars, HistoryReadiness, InstrumentReadiness, InstrumentQuote, OptionChain } from '@/contract/types'
import { marketEngine, type MarketEngine, type QuoteEvent } from '@/data/market'
import { fitted, useAsked, type Asked } from '@/shared/useAsked'
import { useFollowed } from '@/shared/useFollowed'
import { TRADED } from './logic/market'
import { usePageActive } from '@/shared/usePageActive'

export const CHAIN_MS = 2000
export const SLOW_MS = 10_000
export const EXPIRIES_MS = 30_000
export const CONTEXT_MS = 5000
/** The prices the page follows: its instruments and the VIX. */
const PRICED: readonly string[] = [...TRADED, 'VIX']

/** What the whole page knows about the market. In a browser there is no engine and nothing is known. */
export interface Market {
  readonly engine: MarketEngine | null
  /** None until the readiness says where the figures come from. */
  readonly quoteOf: (symbol: string) => InstrumentQuote | null
  /** Why the price held may be old; null while its topic is in step. */
  readonly quoteProblem: (symbol: string) => string | null
  readonly readiness: Asked<HistoryReadiness>
  readonly readinessOf: (symbol: string) => InstrumentReadiness | null
  readonly known: boolean
  /** The figures are invented ones: the mark stands on the page. */
  readonly synthetic: boolean
}

export function useMarket(): Market {
  const [engine] = useState(() => marketEngine())
  const active = usePageActive()
  const follow = useMemo(() => (engine === null ? null : (topic: string) => (listener: (event: QuoteEvent) => void) => engine.followQuote(topic, listener)), [engine])
  const quotes = useFollowed(PRICED, follow, active)
  const readiness = useAsked(useMemo(() => (engine === null ? null : () => engine.readiness()), [engine]), SLOW_MS, active)
  const known: HistoryReadiness | null = readiness.data
  return {
    engine,
    quoteOf: (symbol) => (known === null ? null : quotes(symbol).data),
    quoteProblem: (symbol) => quotes(symbol).problem,
    readiness,
    readinessOf: (symbol) => known?.instruments.find((i) => i.symbol === symbol) ?? null,
    known: known !== null,
    synthetic: known?.instruments.some((i) => i.source === 'synthetic') === true,
  }
}

/** The chain of the instrument's next expiry. `none` when the engine lists no expiry, so there is no chain to ask for. */
export interface ChainFeed extends Asked<OptionChain> { readonly none: boolean; /** The question for the expiry days. */ readonly list: Asked<unknown> }

export function useChain(engine: MarketEngine | null, symbol: string): ChainFeed {
  const active = usePageActive()
  const listed = useAsked(useMemo(() => (engine === null ? null : async () => fitted(await engine.expiries(symbol), (d) => d.symbol === symbol)), [engine, symbol]), EXPIRIES_MS, active)
  const expiry = listed.data?.expiries[0] ?? null
  const ask = useMemo(() => (engine === null || expiry === null ? null : async () => fitted(await engine.chain(symbol, expiry),(d) => d.symbol === symbol && d.expiry === expiry)), [engine, symbol, expiry])
  const chain = useAsked(ask, CHAIN_MS, active)
  // A chain that is there is old by its own question alone; the list's failure says nothing about it.
  return { ...chain, problem: chain.data === null ? (chain.problem ?? listed.problem) : chain.problem, none: listed.data !== null && expiry === null, list: listed }
}

/** The bars of exactly what was asked for: an answer for another instrument or contract is not shown. */
export function useChartBars(engine: MarketEngine | null, instrument: string, tf: BarsRequest['tf'], contractId: string | null): Asked<ChartBars> {
  const ask = useCallback(
    async (to: MarketEngine) => {
      const reply = await to.bars(contractId === null ? { symbol: instrument, tf, sessions: 1 } : { contract_id: contractId, tf, sessions: 1 })
      return fitted(reply,(d) => d.contract_id === contractId && d.symbol === instrument && d.tf === tf)
    },
    [instrument, tf, contractId],
  )
  return useAsked(useMemo(() => (engine === null ? null : () => ask(engine)), [engine, ask]), CHAIN_MS, usePageActive())
}

/** The VIX of the market context. It is the same for every instrument. */
export function useVix(engine: MarketEngine | null) {
  return useAsked(useMemo(() => (engine === null ? null : () => engine.context('SPX')), [engine]), CONTEXT_MS, usePageActive())
}
