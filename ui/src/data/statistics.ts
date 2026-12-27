// The one set of trade statistics (19 §4, `stats.single`), inside the app only. The engine works out
// every figure; a page shows them.
import { z } from 'zod'
import type {
  Amount, BlockedSignals, DefinitionStats, EntryTimes, ExecutionQuality, GrowthPoint, Statistics,
  StatsRequest, StatsSummary, TradeShare, VixStats,
} from '@/contract/types'
import { contractSchema, createBridge, insideApp, type Answer, type Transport } from './bridge'

const text = z.string()
const word = text.nullable()
const count = z.number().int().nonnegative()
export const AMOUNT = contractSchema<Amount>()(z.strictObject({ amount: text, currency: text }))

const definition = z.strictObject({ id: text, version: count, name: text }).nullable()
const figures = { trades: count, win_pct: text, expectancy: AMOUNT }
const averages = { avg_win: AMOUNT.nullable(), avg_loss: AMOUNT.nullable(), profit_factor: word, risk_reward: word }
const summary = contractSchema<StatsSummary>()(z.strictObject({
  ...figures, ...averages, wins: count, losses: count, flat: count, net: AMOUNT, best: AMOUNT, worst: AMOUNT,
  avg_hold_s: count, win_streak: count, loss_streak: count, max_drawdown: AMOUNT, from_peak: AMOUNT,
}))
const point = contractSchema<GrowthPoint>()(z.strictObject({ trade_id: text, closed_ts_ns: z.number(), closed: text, total: text }))
const group = contractSchema<DefinitionStats>()(z.strictObject({ ...figures, ...averages, definition, net: AMOUNT, last_20_expectancy: AMOUNT }))
const share = <T extends z.ZodType>(of: T) => z.strictObject({ of, trades: count, share_pct: text, avg_net: AMOUNT })
const results: z.ZodType<TradeShare<NonNullable<Statistics['results'][number]['of']>>[]> = z.array(share(z.enum(['WIN', 'LOSS', 'FLAT'])))
const exits: z.ZodType<Statistics['exits']> = z.array(share(z.enum([
  'FILL_PROTECTION', 'SHIELD_REPRICE', 'SOFT_STOP', 'TIME_STOP_PROFIT_LOCK', 'EXTENSION_LOSS', 'HARD_STOP', 'MAX_HOLD',
  'STALE_SELL_RESCUE', 'LIQUIDATION_WINDOW', 'OWNER_MODIFY', 'OWNER_FLATTEN', 'OWNER_LIMIT_EXIT',
]).nullable()))
const sides: z.ZodType<Statistics['sides']> = z.array(share(z.enum(['CALL', 'PUT'])))
const times = contractSchema<EntryTimes>()(z.strictObject({
  time_zone: text, half_hours: z.array(z.strictObject({ from: text, ...figures })),
}))
const vix = contractSchema<VixStats>()(z.strictObject({
  buckets: z.array(z.strictObject({ bucket: z.enum(['under_15', '15_to_20', '20_to_25', 'from_25']), figures: z.strictObject(figures).nullable() })),
  without_reading: count,
}))
const blocked = contractSchema<BlockedSignals>()(z.strictObject({
  total: count, reasons: z.array(z.strictObject({ reason: z.strictObject({ reason_code: text, message: text }), signals: count, share_pct: text })),
}))
const execution = contractSchema<ExecutionQuality>()(z.strictObject({
  brokers: z.array(z.strictObject({
    venue: z.enum(['ibkr', 'tastytrade', 'sim']), trades: count, slippage: z.strictObject({ entries: count, avg_ticks: text }).nullable(),
  })),
  fill_to_protection: z.strictObject({ trades: count, p50_ms: z.number(), p99_ms: z.number() }).nullable(),
}))
const statistics = contractSchema<Statistics>()(z.strictObject({
  provisional: count, other_currency: count, summary: summary.nullable(), curve: z.array(point), strategies: z.array(group),
  scanners: z.array(group), results, exits, sides, entry_times: z.array(times), vix, blocked, execution,
}))

export interface StatisticsEngine {
  /** The closed trades of one book, of so many days up to today, or of all of them. */
  readonly single: (request: StatsRequest) => Promise<Answer<Statistics>>
}

/** The engine's statistics, or null in a browser, where there is no engine. */
export function statisticsEngine(inside: () => boolean = insideApp, transport?: Transport): StatisticsEngine | null {
  if (!inside()) return null
  const bridge = createBridge(transport)
  return { single: (request) => bridge.query('stats.single', request, statistics) }
}
