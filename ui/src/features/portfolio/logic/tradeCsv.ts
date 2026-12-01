import type { PortfolioTrade } from '@/data/portfolio'
import { toCsv } from '@/shared/csv'
const HEADER = ['trade_id', 'contract', 'strategy', 'direction', 'qty', 'entry_price', 'exit_price', 'pnl', 'currency', 'return_pct', 'entered_at', 'closed_at', 'hold_seconds', 'broker', 'exit_reason', 'receipt_status', 'book'] as const
/** Every closed trade, one row each, times as ISO instants (UTC) so the file reads the same anywhere. */
export const tradesCsv = (trades: readonly PortfolioTrade[]): string =>
  toCsv(HEADER, trades.map((t) => [t.trade_id, t.contract, t.strategy, t.direction, t.qty, t.entry_price, t.exit_price, t.pnl, t.currency, t.return_pct === null ? null : Number(t.return_pct.toFixed(2)), t.entered_at, t.closed_at, t.hold_seconds, t.venue, t.exit_reason, t.receipt_status, t.book]))
