// Plain-English names and one-line explanations for the settings on the Config page (REQ-UI-040, REQ-CFG-008). The manifest in
// spec 18 gives each setting's id, type, limits and activation class but not yet its label and help text, so both lists are written
// out here: the important settings (shown first) and the Advanced ones (behind "Advanced"). A stand-in for the generated manifest.
// `{item}` stands for the instrument, broker or shield the setting belongs to.
import { ADVANCED } from './settingsAdvanced'
export interface Described { readonly label: string; readonly help: string; readonly unit?: string }
/** The name of a templated setting without the item, for the row of a table whose columns are the items (instruments, shields, brokers, structures). */
const ROW: Readonly<Record<string, string>> = {
  'venue.{venue}.ack_timeout_ms': 'Wait for an order acknowledgement',
  'instrument.{instrument}.enabled': 'Watch', 'instrument.{instrument}.tradeable': 'Allow orders', 'instrument.{instrument}.scannable': 'Scan for signals', 'instrument.{instrument}.strike_window': 'Strikes kept each side',
  'instrument.{instrument}.default_target_pct': 'Manual ticket target', 'shield.{shield}.hard_stop_pct': 'Hard stop loss', 'shield.{shield}.time_stop_minutes': 'Time stop after', 'shield.{shield}.soft_stop_enabled': 'Soft stop',
  'shield.{shield}.soft_stop_pct': 'Soft stop loss', 'shield.{shield}.max_hold_minutes': 'Longest hold', 'shield.{shield}.max_hold_action': 'When the hold ends', 'spread.structure.{structure}.enabled': 'Offer on the ticket',
}
export type Entry = readonly [template: string, label: string, help: string, unit?: string]
/** The important settings: what a trader changes. Everything else sits behind Advanced in its section. */
const IMPORTANT: readonly Entry[] = [
  // Connect: where everything goes (ADR-0021)
  ['routing.execution_venue', 'Send all orders to', 'Every new order, for every instrument, goes to this broker. Trades already open stay with the broker they were sent to.'],
  ['routing.data_venue', 'Get all prices from', 'One broker supplies the quotes and option data for every instrument. A change waits until no position is open.'],
  // Instruments & data
  ['instrument.{instrument}.enabled', 'Watch {item}', 'Show this instrument and collect its prices. Switching it off stops new entries on it. A change waits until no position is open.'],
  ['instrument.{instrument}.tradeable', 'Allow orders on {item}', 'Let the Manual page, the Spreads page and the strategies send orders for this instrument.'],
  ['instrument.{instrument}.scannable', 'Scan {item}', 'Let scanners look for signals on this instrument.'],
  ['md.exec_quote_max_age_ms', 'Oldest quote an order may use', 'An order is refused if the price it would use is older than this.'],
  ['market.feed_stale_s', 'Call a feed stale after', 'A price feed with no update for this long is shown as stale and blocks new entries.'],
  ['market.feed_down_s', 'Call a feed down after', 'A price feed with no update for this long is treated as down. Must be longer than the stale time.'],
  // Shields & exits
  ['shield.{shield}.hard_stop_pct', '{item} hard stop', 'Sell at once if the position loses this much of what it cost.'],
  ['shield.{shield}.time_stop_minutes', '{item} time stop after', 'Start tightening the exit if the position has not reached its target in this time.'],
  ['shield.{shield}.soft_stop_enabled', '{item} soft stop', 'Use a softer stop that first tries to sell near the bid before it gives up on price.'],
  ['shield.{shield}.soft_stop_pct', '{item} soft stop loss', 'The loss at which the soft stop starts working.'],
  ['shield.{shield}.max_hold_minutes', '{item} longest hold', 'The longest a position may stay open.'],
  ['shield.{shield}.max_hold_action', '{item} when the hold ends', 'What to do when the longest hold is reached: sell at market, sell at break-even or better, or a custom percent.'],
  // Spreads
  ['spread.structure.{structure}.enabled', 'Offer {item}', 'Show this structure on the Spreads ticket.'],
  ['spread.default_delta', 'Short-strike delta', 'The delta the Spreads ticket starts with when it picks the short strike.'],
  ['spread.default_width', 'Spread width', 'The width the Spreads ticket starts with.', 'points'],
  ['spread.take_profit_pct', 'Take profit at', 'Close a credit spread when this share of the credit has been kept.'],
  ['spread.stop_loss_pct', 'Stop loss at', 'Close a spread when it has lost this share of the credit (or of the debit paid).'],
  ['spread.eod_close_offset_min', 'Close spreads before the end of the day', 'How many minutes before the calendar close every open spread is closed.'],
  // Position sizing
  ['wealth.allocation_pct', 'Share of the level to trade', 'How much of the plan level one trade may use.'],
  ['wealth.rounding_mode', 'Round the quantity', 'Up, down, or to the nearest whole contract.'],
  ['wealth.max_contracts_cap', 'Most contracts a plan may buy', 'A cap on the plan quantity. Zero means no cap.', 'contracts'],
  // Risk limits
  ['risk.max_daily_loss_owner', 'Stop trading after a loss of', 'New entries stop for the day once today’s result on your real accounts is this much down. Exits are never blocked. Zero means off.'],
  ['risk.max_open_positions', 'Most positions open at once', 'New single-leg entries are refused when this many are open. Spreads are not counted.', 'positions'],
  ['risk.max_qty_per_contract', 'Most contracts in one order', 'An order above this is refused, never cut down.', 'contracts'],
  ['risk.fat_finger_pct', 'Price check against the market', 'A limit price further than this from the market is refused.'],
  // Alerts
  ['alerts.global.enabled', 'Send alerts', 'Turn all outside alerts on or off. Critical alerts are always kept in the app.'],
  ['alerts.channel.telegram.enabled', 'Telegram alerts', 'Send alerts to Telegram. It must be connected first, under Connect.'],
  ['alerts.channel.email.enabled', 'Email alerts', 'Send alerts by email. The address must be verified first, under Connect.'],
  ['alerts.privacy.external_pnl', 'Profit and loss in outside alerts', 'Masked hides the amounts, amounts shows them, hidden leaves them out.'],
  ['alerts.mask_account', 'Hide account numbers in alerts', 'Show only the last four digits of an account.'],
  // System & profile
  ['mode.operating_mode', 'Operating mode', 'Attended expects you at the screen; always-on runs without you.'],
  ['mode.rth_restart_blackout', 'Protect trading hours from restarts', 'Refuse to restart or update the engine during trading hours.'],
  ['mode.auto_dry_run_after_live_trade', 'Dry Run after a live trade', 'Switch automated entries back to Dry Run after each live trade.'],
  ['updates.auto_apply', 'Apply updates by themselves', 'Install updates outside trading hours without asking.'],
  ['backups.daily_time_et', 'Daily backup at', 'The time of the daily backup, New York time.'],
  ['owner.display_name', 'Your name', 'Shown at the top of every page.'],
  ['owner.timezone', 'Your time zone', 'Used for displays, alert schedules and the backup time. Trading hours follow each market, not this.'],
  // Manual ticket
  ['manual.default_delta', 'Manual ticket delta', 'The delta the Manual ticket starts with.'],
  ['manual.default_target_pct', 'Manual ticket target', 'The target the Manual ticket starts with, as a share of the entry price.'],
  ['manual.default_capital', 'Manual ticket capital', 'The amount the Manual ticket starts with.'],
  ['manual.quick_mode', 'Quick mode', 'Send Manual orders without the confirmation step. Never available on a live account.'],
]
const IMPORTANT_IDS = new Set(IMPORTANT.map((e) => e[0]))
const DETAIL = new Map([...IMPORTANT, ...ADVANCED].map((e) => [e[0], e]))
const WORDS: Readonly<Record<string, string>> = { pct: '%', s: '(seconds)', ms: '(ms)', min: '(minutes)', md: 'market data', vog: 'VOG', ema: 'EMA', sma: 'SMA', ha: 'Heikin-Ashi', eod: 'end of day', otm: 'out of the money', pnl: 'P/L', vix: 'VIX', rth: 'trading hours', ack: 'acknowledgement', qty: 'quantity', tick: 'tick' }
/** "time_stop_trail_pct" as "Time stop trail %". */
function humanize(template: string): string {
  const last = template.replace(/\{[^}]+\}/g, '').split('.').filter((s) => s !== '').slice(-2).join(' ').replace(/_/g, ' ')
  const text = last.split(' ').map((w) => WORDS[w] ?? w).join(' ').trim()
  return text.charAt(0).toUpperCase() + text.slice(1)
}
/** A table row's name: the label without the item, so every column shares it. */
function rowName(label: string): string {
  const text = label.replace(/\{item\}/g, '').replace(/\s+/g, ' ').trim()
  return text.charAt(0).toUpperCase() + text.slice(1)
}
/** The label, help and unit of a setting for one item (an instrument, broker, shield…), and whether it is a basic one. */
export function describe(template: string, item: string | null, boundsText: string, defaultText: string): Described & { readonly basic: boolean; readonly row: string } {
  const e = DETAIL.get(template)
  const at = (text: string): string => text.replace(/\{item\}/g, item ?? '')
  if (e) return { label: at(e[1]), help: at(e[2]), ...(e[3] === undefined ? {} : { unit: e[3] }), basic: IMPORTANT_IDS.has(template), row: ROW[template] ?? rowName(e[1]) }
  const limits = boundsText === '—' ? '' : ` Allowed: ${boundsText}.`
  return { label: humanize(template), help: `Setting ${template}.${limits} Default ${defaultText}.`, basic: false, row: ROW[template] ?? humanize(template) }
}
