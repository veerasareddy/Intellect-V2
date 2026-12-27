// What the Rust engine answers about the market (19 §4), inside the app only: the figures of the
// Options page and of the upper half of the Manual page. Answers are passed on as the engine sent
// them; nothing is worked out here. A field the contract does not name makes an answer malformed.
import { z } from 'zod'
import type {
  BarsRequest, ChartBars, ChartBar, ChainOption, ChainStrike, Expiries, HeikinAshi, HistoryReadiness,
  InstrumentQuote, InstrumentReadiness, Intelligence, MoxyPoint, MoxyState, OptionChain,
  QuietStretch, SignalVote, IvRegime, MoveCard, PutCall, GammaExposure, StrikeZones, MoxyAggregate, MoxySide,
  MarketContext,
} from '@/contract/types'
import { contractSchema, createBridge, insideApp, type Answer, type TopicEvent, type Transport } from './bridge'

const text = z.string()
const word = text.nullable()
const count = z.number().int().nonnegative()
const quality = z.enum(['WARMING', 'LIVE', 'STALE', 'DOWN', 'RECOVERING'])
const momentum = z.enum(['BULL', 'BEAR'])
const lean = z.enum(['BULL', 'BEAR', 'NEUTRAL'])
const timeFrame = z.enum(['1m', '2m', '5m', '10m', '15m', '30m', '1h', '1d'])
const known = <T extends z.ZodType>(of: T) => z.union([z.strictObject({ value: of }), z.strictObject({ unknown: text })])

const quote = contractSchema<InstrumentQuote>()(z.strictObject({ symbol: text, last: word, change: word, change_pct: word, quality, age_ms: count.nullable(), implied: word }))
const expiries = contractSchema<Expiries>()(z.strictObject({ symbol: text, expiries: z.array(text) }))

const option = contractSchema<ChainOption>()(z.strictObject({ contract_id: text, bid: word, ask: word, mid: word, delta: word, gamma: word, theta: word, vega: word, iv: word, age_ms: count.nullable(), moxy: momentum.nullable() }))
const strike = contractSchema<ChainStrike>()(z.strictObject({ strike: text, call: option.nullable(), put: option.nullable() }))
const chain = contractSchema<OptionChain>()(z.strictObject({ symbol: text, expiry: text, spot: word, atm_strike: word, quality, greeks_age_ms: count.nullable(), strikes: z.array(strike) }))

const bar = contractSchema<ChartBar>()(z.strictObject({ start: text, open: text, high: text, low: text, close: text }))
const haBar = contractSchema<HeikinAshi>()(z.strictObject({ open: text, high: text, low: text, close: text }))
const point = contractSchema<MoxyPoint>()(z.strictObject({ momentum: text, signal: text, histogram: text }))
const moxyState = contractSchema<MoxyState>()(z.strictObject({ momentum, acceleration: z.enum(['UP', 'DOWN']), zero_line: z.enum(['ABOVE', 'BELOW']) }))
const line = z.array(word)
export const BARS = contractSchema<ChartBars>()(z.strictObject({
  symbol: text, contract_id: word, tf: timeFrame, bars: z.array(bar), origins: z.array(z.enum(['live', 'vendor_hist', 'snapshot'])), heikin_ashi: z.array(haBar),
  ema_8: line, ema_21: line, ema_50: line, ema_100: line, sma_18: line, hma_21: line, vwap: line.nullable(), moxy: z.array(point.nullable()), moxy_state: moxyState.nullable(),
}))

const quiet = contractSchema<QuietStretch>()(z.strictObject({ contract_id: text, from: text, to: text }))
const names = z.array(text)
const instrumentReadiness = contractSchema<InstrumentReadiness>()(z.strictObject({
  symbol: text, ready_pct: word, gate_pct: text, entries_open: z.boolean(), complete: count, fillable: count,
  filling: names, gapped: names, listed_late: names, vendor_unavailable: names, unfilled: names, quiet: z.array(quiet),
  oldest_incomplete: word, source: z.enum(['tastytrade', 'ibkr', 'synthetic']).nullable(), last_topup: word, next_topup: word,
  vog_ready: count, vog_min_bars: count, moxy_ready: count, moxy_min_bars: count, full_history: count, window_sessions: count,
}))
const readiness = contractSchema<HistoryReadiness>()(z.strictObject({ instruments: z.array(instrumentReadiness) }))

