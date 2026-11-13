// Plain-English names and one-line help for config fields. The manifest stays the single source of
// truth for ids, types, bounds and activation; this file only says what each setting means to a trader.
// Phase 2 moves label/help into the manifest columns so engine docs and UI share them.
import type { ManifestField } from '../../mock/engine/config'

export interface FieldText { label: string; help: string }

const T: Record<string, FieldText> = {
  // shields
  hard_stop_pct: { label: 'Hard stop', help: 'Exit at market when the option is down this much from entry. Always armed.' },
  time_stop_minutes: { label: 'Time stop after', help: 'Minutes after entry when the shield checks whether the trade is working.' },
  time_stop_trail_pct: { label: 'Time-stop trail (green)', help: 'If green at the time stop, lock profit and trail by this much.' },
  time_stop_negative_trail_pct: { label: 'Time-stop trail (red)', help: 'If red at the time stop, tighten the exit by this much.' },
  time_stop_extension_minutes: { label: 'Extension', help: 'Extra minutes given before the time-stop decision is final.' },
  extension_loss_enabled: { label: 'Exit on loss during extension', help: 'Close early if the loss grows during the extension.' },
  extension_loss_pct: { label: 'Extension loss limit', help: 'Loss that ends the extension early.' },
  soft_stop_enabled: { label: 'Soft stop', help: 'Lower the target sell when the trade turns red, instead of exiting at market.' },
  soft_stop_pct: { label: 'Soft stop at loss', help: 'Loss that triggers the soft stop.' },
  soft_stop_modify_pct: { label: 'Soft stop new target', help: 'Where the target sell moves to when the soft stop triggers.' },
  max_hold_minutes: { label: 'Maximum hold', help: 'Close the trade after this many minutes, whatever the P&L.' },
  max_hold_action: { label: 'At maximum hold', help: 'How to exit when the maximum hold time is reached.' },
  max_hold_custom_pct: { label: 'Custom exit level', help: 'Exit level used when the action is “custom”.' },
  stale_sell_enabled: { label: 'Re-price stale sells', help: 'Move a protective sell that has drifted far from the bid.' },
  stale_sell_gap_pct: { label: 'Stale when away by', help: 'Distance from the bid that counts as stale.' },
  fresh_bid_max_age_s: { label: 'Fresh bid age', help: 'Stops use the live bid only if it is newer than this.' },
  ticks_below_bid: { label: 'Exit ladder start', help: 'Stop exits start this many ticks below the bid.' },
  rung_interval_ms: { label: 'Ladder step every', help: 'Milliseconds between exit-ladder re-prices.' },
  reprices: { label: 'Ladder re-prices', help: 'Re-prices before switching to a market order.' },
  // strategies
  enabled: { label: 'Enabled', help: 'Turn this on or off.' },
  target_delta: { label: 'Strike delta', help: 'Pick the strike whose delta is closest to this.' },
  shield: { label: 'Shield', help: 'Rapid for fast scalps, Day for longer holds.' },
  target_pct: { label: 'Profit target', help: 'Target sell placed this far above the fill price.' },
  wealth_plan: { label: 'Wealth plan', help: 'Plan that sizes these trades and receives their P&L.' },
  cooldown_minutes: { label: 'Cooldown', help: 'Wait this long after a trade before the lane can enter again.' },
  scanner_patterns: { label: 'Scanners', help: 'Which scanners feed this lane.' },
  direction: { label: 'Direction', help: 'Calls, puts or both.' },
  veera_rules: { label: 'Veera Rules', help: 'Confirmation rules a signal must pass.' },
  strike_from_signal: { label: 'Use the signal’s strike', help: 'Trade the strike the scanner found instead of picking by delta.' },
  trade_windows: { label: 'Trade windows', help: 'Times of day this lane may enter (ET).' },
  max_concurrent: { label: 'Max open trades', help: 'Open trades this lane may hold at once.' },
  execution_venue: { label: 'Broker', help: 'Broker that receives the orders.' },
  after_hours_es_only: { label: 'After hours: ES only', help: 'Outside regular hours, trade ES options only.' },
  entry_discount_pct: { label: 'Entry below bid', help: 'Place the entry limit this far below the bid.' },
  order_timeout_s: { label: 'Entry timeout', help: 'Cancel an unfilled entry after this long.' },
  'vog.enabled': { label: 'Option chart check (VOG)', help: 'Re-check the chosen option’s own chart before buying.' },
  'vog.bypass': { label: 'Skip VOG', help: 'Bypass the option chart check (not recommended).' },
  'vog.min_bars': { label: 'VOG minimum bars', help: 'Bars needed on the option chart; fewer always rejects.' },
  'vog.no_go_cooldown_s': { label: 'VOG reject cooldown', help: 'After a NO-GO, wait this long before the same strike can try again.' },
  // option strike scanners
  instrument: { label: 'Instrument', help: 'Underlying this scanner watches.' },
  price_min: { label: 'Option price from', help: 'Lowest option price the scanner considers.' },
  price_max: { label: 'Option price to', help: 'Highest option price the scanner considers.' },
  timeframe_s: { label: 'Bar size', help: 'Bar length the scanner evaluates.' },
  trigger_mode: { label: 'Trigger', help: 'What fires a signal.' },
  ema_fast: { label: 'Fast EMA', help: 'Fast EMA length for the cross.' },
  ema_slow: { label: 'Slow EMA', help: 'Slow EMA length for the cross.' },
  cooldown_seconds: { label: 'Cooldown', help: 'Seconds between signals from this scanner.' },
  required_history_bars: { label: 'History needed', help: 'Bars a strike needs before it is scanned.' },
  // scanners
  symbol: { label: 'Instrument', help: 'Underlying this scanner watches.' },
  timeframe: { label: 'Bar size', help: 'Bar length the scanner evaluates.' },
  rules: { label: 'Rules', help: 'Conditions that must all be true.' },
  logic: { label: 'Combine rules with', help: 'All rules (AND) or any rule (OR).' },
  // spreads
  'structure.enabled': { label: 'Allowed', help: 'Allow this structure in the Spread Manager.' },
  default_delta: { label: 'Default short delta', help: 'Short-strike delta preselected in the ticket.' },
  default_width: { label: 'Default width', help: 'Strike width preselected in the ticket.' },
  take_profit_pct: { label: 'Take profit at', help: 'Close when this share of the maximum profit is captured.' },
  stop_loss_pct: { label: 'Stop loss at', help: 'Close when the loss reaches this share of the credit.' },
  eod_close_et: { label: 'Close all spreads at', help: 'Time (ET) every open spread is closed on expiry day.' },
  gamma_shield_minutes: { label: 'Gamma shield', help: 'In the last minutes, close spreads near the short strike.' },
  breach_warn_strikes: { label: 'Breach warning', help: 'Warn when spot is this many strikes from a short strike.' },
  breach_auto_close: { label: 'Close on breach', help: 'Close automatically when spot crosses a short strike.' },
  'auto_lane.enabled': { label: 'Automated spread lane', help: 'Let the engine open spreads on its own.' },
  'auto_lane.wealth_plan': { label: 'Automated lane wealth plan', help: 'Plan that sizes automated spreads and receives their P&L.' },
  'auto_lane.vix_pause_above': { label: 'Pause when VIX above', help: 'No automated spreads while VIX is above this.' },
  price_mode: { label: 'Order price', help: 'Natural, mid or aggressive combo pricing.' },
  fill_timeout_s: { label: 'Re-price after', help: 'Seconds before an unfilled combo is re-priced.' },
  reprice_attempts: { label: 'Re-price attempts', help: 'Tries before an unfilled combo is cancelled.' },
  close_price_tolerance_ticks: { label: 'Close price tolerance', help: 'Ticks allowed above the width before a close price is refused.' },
  // wealth
  active_plan: { label: 'Active plan', help: 'Plan used by lanes that do not name one.' },
  allocation_pct: { label: 'Capital per trade', help: 'Share of sizing capital used by one trade.' },
  rounding_mode: { label: 'Round quantity', help: 'Round contracts up, down or to nearest.' },
  max_contracts_cap: { label: 'Max contracts', help: '0 means no cap; the wealth plan decides.' },
  seed_floor_enabled: { label: 'Keep the week-1 seed', help: 'Sizing never drops below the plan’s starting capital.' },
  weekly_roll_day: { label: 'Week rolls on', help: 'Day the plan advances to the next week.' },
  // risk
  max_daily_loss_owner: { label: 'Daily loss limit', help: 'Stop new entries for the day after losing this much.' },
  max_daily_loss_account: { label: 'Daily loss limit per account', help: '0 means use the overall limit.' },
  max_open_positions: { label: 'Max open positions', help: 'New entries wait when this many are open.' },
  max_qty_per_contract: { label: 'Max contracts per order', help: 'Refuse any order larger than this.' },
  max_orders_per_second: { label: 'Max orders per second', help: 'Protects against runaway order loops.' },
  fat_finger_pct: { label: 'Price sanity band', help: 'Refuse a limit this far from the mid price.' },
  // brokers
  environment: { label: 'Account type', help: 'Paper or live account at this broker.' },
  data_venue: { label: 'Market data from', help: 'Broker that supplies quotes for this instrument.' },
  ack_timeout_ms: { label: 'Order ack timeout', help: 'Milliseconds to wait for the broker to accept an order.' },
  reconcile_interval_s: { label: 'Reconcile every', help: 'How often positions are compared with the broker.' },
  // instruments
  tradeable: { label: 'Tradeable', help: 'Allow orders on this instrument.' },
  scannable: { label: 'Scanned', help: 'Run scanners on this instrument.' },
  multiplier: { label: 'Contract multiplier', help: 'Dollars per point per contract.' },
  strike_step: { label: 'Strike step', help: 'Distance between listed strikes.' },
  tick_grid: { label: 'Tick sizes', help: 'Price increments by price tier.' },
  expiry_cutoff_et: { label: 'Expiry time', help: 'When same-day options stop trading (ET).' },
  display_order: { label: 'Tab order', help: 'Position in the instrument tabs.' },
  strike_window: { label: 'Strikes each side', help: 'Strikes loaded around the money.' },
  feed_stale_s: { label: 'Feed stale after', help: 'Seconds without a price before entries pause.' },
  feed_down_s: { label: 'Feed down after', help: 'Seconds without a price before the feed counts as down.' },
  // mode
  'dry_run.paper': { label: 'Dry Run on paper', help: 'Automated entries are simulated; manual orders still go to the broker.' },
  'dry_run.live': { label: 'Dry Run on live', help: 'Automated entries are simulated; manual orders still go to the broker.' },
  auto_dry_run_after_live_trade: { label: 'Back to Dry Run after a live trade', help: 'Turn Dry Run on again after each live trade closes.' },
  rth_restart_blackout: { label: 'Block restarts in market hours', help: 'Restart needs confirmation 08:45–16:15 ET.' },
  fee_final_timeout_min: { label: 'Wait for broker fees', help: 'Minutes before a receipt is finalised without fee data.' },
  // owner / manual
  default_target_pct: { label: 'Default profit target', help: 'Target preselected in the Manual ticket.' },
  default_capital: { label: 'Default capital', help: 'Capital preselected in the Manual ticket.' },
  arm_window_s: { label: 'Confirm window', help: 'Seconds the BUY button stays armed for the second press.' },
  quick_mode: { label: 'Quick mode', help: 'One press sends; no confirm.' },
  display_name: { label: 'Your name', help: 'Shown in the app and in alerts.' },
  totp_enabled: { label: 'Two-step sign-in', help: 'Ask for an authenticator code at login.' },
  session_hours: { label: 'Stay signed in for', help: 'Hours before you sign in again.' },
  timezone: { label: 'Time zone', help: 'Used for display only; trading times are ET.' },
  // alerts / updates
  'telegram.enabled': { label: 'Telegram', help: 'Send alerts to your paired Telegram.' },
  'email.enabled': { label: 'Email', help: 'Send alerts to your verified email.' },
  mask_account: { label: 'Hide account numbers', help: 'Show only the last 4 digits in alerts.' },
  channel: { label: 'Update channel', help: 'Stable is recommended.' },
  auto_apply: { label: 'Install updates automatically', help: 'Only when flat or the market is closed.' },
  daily_time_et: { label: 'Daily backup at', help: 'Time (ET) of the daily backup.' },
  keep: { label: 'Backups to keep', help: 'Older backups are deleted.' },
  crash_reports: { label: 'Send crash reports', help: 'Anonymous; never prices or account numbers.' },
}

