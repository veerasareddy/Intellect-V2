// What the Rust engine answers about scanners, signals and decisions (19 §4), inside the app only.
// Answers are passed on as the engine sent them: why something did not trade is the engine's word.
import { z } from 'zod'
import type {
  DecisionDetail, DecisionMarket, DecisionRow, Decisions, EndedBy, EntryGreeks, EvaluatedDefinition, JudgedCondition, JudgedGate,
  JudgedGroup, JudgedNode, ScannerRow, Scanners, SignalTape, StrikeReadings, TapeDecision, TapeRow, TracedStage,
} from '@/contract/types'
import { contractSchema, createBridge, insideApp, type Answer, type Transport } from './bridge'
import { CONTRACT } from './trades'

const text = z.string()
const word = text.nullable()
const count = z.number().int().nonnegative()
const side = z.enum(['CALL', 'PUT'])
const book = z.enum(['LIVE', 'PAPER', 'DRY'])
const outcome = z.enum(['APPROVED', 'NO_TRADE', 'SUPPRESSED'])
const frame = z.enum(['1m', '2m', '5m', '10m', '15m', '30m', '1h', '1d'])
const conditionResult = z.enum(['PASS', 'FAIL', 'SKIP', 'NOT_EVALUATED'])
const gateName = z.enum([
  'session_window', 'signal_cooling', 'strategy_rules', 'strike_selection', 'vog', 'plan_version',
  'live_approval', 'sizing', 'bounds', 'risk_rails', 'plan_step', 'reservation', 'mode',
  'quote_qualified', 'price_band', 'venue_ready', 'intent_valid', 'liquidation_window',
])

const definition = contractSchema<EvaluatedDefinition>()(z.strictObject({ id: text, version: count, name: text }))
const endedBy = contractSchema<EndedBy>()(z.strictObject({ gate: gateName.nullable(), reason_code: text, message: text }))

export const SCANNER = contractSchema<ScannerRow>()(z.strictObject({
  id: text, name: text, state: z.enum(['DRAFT', 'ACTIVE', 'PAUSED', 'ARCHIVED']), per_strike: z.boolean(), instrument: text,
  direction: side, sentence: text, trigger: text, time_frame: frame, price_min: word, price_max: word, last_signal: word,
  cooling_until: word, signals_today: count.nullable(),
}))
export const SCANNERS = contractSchema<Scanners>()(z.strictObject({ scanners: z.array(SCANNER) }))

const tapeDecision = contractSchema<TapeDecision>()(z.strictObject({ decision_id: text, strategy: definition, outcome, ended_by: endedBy.nullable() }))
export const TAPE_ROW = contractSchema<TapeRow>()(z.strictObject({
  at: text, scanner: definition, instrument: text, side, contract_id: word, contract: CONTRACT.nullable(), price: word, decision: tapeDecision.nullable(),
}))
const tape = contractSchema<SignalTape>()(z.strictObject({ signals: z.array(TAPE_ROW), more: z.boolean() }))

const readings = contractSchema<StrikeReadings>()(z.strictObject({
  ema_8: word, ema_21: word, ema_50: word, sma_18: word, moxy_bullish: z.boolean().nullable(), moxy_up: z.boolean().nullable(),
  moxy_above_zero: z.boolean().nullable(), heikin_ashi: z.strictObject({ green: count, of: count }).nullable(), bars: count.nullable(),
}))
const greeks = contractSchema<EntryGreeks>()(z.strictObject({ delta: word, gamma: word, theta: word, vega: word, iv: word }))
const market = contractSchema<DecisionMarket>()(z.strictObject({
  at: text, underlying: word, atm_strike: word, bid: word, ask: word, greeks: greeks.nullable(), vix: word, atm_iv: word,
  iv_rank: word, expected_move: word, put_call: word, net_gex: word, max_pain: word,
}))

const rowFields = {
  decision_id: text, at: text, book, scanner: definition.nullable(), strategy: definition.nullable(), instrument: text,
  side, contract_id: word, contract: CONTRACT.nullable(), outcome, ended_by: endedBy.nullable(),
  vog: z.enum(['GO', 'NO_GO', 'INSUFFICIENT_DATA', 'BYPASSED']).nullable(), bars: count.nullable(), readings: readings.nullable(), trade_id: word,
}
export const DECISION_ROW = contractSchema<DecisionRow>()(z.strictObject(rowFields))
export const DECISIONS = contractSchema<Decisions>()(z.strictObject({ decisions: z.array(DECISION_ROW), more: z.boolean() }))

const values = z.record(text, z.unknown())
const path = z.array(count)
const group = contractSchema<JudgedGroup>()(z.strictObject({ path, group: z.enum(['ALL', 'ANY', 'NOT']), result: conditionResult }))
const condition = contractSchema<JudgedCondition>()(z.strictObject({
  values, path, on: text, frame, type: text, result: conditionResult, reason: word,
}))
const node = contractSchema<JudgedNode>()(z.union([group, condition]))
const gate = contractSchema<JudgedGate>()(z.strictObject({ gate: gateName, verdict: z.enum(['PASS', 'FAIL', 'SKIP']), values, conditions: z.array(node) }))
const stage = contractSchema<TracedStage>()(z.strictObject({
  stage: z.enum([
    'feed_rx', 'book_published', 'indicators', 'rules', 'vog', 'proposed', 'sized', 'approved', 'order_built',
    'journal_committed', 'socket_written', 'venue_ack', 'first_fill', 'protect_written', 'protect_ack',
  ]),
  took_us: count.nullable(),
}))
const detail = contractSchema<DecisionDetail>()(z.strictObject({
  ...rowFields, signal: z.array(node), gates: z.array(gate), market: market.nullable(), trace: z.array(stage),
}))

/** The most one question may ask for (19 §4). */
const MOST = 200

export interface DecisionLogEngine {
  readonly scanners: () => Promise<Answer<Scanners>>
  readonly tape: () => Promise<Answer<SignalTape>>
  readonly decisions: (instrument: string) => Promise<Answer<Decisions>>
  readonly decision: (id: string) => Promise<Answer<DecisionDetail>>
}

/** The engine's scanners and decisions, or null in a browser, where there is no engine. */
export function decisionLogEngine(inside: () => boolean = insideApp, transport?: Transport): DecisionLogEngine | null {
  if (!inside()) return null
  const bridge = createBridge(transport)
  return {
    scanners: () => bridge.query('scanners.list', {}, SCANNERS),
    tape: () => bridge.query('signals.tape', { limit: MOST }, tape),
    decisions: (instrument) => bridge.query('decisions.list', { instrument, outcome: null, before: null, limit: MOST }, DECISIONS),
    decision: (id) => bridge.query('decisions.get', { decision_id: id }, detail),
  }
}
