// One setting as the Config page shows it: its name and explanation, the value in the units the owner reads (a share of 0.20 is shown
// as 20 %), its limits in those units, when it takes effect, and why it cannot be edited here when it cannot. Stand-in for the Rust
// projector: every conversion happens here, so the screen only shows and sends the text it is given.
import type { ManifestField } from '@engine/config'
import { FIELDS } from '@engine/config'
import { isNumeric, isPlanChoice, optionsOf, readOnlyWhy } from '@engine/configRules'
import { VENUE_LABEL } from '@engine/contract/instrument'
import { describe } from './settingsCatalogue'
type Val = string | number | boolean
export type Kind = 'toggle' | 'number' | 'select' | 'time' | 'text'
export interface Option { readonly value: string; readonly label: string }
const ACTIVATION: Readonly<Record<string, string | undefined>> = { HOT: 'At once', NEXT_TRADE: 'Next new trade', NEXT_FLAT: 'When no position is open', RESTART: 'After a restart' }
const UNIT_OF: Readonly<Record<string, string | undefined>> = { pct: '%', seconds: 'seconds', minutes: 'minutes', ms: 'ms', hours: 'hours', days: 'days', points: 'points', money: 'USD', px: 'USD' }
/** The multiplier from the stored number to the number shown: a share stored as 0.20 is shown as 20, one stored as 100 stays 100. */
export const scaleOf = (f: ManifestField): number => (f.type === 'pct' && (f.max ?? 100) <= 5 ? 100 : 1)
const clean = (n: number): string => String(Number(n.toFixed(6)))
const display = (n: number, scale: number): string => clean(n * scale)
/** A number for reading, with thousands separators: never put into a field the owner types in. */
const pretty = (text: string): string => (Number.isFinite(Number(text)) && text !== '' ? Number(text).toLocaleString('en-US', { maximumFractionDigits: 6 }) : text)
const ITEM_KIND: Readonly<Record<string, string | undefined>> = { venue: 'Broker', instrument: 'Instrument', shield: 'Shield', structure: 'Structure' }
/** What kind of thing a templated setting is per: a broker, an instrument, a shield or a structure. */
const itemKind = (template: string): string | null => { const name = /\{(\w+)\}/.exec(template)?.[1]; return name === undefined ? null : (ITEM_KIND[name] ?? name) }
export const activationText = (a: string): string => ACTIVATION[a] ?? a
/** Settings that live somewhere else, or that a switch here would only pretend to set, so they are not shown: connecting a broker sets its switch, account type and port; the Wealth page activates a plan; text alerts are not sent in this version; two-factor sign-in needs its own enrolment; the preview switch is a mock-only flag; automatic leg buyback needs a certified venue and a re-authenticated command (REQ-SPR-012). The Studio owns scanners, strategies and their lanes. */
const ELSEWHERE = new Set(['venue.{venue}.enabled', 'venue.{venue}.environment', 'venue.ibkr.host', 'venue.ibkr.port_paper', 'venue.ibkr.port_live', 'wealth.active_plan', 'alerts.channel.sms.enabled', 'owner.totp_enabled', 'alerts.template.preview_mode', 'spread.leg_exposure_auto_buyback.{venue}.{account}'])
/** True for a setting this page edits: not one that is set from another place, not one that is not edited at all, and not a scanner or strategy setting (the Studio's). */
export const isIncluded = (f: ManifestField): boolean =>
  !/^(lane|scanner|oss|studio|spread\.auto_lane)\./.test(f.template) && !['scanners', 'option_strike_scanners', 'strategies_lanes'].includes(f.sectionKey) && !ELSEWHERE.has(f.template) && readOnlyWhy(f) === null