const ITEM: Record<string, string> = {
  rapid: 'Rapid Shield', day: 'Day Shield', ibkr: 'IBKR', tastytrade: 'Tastytrade', schwab: 'Schwab', tradier: 'Tradier',
  spx_oss_2m: 'SPX option scanner lane · 2-minute', es_5pt_scalper: 'ES 5-point scalper',
  spx_oss_call_2m: 'SPX calls · 2-minute', spx_oss_put_2m: 'SPX puts · 2-minute',
  es_5pt_move_call: 'ES 5-point move · calls', spy_5pt_move_put: 'SPY 5-point move · puts',
  credit_spread: 'Credit spread', debit_spread: 'Debit spread', iron_condor: 'Iron condor', straddle: 'Straddle', strangle: 'Strangle',
  critical: 'Critical alerts', trade: 'Trade alerts', info: 'Info alerts',
}
const ITEM_HELP: Record<string, string> = {
  rapid: 'For fast scalps. Tight hard stop, short time stop and hold.',
  day: 'Default. Wider stop and longer hold for intraday moves.',
}

export const SECTION_INTRO: Record<string, string> = {
  strategies_lanes: 'A lane turns scanner signals into trades: which strike, which shield, which target and which wealth plan.',
  scanners: 'Scanners on the underlying chart that produce signals.',
  option_strike_scanners: 'Scanners that read each option strike’s own chart.',
  shields: 'How open positions are protected. Each strategy lane picks one shield.',
  spreads: 'Which multi-leg structures are allowed and how spreads exit.',
  wealth_models: 'How trades are sized from your wealth plan.',
  risk_rails: 'Hard limits that refuse orders before they reach the broker.',
  brokers_and_routing: 'Your broker accounts and which broker handles each instrument.',
  instruments: 'Instrument details: multiplier, strikes, ticks and feed limits.',
  alerts: 'Where alerts go and how often.',
  mode: 'Paper or live, and Dry Run for automated entries.',
  updates_and_backups: 'Updates, backups and crash reports.',
  owner_profile: 'Your login and the Manual ticket defaults.',
}

const human = (s: string) => s.replace(/[._]/g, ' ').replace(/\bpct\b/, '%').replace(/\bs$/, '(s)').replace(/^\w/, (c) => c.toUpperCase())

export function suffixOf(f: ManifestField): string {
  const noItem = f.item ? f.id.replace(`.${f.item}`, '') : f.id
  return noItem.split('.').slice(1).join('.')
}
export function fieldText(f: ManifestField): FieldText {
  const k = suffixOf(f)
  return T[k] ?? T[k.split('.').pop() ?? ''] ?? { label: human(k), help: '' }
}
export function itemName(item: string | null): string { return item ? ITEM[item] ?? human(item) : 'General' }
export function itemHelp(item: string | null): string { return item ? ITEM_HELP[item] ?? '' : '' }
export function whenText(a: string): string {
  return a === 'HOT' ? 'Applies immediately' : a === 'NEXT_TRADE' ? 'Applies to the next trade' : a === 'NEXT_FLAT' ? 'Applies when you are flat' : 'Needs a restart'
}
