// What the engine says about the accounts, their trade results and every closed trade (19 §4), inside
// the app only. Answers are passed on as the engine sent them.
import { z } from 'zod'
import type { Growth, Portfolio, Trade, TradesRequest, Venues } from '@/contract/types'
import { contractSchema, createBridge, insideApp, type Answer, type Transport } from './bridge'
import { AMOUNT } from './statistics'
import { TRADES } from './trades'

const text = z.string()
const word = text.nullable()
const count = z.number().int().nonnegative()
const venue = z.enum(['ibkr', 'tastytrade', 'sim'])

const balance = z.strictObject({
  net_liquidation: AMOUNT, buying_power: AMOUNT, cash: AMOUNT.nullable(), day_trades_left: count.nullable(), at: word,
})
const accountCard = z.strictObject({ account: text, balance: balance.nullable(), positions: count, today_pnl: AMOUNT.nullable() })
const portfolio = contractSchema<Portfolio>()(z.strictObject({ cards: z.array(z.strictObject({ venue, account: accountCard.nullable() })) }))
const point = z.strictObject({ trade_id: text, closed_ts_ns: z.number(), closed: text, total: text })
const growth = contractSchema<Growth>()(z.strictObject({
  curves: z.array(z.strictObject({ account: text, currency: text, points: z.array(point) })),
}))
const venues = contractSchema<Venues>()(z.strictObject({
  venues: z.array(z.strictObject({
    id: venue,
    state: z.enum(['DISCONNECTED', 'CONNECTING', 'AUTHENTICATED', 'SYNCING', 'PROTECTION_SWEEP', 'READY', 'DEGRADED', 'DOWN']).nullable(),
    accounts: z.array(z.strictObject({ account: text, shown: text })),
  })),
}))

const EVERY: TradesRequest = { day: null, book: null, side: null, strategy: null, scanner: null, result: null, before: null }

export interface PortfolioEngine {
  readonly summary: () => Promise<Answer<Portfolio>>
  readonly growth: () => Promise<Answer<Growth>>
  readonly venues: () => Promise<Answer<Venues>>
  /** Every trade that is flat, its receipt final or not, the newest first, over as many pages as the engine has. */
  readonly closed: () => Promise<Answer<readonly Trade[]>>
}

/** The engine's side of the Portfolio page, or null in a browser, where there is no engine. */
export function portfolioEngine(inside: () => boolean = insideApp, transport?: Transport): PortfolioEngine | null {
  if (!inside()) return null
  const bridge = createBridge(transport)
  const closed = async (): Promise<Answer<readonly Trade[]>> => {
    const all: Trade[] = []
    let before: string | null = null
    for (;;) {
      const page: Answer<{ trades: Trade[]; more: boolean }> = await bridge.query('trades.list', { ...EVERY, before }, TRADES)
      if (page.kind !== 'answer') return page
      all.push(...page.data.trades)
      const last: Trade | undefined = page.data.trades[page.data.trades.length - 1]
      // A page without a last trade has nothing older to ask for.
      if (!page.data.more || last === undefined) break
      before = last.trade_id
    }
    // By state: `closed` is set only when the receipt is final (08 §Trade).
    return { kind: 'answer', data: all.filter((t) => t.state === 'FLAT_PENDING_FINAL' || t.state === 'CLOSED_FINAL') }
  }
  return {
    summary: () => bridge.query('portfolio.summary', {}, portfolio),
    growth: () => bridge.query('portfolio.growth', {}, growth),
    venues: () => bridge.query('venues.list', {}, venues),
    closed,
  }
}
