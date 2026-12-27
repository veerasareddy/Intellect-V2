// The operations of 19 §4 that only the Trade Story page asks, as the bridge carries them.
import type {
  DecisionDetail, DecisionRequest, Decisions, DecisionsRequest, InstrumentRequest, Mode, NoFields, Scanners,
  SignalTape, Statistics, StatsRequest, Strikes, TapeRequest, Trade, TradeRequest, Trades, TradesRequest,
  ReceiptHistory, ReceiptRequest, TradeStudy, TradeTimeline,
} from '@/contract/types'

export const STORY_CALLS = {
  'mode.get': 'mode_get',
  'trades.list': 'trades_list',
  'trades.get': 'trades_get',
  'trades.study': 'trades_study',
  'trades.timeline': 'trades_timeline',
  'receipts.get': 'receipts_get',
  'stats.single': 'stats_single',
  'market.strikes': 'market_strikes',
  'scanners.list': 'scanners_list',
  'signals.tape': 'signals_tape',
  'decisions.list': 'decisions_list',
  'decisions.get': 'decisions_get',
} as const

export interface StoryQueries {
  'mode.get': { request: NoFields; answer: Mode }
  'trades.list': { request: TradesRequest; answer: Trades }
  'trades.get': { request: TradeRequest; answer: Trade }
  'trades.study': { request: TradeRequest; answer: TradeStudy }
  'trades.timeline': { request: TradeRequest; answer: TradeTimeline }
  'receipts.get': { request: ReceiptRequest; answer: ReceiptHistory }
  'stats.single': { request: StatsRequest; answer: Statistics }
  'market.strikes': { request: InstrumentRequest; answer: Strikes }
  'scanners.list': { request: NoFields; answer: Scanners }
  'signals.tape': { request: TapeRequest; answer: SignalTape }
  'decisions.list': { request: DecisionsRequest; answer: Decisions }
  'decisions.get': { request: DecisionRequest; answer: DecisionDetail }
}