const PREFIX: readonly (readonly [RegExp, string])[] = [
  [/^(routing|venue|protection|order)\./, 'connections'], [/^instrument\.\{instrument\}\.default_target_pct$/, 'manual'], [/^(md|market|instrument)\./, 'instruments'], [/^(shield|ladder)\./, 'shields'],
  [/^(spread|expiry)\./, 'spreads'], [/^wealth\./, 'sizing'], [/^(risk|trade)\./, 'risk'], [/^manual\./, 'manual'], [/^(alerts|entry)\./, 'alerts'], [/^(mode|updates|backups|telemetry|owner)\./, 'system'],
]
/** The section of the Config page a setting is shown in: by what it does, not by where the manifest happens to list it. */
export const sectionOf = (f: ManifestField): string => PREFIX.find(([re]) => re.test(f.template))?.[1] ?? 'system'
const venueLabel = (v: string): string | undefined => Object.entries(VENUE_LABEL).find(([k]) => k === v)?.[1]
/** A broker by its name, a structure such as credit_spread as Credit spread, and an instrument or shield in capitals. */
export const itemLabel = (item: string | null): string | null => (item === null ? null : (venueLabel(item) ?? (item.includes('_') ? `${item.charAt(0).toUpperCase()}${item.slice(1).replace(/_/g, ' ')}` : item.toUpperCase())))
const OPTION_TEXT: Readonly<Record<string, string | undefined>> = { market_sell: 'Sell at market', breakeven_plus: 'Sell at break-even or better', custom_pct: 'Custom percent', UNATTENDED_ALWAYS_ON: 'Always on, unattended', ATTENDED: 'Attended', ACCOUNT: 'The account', SIM: 'The simulator' }
const optionLabel = (v: string): string => OPTION_TEXT[v] ?? venueLabel(v) ?? v.charAt(0).toUpperCase() + v.slice(1).replace(/_/g, ' ')
/** A routing choice offers only the connected brokers, plus the one already chosen so a disconnected broker never silently changes the value. */
export function optionsFor(f: ManifestField, plans: readonly string[], venues?: readonly string[], current?: string): Option[] | null {
  const all = isPlanChoice(f.template) ? plans : optionsOf(f.template)
  const list = all !== null && venues !== undefined && f.template.startsWith('routing.') ? all.filter((v) => venues.includes(v) || v === current) : all
  return list === null ? null : list.map((value) => ({ value, label: optionLabel(value) }))
}
function kindOf(f: ManifestField, options: Option[] | null): Kind {
  if (f.type === 'bool') return 'toggle'
  if (isNumeric(f.type)) return 'number'
  if (f.type === 'enum') return options === null ? 'text' : 'select'
  return f.type === 'time' ? 'time' : 'text'
}
/** The value as shown: numbers in their units, yes or no as they are, anything else as text. */
export function shown(f: ManifestField, v: Val | undefined): string | boolean {
  if (typeof v === 'boolean') return v
  if (v === undefined) return ''
  if (isNumeric(f.type) && v !== '' && Number.isFinite(Number(v))) return display(Number(v), scaleOf(f))
  return String(v)
}
const rangeText = (f: ManifestField, unit: string): string => {
  if (f.min === undefined && f.max === undefined) return f.boundsText === '—' ? '' : f.boundsText
  const s = scaleOf(f)
  const lo = f.min === undefined ? '' : pretty(display(f.min, s)), hi = f.max === undefined ? '' : pretty(display(f.max, s))
  return `${lo}–${hi}${unit === '' ? '' : ` ${unit}`}`
}
/** The default as it is read: on or off, or a number with its unit. */
const defaultText = (v: string | boolean, unit: string): string => (typeof v === 'boolean' ? (v ? 'on' : 'off') : v === '' ? '—' : `${pretty(v)}${unit === '' ? '' : ` ${unit}`}`)
export function fieldWire(f: ManifestField, value: Val | undefined, plans: readonly string[], venues?: readonly string[]) {
  const options = optionsFor(f, plans, venues, value === undefined ? undefined : String(value))
  const text = describe(f.template, itemLabel(f.item), f.boundsText, f.defaultText)
  const unit = text.unit ?? UNIT_OF[f.type] ?? ''
  const s = scaleOf(f)
  return {
    id: f.id, template: f.template, section: sectionOf(f), item: f.item, item_label: itemLabel(f.item), item_kind: itemKind(f.template), label: text.label, row_label: text.row, help: text.help, kind: kindOf(f, options), unit, basic: text.basic,
    value: shown(f, value), default: shown(f, f.default), default_text: defaultText(shown(f, f.default), unit), min: f.min === undefined ? null : display(f.min, s), max: f.max === undefined ? null : display(f.max, s), range: rangeText(f, unit), options,
    activation: f.activation, activation_text: activationText(f.activation),
    req: f.req,
  }
}
/** What a typed value is as the configuration stores it (a share typed as 20 is stored as 0.2), or the text it was. */
export function stored(f: ManifestField, typed: string | boolean): Val {
  if (typeof typed === 'boolean') return typed
  if (isNumeric(f.type) && typed.trim() !== '' && Number.isFinite(Number(typed))) return Number((Number(typed) / scaleOf(f)).toFixed(8))
  return typed
}
const BY_ID = new Map(FIELDS.map((f) => [f.id, f]))
export const fieldById = (id: string): ManifestField | undefined => BY_ID.get(id)
/** An engine refusal code in the words the owner reads. */
export function plainError(code: string, f: ManifestField | undefined): string {
  const unit = f ? (UNIT_OF[f.type] ?? '') : ''
  const [name, arg] = code.split(' ')
  const shownArg = f && arg !== undefined ? display(Number(arg), scaleOf(f)) : (arg ?? '')
  const with_ = (n: string): string => `${n}${unit === '' ? '' : ` ${unit}`}`
  const TEXT: Record<string, string> = {
    READ_ONLY: 'This setting is not edited here.', UNKNOWN_FIELD: 'There is no such setting.', NOT_A_NUMBER: 'Type a number.', NOT_AN_INTEGER: 'Type a whole number.',
    BELOW_MIN: `Must be at least ${with_(shownArg)}.`, ABOVE_MAX: `Must be at most ${with_(shownArg)}.`, NOT_YES_OR_NO: 'Choose on or off.', NOT_AN_OPTION: 'Choose one of the offered values.',
    NAME_LENGTH: 'Use 1 to 40 characters.', NOT_A_TIME_ZONE: 'Use a time zone name such as America/New_York.', NOT_A_CLOCK_TIME: 'Use HH:MM on a 24-hour clock, for example 17:30.', EMPTY: 'This cannot be empty.',
    NOT_TEXT: 'Type text.', MUST_EXCEED: `Must be longer than ${arg === undefined ? 'the other setting' : describe(arg, null, '', '').label}.`, NO_CHANGE: 'Nothing has changed.', NOT_CONNECTED: 'That broker is not connected. Connect it first, under Brokers, Telegram & email.',
  }
  return TEXT[name ?? ''] ?? code
}
