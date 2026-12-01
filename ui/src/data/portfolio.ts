// The Portfolio page: broker accounts, closed trades, the growth curve and the statistics. One
// schema, one fetch. A value the engine does not know is null, shown as "—" and never as zero.
import { z } from 'zod'
import { getJson } from './http'
const account = z.object({
  venue: z.string(),
  label: z.string(),
  state: z.string(),
  linked: z.boolean(),
  environment: z.string(),
  currency: z.string().length(3),
  account: z.string().nullable(),
  net_liq: z.number().nullable(),
  cash: z.number().nullable(),
  buying_power: z.number().nullable(),
  today_pnl: z.number().nullable(),
  all_time_pnl: z.number().nullable(),
  positions: z.number().nullable(),
  day_trades: z.object({ left: z.number(), limit: z.number().nullable() }).nullable(),
})
const trade = z.object({
  trade_id: z.string(),
  contract: z.string(),
  strategy: z.string(),
  direction: z.string(),
  qty: z.number(),
  entry_price: z.number().nullable(),
  exit_price: z.number().nullable(),
  pnl: z.number(),
  return_pct: z.number().nullable(),
  entered_at: z.string(),
  closed_at: z.string(),
  hold_seconds: z.number().nullable(),
  venue: z.string(),
  exit_reason: z.string().nullable(),
  receipt_status: z.string(),
  book: z.string(),
  currency: z.string().length(3).nullable(),
})
const portfolio = z.object({
  generated_at: z.string(),
  system: z.object({ running: z.boolean(), broker_connected: z.boolean(), environment: z.string(), dry_run: z.boolean() }),
  accounts: z.array(account),
  trades: z.array(trade),
  growth: z.object({ seed: z.number(), currency: z.string().length(3), points: z.array(z.object({ ts: z.string(), value: z.number() })) }),
  spreads: z.object({ open: z.number(), closed: z.number(), net_pnl: z.number() }),
  /** What the owner set as the most to lose in a day, from the configuration. Zero means no limit is set. */
  risk: z.object({ daily_loss_limit: z.number() }),
  stats: z.object({
    trades: z.number(), wins: z.number(), losses: z.number(), flat: z.number(),
    win_rate: z.number().nullable(), profit_factor: z.number().nullable(), avg_win: z.number().nullable(), avg_loss: z.number().nullable(), total_pnl: z.number(),
  }),
})
export type PortfolioAccount = z.infer<typeof account>
export type PortfolioTrade = z.infer<typeof trade>
export type Portfolio = z.infer<typeof portfolio>
export const fetchPortfolio = () => getJson('/api/portfolio', portfolio)
