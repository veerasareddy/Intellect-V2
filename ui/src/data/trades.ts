// Trades for the Trade Story page: the trade list and the active-trade view. One schema per
// endpoint, validated at this boundary. A value the backend may leave out is optional, so a missing
// number is "unknown" on screen and never a silent zero.
import { z } from 'zod'
import { getJson } from './http'
const nullableNum = z.number().nullish()
const tradeRow = z.object({
  trade_id: z.string(),
  source: z.string().optional(),
  direction: z.string(),
  underlying_symbol: z.string(),
  strategy_name: z.string().nullish(),
  scanner_name: z.string().nullish(),
  environment: z.string().optional(),
  session_date: z.string(),
  current_stage: z.string(),
  created_at: z.string(),
  updated_at: z.string().nullish(),
  contract_symbol: z.string().nullish(),
  strike: nullableNum,
  right: z.string().nullish(),
  quantity: nullableNum,
  entry_price: nullableNum,
  exit_price: nullableNum,
  realized_pnl: nullableNum,
  realized_pnl_pct: nullableNum,
  is_terminal: z.boolean().optional(),
  is_active_position: z.boolean().optional(),
  signal_to_fill_ms: nullableNum,
  session_trade_num: nullableNum,
})
const tradeList = z.object({ trades: z.array(tradeRow), total: z.number() })
export type TradeRow = z.infer<typeof tradeRow>
export const fetchTrades = (limit = 100) => getJson(`/api/trades?limit=${String(limit)}`, tradeList)
