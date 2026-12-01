// The Analytics page: closed single-leg trades of a range and a book, and the statistics worked out from them. One schema,
// one fetch. A figure the engine cannot work out (no trades, no losses) is null, shown as "—" and never as zero.
import { z } from 'zod'
import { getJson } from './http'
const money = z.number().nullable()
const rate = z.number().nullable()
const quality = z.object({ trades: z.number(), win_rate: rate, expectancy: money })
const mix = z.array(z.object({ name: z.string(), count: z.number(), share: z.number(), avg_net: money }))
const analytics = z.object({
  generated_at: z.string(), environment: z.string(), range: z.enum(['today', '7d', '30d', 'all']), book: z.enum(['PAPER', 'LIVE', 'DRY']),
  currency: z.string().length(3), other_currency_trades: z.number(), excluded_pending: z.number(),
  summary: z.object({
    trades: z.number(), wins: z.number(), losses: z.number(), flat: z.number(), win_rate: rate, profit_factor: rate, net: z.number(), avg_win: money, avg_loss: money, expectancy: money,
    best: money, worst: money, avg_hold_s: z.number().nullable(), max_win_streak: z.number(), max_loss_streak: z.number(), max_drawdown: z.number(), from_peak: z.number(), risk_reward: rate,
  }),
  equity: z.array(z.object({ ts: z.string(), value: z.number() })),
  strategies: z.array(quality.extend({ strategy: z.string(), avg_win: money, avg_loss: money, last20_expectancy: money, profit_factor: rate, net: z.number() })),
  results: mix, exits: mix, directions: mix,
  windows: z.array(z.object({ zone: z.string(), rows: z.array(quality.extend({ bucket: z.string() })) })),
  vix: z.object({ buckets: z.array(quality.extend({ bucket: z.string() })), without_reading: z.number() }),
  blocked: z.object({ total: z.number(), reasons: z.array(z.object({ reason_code: z.string(), reason_text: z.string().nullable(), count: z.number(), share: z.number() })) }),
  execution: z.object({
    brokers: z.array(z.object({ venue: z.string(), trades: z.number(), measured: z.number(), avg_slippage_ticks: z.number().nullable() })),
    protection: z.object({ measured: z.number(), p50_ms: z.number().nullable(), p99_ms: z.number().nullable() }),
  }),
  journey: z.object({
    plan: z.string(), stage: z.number(), phase: z.string(), currency: z.string().length(3), book: z.number(), seed: z.number(), return_pct: z.number().nullable(),
    week_pnl: z.number(), week_target: z.number(), week_pct: z.number(), next_target: z.object({ label: z.string(), value: z.number() }), progress_pct: z.number(),
    marks: z.array(z.object({ label: z.string(), value: z.number() })), capital: z.number(),
  }),
})
export type Analytics = z.infer<typeof analytics>
export type AnalyticsRange = Analytics['range']
export type AnalyticsBook = Analytics['book']
export const fetchAnalytics = (range: AnalyticsRange, book: AnalyticsBook) => getJson(`/api/analytics?range=${range}&book=${book}`, analytics)
