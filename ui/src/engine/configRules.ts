// The rules the engine applies to a configuration change that the manifest's bounds do not say (REQ-CFG-003, REQ-CFG-004): which
// settings the owner may not edit here and why, the choices an enumerated setting accepts, and how each kind of value is checked.
// Pure functions of the manifest field and the proposed value. The UI shows what these return and decides nothing itself.
import type { ManifestField } from './config'
type Val = string | number | boolean
export type ReadOnlyWhy = 'REGISTRY' | 'DASHBOARD' | 'CONSENT' | 'STRUCTURED'
const REGISTRY = new Set(['instrument.{instrument}.multiplier', 'instrument.{instrument}.strike_step', 'instrument.{instrument}.tick_grid', 'instrument.{instrument}.calendar', 'instrument.{instrument}.display_order'])
const DASHBOARD = new Set(['mode.environment', 'mode.dry_run.paper', 'mode.dry_run.live', 'mode.manual_route.live'])
const STRUCTURED = new Set(['matrix', 'map', 'schedule', 'backoff', 'list', 'selector'])
/** Why a setting cannot be edited on the Config page, or null when it can. */
export function readOnlyWhy(f: ManifestField): ReadOnlyWhy | null {
  if (REGISTRY.has(f.template)) return 'REGISTRY'
  if (DASHBOARD.has(f.template)) return 'DASHBOARD'
  if (f.template === 'alerts.sms.opt_in_state') return 'CONSENT'
  return STRUCTURED.has(f.type) ? 'STRUCTURED' : null
}
const VENUES = ['ibkr', 'tastytrade', 'tradier', 'schwab']
const OPTIONS: Readonly<Record<string, readonly string[]>> = {
  'venue.{venue}.environment': ['paper', 'live'],
  'routing.data_venue': VENUES,
  'routing.execution_venue': VENUES,
  'shield.{shield}.max_hold_action': ['market_sell', 'breakeven_plus', 'custom_pct'],
  'spread.price_mode': ['natural', 'mid', 'aggressive'],
  'wealth.rounding_mode': ['UP', 'DOWN', 'NEAREST'],
  'wealth.weekly_roll_day': ['Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday'],
  'alerts.templates.locale': ['en-US'],
  'alerts.privacy.external_pnl': ['masked', 'amounts', 'hidden'],
  'mode.manual_route.paper': ['ACCOUNT', 'SIM'],
  'mode.operating_mode': ['ATTENDED', 'UNATTENDED_ALWAYS_ON'],
  'updates.channel': ['stable', 'beta', 'nightly'],
}
const PLAN_ENUMS = new Set(['wealth.active_plan', 'spread.auto_lane.wealth_plan'])
/** Whether a setting is chosen from the wealth plans that exist. */
export const isPlanChoice = (template: string): boolean => PLAN_ENUMS.has(template)
/** The fixed choices of an enumerated setting, or null when it is not one (or its choices are the wealth plans). */
export const optionsOf = (template: string): readonly string[] | null => OPTIONS[template] ?? null
const NUMERIC = new Set(['int', 'pct', 'px', 'money', 'seconds', 'minutes', 'ms', 'hours', 'days', 'points'])
const WHOLE = new Set(['int', 'seconds', 'minutes', 'ms', 'hours', 'days'])
export const isNumeric = (type: string): boolean => NUMERIC.has(type)
function validZone(zone: string): boolean {
  try { new Intl.DateTimeFormat('en-US', { timeZone: zone }); return true } catch { return false }
}
function numberProblem(f: ManifestField, v: Val): string | null {
  const n = typeof v === 'number' ? v : typeof v === 'string' && v.trim() !== '' ? Number(v) : Number.NaN
  if (!Number.isFinite(n)) return 'NOT_A_NUMBER'
  if (WHOLE.has(f.type) && !Number.isInteger(n)) return 'NOT_AN_INTEGER'
  if (f.min !== undefined && n < f.min) return `BELOW_MIN ${String(f.min)}`
  if (f.max !== undefined && n > f.max) return `ABOVE_MAX ${String(f.max)}`
  return null
}
function textProblem(f: ManifestField, v: Val): string | null {
  if (typeof v !== 'string') return 'NOT_TEXT'
  const t = v.trim()
  if (f.template === 'owner.display_name') return t.length >= 1 && t.length <= 40 ? null : 'NAME_LENGTH'
  if (f.template === 'owner.timezone') return validZone(t) ? null : 'NOT_A_TIME_ZONE'
  if (f.type === 'IANA') return validZone(t) ? null : 'NOT_A_TIME_ZONE'
  if (f.type === 'time') return /^([01]\d|2[0-3]):[0-5]\d$/.test(t) ? null : 'NOT_A_CLOCK_TIME'
  return t === '' ? 'EMPTY' : null
}
/** Why one proposed value is not acceptable for its setting, as a code, or null when it is. `plans` are the wealth plans that exist. */
/** `venues` are the brokers that are connected: an instrument can only be sent to one of those. */
export function valueProblem(f: ManifestField, v: Val, plans: readonly string[], venues?: readonly string[]): string | null {
  if (readOnlyWhy(f) !== null) return 'READ_ONLY'
  if (f.type === 'bool') return typeof v === 'boolean' ? null : 'NOT_YES_OR_NO'
  if (isNumeric(f.type)) return numberProblem(f, v)
  if (f.type === 'enum') {
    const options = isPlanChoice(f.template) ? plans : optionsOf(f.template)
    if (options !== null && !options.includes(String(v))) return 'NOT_AN_OPTION'
    return f.template.startsWith('routing.') && venues !== undefined && !venues.includes(String(v)) ? 'NOT_CONNECTED' : null
  }
  return textProblem(f, v)
}
/** Rules that compare one setting with another, over the values the change would leave in force. */
export function crossProblems(values: Readonly<Record<string, Val>>, touched: ReadonlySet<string>): Record<string, string> {
  const out: Record<string, string> = {}
  const num = (id: string): number => Number(values[id])
  if ((touched.has('market.feed_stale_s') || touched.has('market.feed_down_s')) && num('market.feed_down_s') <= num('market.feed_stale_s')) out['market.feed_down_s'] = 'MUST_EXCEED market.feed_stale_s'
  return out
}
