// The market queries that the Options and Manual pages ask (19 §4), as the bridge carries them.
import type {
  BarsRequest, ChainRequest, ChartBars, Expiries, HistoryReadiness, InstrumentRequest, Intelligence, MarketContext,
  NoFields, OptionChain,
} from '@/contract/types'

export const MARKET_CALLS = {
  'market.expiries': 'market_expiries',
  'market.chain': 'market_chain',
  'market.bars': 'market_bars',
  'market.history_readiness': 'market_history_readiness',
  'market.intelligence': 'market_intelligence',
  'market.context': 'market_context',
} as const

export interface MarketQueries {
  'market.expiries': { request: InstrumentRequest; answer: Expiries }
  'market.chain': { request: ChainRequest; answer: OptionChain }
  'market.bars': { request: BarsRequest; answer: ChartBars }
  'market.history_readiness': { request: NoFields; answer: HistoryReadiness }
  'market.intelligence': { request: InstrumentRequest; answer: Intelligence }
  'market.context': { request: InstrumentRequest; answer: MarketContext }
}
