// What the Config page lists: the sections under Connect, Trading and System, and the settings of
// the manifest that the engine holds a value of. A field the engine gives no value is not listed:
// a scanner's or a strategy's setting stands in the manifest once for all of them, and the
// Studio holds it (18).
import type { ConfigSchema, ConfigWaitingItem, SettingValue } from '@/contract/types'
import { fieldOf, itemLabel, shown, type Scalar, type SettingField } from './fields'
export interface Section {
  readonly key: string
  readonly label: string
  /** How many settings of the manifest it lists; null for a section that is no list of them. */
  readonly total: number | null
}
export interface Group { readonly key: string; readonly label: string; readonly sections: readonly Section[] }
export interface Waiting {
  readonly id: string
  readonly label: string
  readonly item_label: string | null
  readonly in_force: Scalar
  readonly value: Scalar
  readonly for: string
  readonly version: number
}
export interface Settings {
  /** The latest version of the configuration; null while the engine has not said. */
  readonly version: number | null
  readonly waiting: readonly Waiting[]
  readonly groups: readonly Group[]
  readonly fields: readonly SettingField[]
}
/** The sections the engine's manifest does not have: they hold what other calls do. */
export const CONNECTIONS = 'connections'
export const ALERTS = 'alerts'
export const SIGN_IN = 'sign-in'
/** The headings of the manifest that are about trading; every other one is about the system. */
const TRADING: readonly string[] = ['Instruments', 'Strategies (lanes)', 'Shields', 'Spreads', 'Risk Rails']
const fixed = (key: string, label: string): Section => ({ key, label, total: null })
/** The settings the engine holds a value of, each with the value that waits for it. */
export function fieldsOf(schema: ConfigSchema, values: Readonly<Record<string, SettingValue>>, waiting: readonly ConfigWaitingItem[]): SettingField[] {
  return schema.fields.filter((f) => f.id in values).map((f) => fieldOf(f, values[f.id] ?? null, waiting.find((w) => w.field === f.id)))
}
export function groupsOf(fields: readonly SettingField[]): readonly Group[] {
  const headings = [...new Set(fields.map((f) => f.section))]
  const section = (label: string): Section => ({ key: label, label, total: fields.filter((f) => f.section === label).length })
  return [
    { key: 'connect', label: 'Connect', sections: [fixed(CONNECTIONS, 'Brokers, Telegram & email')] },
    { key: 'trading', label: 'Trading', sections: headings.filter((h) => TRADING.includes(h)).map(section) },
    { key: 'system', label: 'System', sections: [fixed(ALERTS, 'Alerts'), ...headings.filter((h) => !TRADING.includes(h)).map(section), fixed(SIGN_IN, 'Sign-in')] },
  ]
}
/** What waits, each with the value now in force and what it waits for. */
export function waitingOf(schema: ConfigSchema, waiting: readonly ConfigWaitingItem[]): Waiting[] {
  return waiting.map((w) => {
    const f = schema.fields.find((one) => one.id === w.field)
    const as = f === undefined ? (v: SettingValue): Scalar => String(v) : (v: SettingValue): Scalar => shown(f, v)
    const item = f?.items[0]
    return { id: w.field, label: f?.label ?? w.field, item_label: item === undefined ? null : itemLabel(item), in_force: as(w.in_force), value: as(w.value), for: w.waits_for === 'RESTART' ? 'a restart' : 'no open position', version: w.version }
  })
}
