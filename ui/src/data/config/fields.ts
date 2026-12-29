// One setting as the Config page shows it, made from what the engine says of it: the manifest's field
// (`config.schema`) and its value in force (`config.section`). The words, the limits, the unit and
// the factor are the engine's; what is done here is to write them (REQ-UI-040). Nothing is decided.
import type { ConfigField, ConfigWaitingItem, FieldActivation, SettingValue } from '@/contract/types'
import { compared, isWhole, powerOf, shifted } from './decimal'
/** What the owner types or sees: text for most settings, on or off for a switch. */
export type Scalar = string | boolean
/** What the owner has typed so far, by setting id. */
export type Edits = Readonly<Record<string, Scalar>>
export interface SettingField {
  readonly id: string
  /** The id of the manifest's entry; the settings of one entry that repeat for items share it. */
  readonly template: string
  /** The heading of the manifest's section. */
  readonly section: string
  readonly item: string | null
  readonly item_label: string | null
  readonly item_kind: string | null
  readonly label: string
  readonly help: string
  readonly kind: 'toggle' | 'number' | 'select' | 'time' | 'text'
  readonly unit: string
  readonly basic: boolean
  /** The value in force, as it is read. */
  readonly value: Scalar
  readonly default: Scalar
  readonly default_text: string
  readonly range: string
  readonly options: readonly { readonly value: string; readonly label: string }[] | null
  readonly activation: FieldActivation
  readonly activation_text: string
  /** The value that waits, as it is read, and what it waits for. */
  readonly waiting: { readonly value: Scalar; readonly for: string } | null
}
const NUMBERS: readonly string[] = ['int', 'pct', 'px', 'money', 'minutes', 'seconds', 'ms']
const WHOLE: readonly string[] = ['int', 'minutes', 'seconds', 'ms']
const ACTIVATION: Readonly<Record<FieldActivation, string>> = { HOT: 'At once', NEXT_TRADE: 'Next new trade', NEXT_FLAT: 'When no position is open', RESTART: 'After a restart' }
const activationText = (activation: FieldActivation): string => ACTIVATION[activation]
const WAITS_FOR: Readonly<Record<ConfigWaitingItem['waits_for'], string>> = { NEXT_FLAT: 'when no position is open', RESTART: 'after a restart' }
const KIND_OF: Readonly<Record<string, string | undefined>> = { venue: 'Broker', instrument: 'Instrument', shield: 'Shield', structure: 'Structure' }
const isNumber = (f: ConfigField): boolean => NUMBERS.includes(f.type)
/** The power of ten that turns the stored number into the shown one. A factor that is none is a malformed schema. */
const powerOfField = (f: ConfigField): number => (f.factor === null ? 0 : (powerOf(f.factor) ?? 0))
/** The value in force as it is read: a number in its unit, a switch as on or off, anything else as it is. */
export function shown(f: ConfigField, value: SettingValue): Scalar {
  if (typeof value === 'boolean') return value
  if (value === null) return ''
  if (Array.isArray(value)) return value.join(', ')
  return isNumber(f) ? (shifted(String(value), powerOfField(f)) ?? String(value)) : String(value)
}
/** What the owner typed as the value the engine is asked for: a number back in the stored unit, as the engine writes it (a whole number as a number, any other as decimal text). */
export function stored(f: ConfigField, typed: Scalar): SettingValue {
  if (typeof typed === 'boolean') return typed
  if (!isNumber(f)) return typed
  if (typed.trim() === '') return null
  const text = shifted(typed, -powerOfField(f)) ?? typed
  return WHOLE.includes(f.type) && Number.isSafeInteger(Number(text)) && isWhole(text) ? Number(text) : text
}
export const itemLabel = (item: string): string => (item === 'ibkr' ? 'IBKR' : item === item.toUpperCase() || item === 'tastytrade' ? item : `${item.charAt(0).toUpperCase()}${item.slice(1).replace(/_/g, ' ')}`)
function kindOf(f: ConfigField): SettingField['kind'] {
  if (f.ui_widget === 'toggle') return 'toggle'
  if (f.ui_widget === 'select') return 'select'
  if (f.ui_widget === 'time') return 'time'
  return f.ui_widget === 'number' || f.ui_widget === 'percent' ? 'number' : 'text'
}
const unitOf = (f: ConfigField): string => f.unit ?? ''
const withUnit = (text: string, unit: string): string => (unit === '' ? text : `${text} ${unit}`)
const defaultText = (value: Scalar, unit: string): string => (typeof value === 'boolean' ? (value ? 'on' : 'off') : value === '' ? '—' : withUnit(value, unit))
function rangeText(f: ConfigField): string {
  const [lo, hi] = [f.min, f.max].map((bound) => (bound === null ? null : shown(f, bound)))
  if (lo === null && hi === null) return ''
  const text = lo !== null && hi !== null ? `${String(lo)}–${String(hi)}` : lo === null ? `at most ${String(hi)}` : `at least ${String(lo)}`
  return withUnit(text, unitOf(f))
}
/** The page's setting for a field of the manifest, with the value in force and the one that waits. */
export function fieldOf(f: ConfigField, value: SettingValue, waiting: ConfigWaitingItem | undefined): SettingField {
  const unit = unitOf(f)
  const item = f.items[0] ?? null
  const name = /\{(\w+)\}/.exec(f.entry)?.[1]
  const defaultValue = shown(f, f.default)
  return {
    id: f.id, template: f.entry, section: f.section, item, item_label: item === null ? null : itemLabel(item),
    item_kind: name === undefined ? null : (KIND_OF[name] ?? name), label: f.label, help: f.help, kind: kindOf(f), unit, basic: f.level === 'basic',
    value: shown(f, value), default: defaultValue, default_text: defaultText(defaultValue, unit), range: rangeText(f),
    options: f.choices.length === 0 ? null : f.choices, activation: f.activation, activation_text: activationText(f.activation),
    waiting: waiting === undefined ? null : { value: shown(f, waiting.value), for: WAITS_FOR[waiting.waits_for] },
  }
}
/** Why what was typed cannot be a value of this setting, in words; null where it can. The engine is the judge at Review. */
export function problemOf(f: ConfigField, typed: Scalar): string | null {
  if (typeof typed === 'boolean' || !isNumber(f) || typed.trim() === '') return null
  const asStored = stored(f, typed)
  const text = typeof asStored === 'string' || typeof asStored === 'number' ? String(asStored) : ''
  if (compared(text, '0') === null) return 'Type a number.'
  if (WHOLE.includes(f.type) && !isWhole(text)) return powerOfField(f) === 0 ? 'Type a whole number.' : 'This setting keeps fewer decimal places.'
  return outside(f, text)
}
function outside(f: ConfigField, stored_: string): string | null {
  const [lo, hi] = [f.min, f.max]
  if (lo !== null && compared(stored_, String(lo)) === -1) return `Must be at least ${withUnit(String(shown(f, lo)), unitOf(f))}.`
  if (hi !== null && compared(stored_, String(hi)) === 1) return `Must be at most ${withUnit(String(shown(f, hi)), unitOf(f))}.`
  return null
}
