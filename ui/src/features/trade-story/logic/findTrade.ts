import type { TradeRow } from '@/data/trades'
/** Finds a trade by the text a person types: the id, with or without a leading "#", in any case. */
export function findTrade(trades: readonly TradeRow[], text: string): TradeRow | null {
  const wanted = text.trim().replace(/^#/, '').toLowerCase()
  if (!wanted) return null
  return trades.find((t) => t.trade_id.toLowerCase() === wanted)
    ?? trades.find((t) => t.session_trade_num != null && String(t.session_trade_num) === wanted)
    ?? null
}
