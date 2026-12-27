// What the Rust engine answers about single-leg trades (19 §4), inside the app only. Answers are
// passed on as the engine sent them.
import { z } from 'zod'
import type { Mode, OptionContract, SystemStatus, Trade, Trades, TradesRequest } from '@/contract/types'
import { contractSchema, createBridge, insideApp, type Answer, type Transport } from './bridge'
import { STATUS } from './owner'
import { AMOUNT } from './statistics'

const text = z.string()
const word = text.nullable()
const count = z.number().int().nonnegative()
const book = z.enum(['LIVE', 'PAPER', 'DRY'])
const definition = z.strictObject({ id: text, version: count, name: text }).nullable()

export const CONTRACT = contractSchema<OptionContract>()(z.strictObject({ contract_id: text, instrument: text, expiry: text, strike: text, side: z.enum(['CALL', 'PUT']) }))

const fields = {
  trade_id: text,
  route: z.union([
    z.strictObject({ manual_route: z.literal('ACCOUNT'), destination: text, real_money: z.boolean() }),
    z.strictObject({ manual_route: z.literal('SIM') }),
  ]),
  book, origin: z.enum(['STRATEGY', 'MANUAL', 'EXTERNAL']), strategy: definition, scanner: definition, decision_id: word,
  continues: word, config_version: count, vix_at_entry: word, reconciling: z.boolean(), opened: word, closed: word, qty: text,
  entry_px: word, exit_px: word,
  exit_reason: z.enum([
    'FILL_PROTECTION', 'SHIELD_REPRICE', 'SOFT_STOP', 'TIME_STOP_PROFIT_LOCK', 'EXTENSION_LOSS', 'HARD_STOP', 'MAX_HOLD',
    'STALE_SELL_RESCUE', 'LIQUIDATION_WINDOW', 'OWNER_MODIFY', 'OWNER_FLATTEN', 'OWNER_LIMIT_EXIT',
  ]).nullable(),
  hold_s: count.nullable(), signal_to_fill_ms: z.number().nullable(), net: AMOUNT.nullable(), return_on_premium_pct: word,
  receipt: z.strictObject({ receipt_id: text, status: z.enum(['PROVISIONAL', 'FINAL', 'REVISED', 'VOID']) }).nullable(),
  contract: CONTRACT.nullable(),
  other_contract: word,
}
const state = <S extends Trade['state']>(name: S) => z.strictObject({ ...fields, state: z.literal(name) })
export const TRADE = contractSchema<Trade>()(z.discriminatedUnion('state', [
  state('PLANNED'), state('ENTRY_WORKING'), state('OPEN'), state('EXITING'), state('FLAT_ENTRY_WORKING'),
  state('FLAT_PENDING_FINAL'), state('EXPIRY_PENDING_SETTLEMENT'), state('CLOSED_FINAL'),
  z.strictObject({
    ...fields, state: z.literal('ABANDONED'), not_sent: z.strictObject({ reason_code: text, message: text }).nullable(),
  }),
]))
export const TRADES = contractSchema<Trades>()(z.strictObject({ trades: z.array(TRADE), more: z.boolean() }))
const perEnvironment = <T extends z.ZodType>(of: T) => z.strictObject({ paper: of, live: of })
const mode = contractSchema<Mode>()(z.strictObject({
  environment: z.enum(['paper', 'live']), dry_run: perEnvironment(z.boolean()),
  manual_route: perEnvironment(z.enum(['ACCOUNT', 'SIM'])), kill_switch: z.boolean(), automated_book: book,
}))

export interface TradesEngine {
  readonly list: (asked: TradesRequest) => Promise<Answer<Trades>>
  readonly get: (tradeId: string) => Promise<Answer<Trade>>
  /** The environment in force, which says which book the figures of a page count. */
  readonly mode: () => Promise<Answer<Mode>>
  /** For the engine's own day: a played day is not the computer's. */
  readonly status: () => Promise<Answer<SystemStatus>>
}

/** The engine's trades, or null in a browser, where there is no engine. */
export function tradesEngine(inside: () => boolean = insideApp, transport?: Transport): TradesEngine | null {
  if (!inside()) return null
  const bridge = createBridge(transport)
  return {
    list: (asked) => bridge.query('trades.list', asked, TRADES),
    get: (tradeId) => bridge.query('trades.get', { trade_id: tradeId }, TRADE),
    mode: () => bridge.query('mode.get', {}, mode),
    status: () => bridge.query('system.status', {}, STATUS),
  }
}
