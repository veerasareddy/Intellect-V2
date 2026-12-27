// What the engine names, in the words of the page. One table for every part of the page, so a thing
// reads the same in the story and in the drawer. A name that is not here is shown in plain letters.
import type { TracedStage } from '@/contract/types'
import { plainWord } from '@/shared/decimal'

/** Names of facts, of values at a gate and of settings. */
const LABELS: Readonly<Record<string, string>> = {
  // facts of an event
  avg_cost: 'Average cost', limit_px: 'Limit price', px: 'Price', target_px: 'Target price', judged_at: 'Price judged at',
  open_qty: 'Open quantity', qty: 'Quantity', required: 'Contracts to protect', working: 'Contracts protected', config_version: 'Configuration version',
  target_pct: 'Target', exchange_fee: 'Exchange fee', reservation: 'Reserved', worst_case: 'Worst case', cause: 'Cause', waits_for: 'Waits for',
  change_refused: 'Change refused', change_unsettled: 'Change not settled', not_sent: 'Not sent', reason: 'Why', policy: 'Managed by',
  broker_qty: 'Quantity at the broker', ledger_qty: 'Quantity in the books', allocated_qty: 'Allocated quantity', venue_text: 'The broker said',
  venue_code: 'Code of the broker', status: 'Receipt status',
  // conditions of a rule
  ema_cross: 'EMA cross', ema_relation: 'EMA relation', ha_candles: 'Heikin-Ashi candles', moxy_accel: 'Moxy acceleration', moxy_momentum: 'Moxy momentum',
  // values at a gate
  buying_power_needed: 'Buying power needed', committed_over_capital: 'Committed over capital', committed_risk_needed: 'Committed risk needed',
  committed_risk_room: 'Room for committed risk', position_cost: 'Position cost', position_cost_allowed: 'Largest position cost',
  risk_needed: 'Risk needed', fast: 'Fast average', slow: 'Slow average', fast_1_back: 'Fast average one bar back', slow_1_back: 'Slow average one bar back',
  close_1_back: 'Close one bar back', open_1_back: 'Open one bar back', histogram_1_back: 'Histogram one bar back',
  live_approved: 'Approved for live', plan_epoch: 'Plan version', limit: 'Limit price', entry_limit: 'Entry limit price',
  entry_limit_distance: 'Distance to the entry limit', nbbo_middle: 'Middle of bid and ask', contract_qty: 'Contracts', contract_qty_limit: 'Most contracts allowed',
  daily_loss_account: "Today's loss of the account", daily_loss_account_limit: "Largest day's loss of the account", daily_loss_owner: "Today's loss",
  daily_loss_owner_limit: "Largest day's loss", entries: 'New entries', open_positions: 'Open positions', open_positions_limit: 'Most open positions',
  orders_per_second: 'Orders this second', orders_per_second_limit: 'Most orders a second', strategy_trades: 'Trades of this strategy',
  strategy_trades_limit: 'Most trades of this strategy', bar_close: 'Bar closed', session_date: 'Session date', window: 'Trade window',
  windows: 'Trade windows', cooldown_minutes: 'Cooldown', last_trade: 'Last trade', loss_per_unit: 'Possible loss per contract',
  qty_risk: 'Contracts the risk budget allows', risk_fraction: 'Share of capital at risk', asked: 'Asked price', greeks_age_ms: 'Age of the Greeks',
  target_delta: 'Target delta', bypass: 'Bypassed', data_rule: 'Data rule that stopped it', preset: 'Rule preset', fresh_bars: 'Fresh bars', last_bar_age_ms: 'Age of the last bar',
  last_no_go: 'Last no-go', max_last_bar_age_min: 'Last bar may be at most this old', min_bars: 'Fewest bars needed', no_go_cooldown_s: 'Wait after a no-go',
  session_bars: 'Bars of this session', venue: 'Broker',
  // settings of a strategy
  entry_discount_pct: 'Entry discount', entry_price_basis: 'Entry price from', hold_to_cash_settlement: 'Held to cash settlement',
  max_concurrent: 'Most trades at once', order_timeout_s: 'Order waits at most', per_trade_risk_pct: 'Risk per trade', strike_from_signal: 'Strike from the signal',
  time_zone: 'Time zone', trade_windows: 'Trade windows', wealth_plan: 'Wealth plan', 'vog bypass': 'VOG bypassed', 'vog fresh_bars': 'VOG fresh bars',
  'vog max_last_bar_age_min': 'VOG last bar at most this old', 'vog min_bars': 'VOG fewest bars needed', 'vog no_go_cooldown_s': 'VOG wait after a no-go',
}

const capital = (words: string): string => words.replace(/^\w/, (c) => c.toUpperCase())
export const label = (name: string): string => LABELS[name] ?? capital(plainWord(name))

/** Codes whose plain letters would not say what is meant. */
const CODES: Readonly<Record<string, string>> = {
  ACKED: 'Acknowledged', DRY: 'Dry run', NO_GO: 'No go', INSUFFICIENT_DATA: 'Not enough data', OBLIGATED: 'Protection owed',
  PLACING: 'Being placed', FLAT_PENDING_FINAL: 'Closing', FLAT_ENTRY_WORKING: 'Flat, entry working', EXPIRY_PENDING_SETTLEMENT: 'Awaiting settlement',
  CLOSED_FINAL: 'Closed', VOG: 'VOG', VIX: 'VIX', SPX: 'SPX', SPY: 'SPY', QQQ: 'QQQ',
}
/** A code of the engine reads as words; a name or a text stays as it is. */
export const spoken = (value: string): string => CODES[value] ?? (/^[A-Z][A-Z0-9_]+$/.test(value) ? capital(plainWord(value)) : value)

const VENUES: Readonly<Record<string, string>> = { sim: 'Simulator', ibkr: 'IBKR', tastytrade: 'tastytrade' }
export const venueName = (venue: string): string => VENUES[venue] ?? venue

/** An account is its venue, environment and number (05); the number comes masked. */
export function accountWords(account: string): string {
  const [venue, environment, number] = account.split(':')
  if (venue === undefined || environment === undefined || number === undefined) return account
  return `${venueName(venue)}, ${environment} account ${number}`
}

export const STAGES: Readonly<Record<TracedStage['stage'], string>> = {
  feed_rx: 'Price received', book_published: 'Price published', indicators: 'Indicators', rules: 'Rules', vog: 'VOG', proposed: 'Proposed',
  sized: 'Sized', approved: 'Approved', order_built: 'Order built', journal_committed: 'Recorded', socket_written: 'Sent to the broker',
  venue_ack: 'Broker acknowledged', first_fill: 'First fill', protect_written: 'Protection sent', protect_ack: 'Protection acknowledged',
}