const signal = contractSchema<SignalVote>()(z.strictObject({ lean, enough: z.boolean(), voted: count, up: count, neither: count, down: count }))
const iv = contractSchema<IvRegime>()(z.strictObject({
  call_iv: known(text), put_iv: known(text), atm_iv: known(text), realised: known(z.strictObject({ value: text, sessions: count })), iv_to_realised: known(text),
  favours: known(z.enum(['BUYERS', 'SELLERS', 'FAIR'])), iv_rank: known(text), spread: known(text), gamma: known(text), theta: known(text), vega: known(text),
}))
const move = contractSchema<MoveCard>()(z.strictObject({ amount: text, low: text, high: text, pct: text, prior_close: known(text), lean: known(lean) }))
const putCall = contractSchema<PutCall>()(z.strictObject({ ratio: text, call_premium: text, put_premium: text, call_share: text, lean }))
const gamma = contractSchema<GammaExposure>()(z.strictObject({
  currency: text, net_gex: text, regime: known(z.enum(['SHORT', 'LONG'])), call_wall: word, put_wall: word, top_calls: z.array(z.strictObject({ strike: text, gex: text })),
}))
const strikeGamma = z.array(z.strictObject({ strike: text, gamma: text }))
const zones = contractSchema<StrikeZones>()(z.strictObject({ max_pain: known(text), atm_gamma: known(text), resistance: known(strikeGamma), support: known(strikeGamma), lean: known(lean) }))
const aggregatePoint = z.strictObject({ start: text, momentum: text, signal: text, histogram: text })
const side = contractSchema<MoxySide>()(z.strictObject({ points: z.array(aggregatePoint), state: moxyState, strikes: count, left_out: count }))
const moxy = contractSchema<MoxyAggregate>()(z.strictObject({ calls: known(side), puts: known(side), lean: known(lean) }))
const intelligence = contractSchema<Intelligence>()(z.strictObject({
  symbol: text, instruments: names, now: text, expiry: word, spot: word, currency: text, signal, iv,
  expected_move: known(move), put_call: known(putCall), gamma: known(gamma), zones, moxy,
}))

const context = contractSchema<MarketContext>()(z.strictObject({
  symbol: text,
  vix: z.strictObject({ value: text, regime: z.enum(['under_15', '15_to_20', '20_to_25', 'from_25']) }).nullable(),
  expected_move: z.strictObject({ amount: text, low: text, high: text }).nullable(),
  moxy_calls: moxyState.nullable(), moxy_puts: moxyState.nullable(), strikes_ready: count, strikes_total: count,
}))

/** A change of a price: the engine sends the whole quote. */
export type QuoteEvent = TopicEvent<InstrumentQuote, InstrumentQuote>

export interface MarketEngine {
  /** Follows the price of one instrument on its topic and gives the function that stops. */
  readonly followQuote: (symbol: string, listener: (event: QuoteEvent) => void) => () => unknown
  readonly expiries: (symbol: string) => Promise<Answer<Expiries>>
  readonly chain: (symbol: string, expiry: string) => Promise<Answer<OptionChain>>
  readonly bars: (request: BarsRequest) => Promise<Answer<ChartBars>>
  readonly readiness: () => Promise<Answer<HistoryReadiness>>
  readonly intelligence: (symbol: string) => Promise<Answer<Intelligence>>
  readonly context: (symbol: string) => Promise<Answer<MarketContext>>
}

/** The engine's figures, or null in a browser, where there is no engine. */
export function marketEngine(inside: () => boolean = insideApp, transport?: Transport): MarketEngine | null {
  if (!inside()) return null
  const bridge = createBridge(transport)
  return {
    followQuote: (symbol, listener) => bridge.subscribe(`quotes:${symbol}`, { snapshot: quote, delta: quote }, listener),
    expiries: (symbol) => bridge.query('market.expiries', { symbol }, expiries),
    chain: (symbol, expiry) => bridge.query('market.chain', { symbol, expiry }, chain),
    bars: (request) => bridge.query('market.bars', request, BARS),
    readiness: () => bridge.query('market.history_readiness', {}, readiness),
    intelligence: (symbol) => bridge.query('market.intelligence', { symbol }, intelligence),
    context: (symbol) => bridge.query('market.context', { symbol }, context),
  }
}
