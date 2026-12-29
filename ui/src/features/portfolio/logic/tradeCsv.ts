import type { Trade } from '@/contract/types'
import { toCsv } from '@/shared/csv'
import { contractText } from '@/shared/figures'
import { brokerText } from './tradeWords'

const HEADER = ['trade_id', 'contract', 'strategy', 'direction', 'qty', 'entry_price', 'exit_price', 'net', 'currency', 'return_on_premium', 'entered_at', 'closed_at', 'hold_seconds', 'broker', 'exit_reason', 'receipt_status', 'book'] as const

/** Every closed trade, one row each, its figures and times as the engine wrote them: the return is a share of one. */
export const tradesCsv = (trades: readonly Trade[]): string =>
  toCsv(HEADER, trades.map((t) => [
    t.trade_id, contractText(t), t.strategy?.name ?? null, t.contract?.side ?? null, t.qty, t.entry_px, t.exit_px,
    t.net?.amount ?? null, t.net?.currency ?? null, t.return_on_premium_pct, t.opened, t.closed, t.hold_s,
    brokerText(t), t.exit_reason, t.receipt?.status ?? null, t.book,
  ]))
