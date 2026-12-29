// The words for a setting that the engine names by id: its label with its item, and a value as it is read.
import type { ConfigSchema, SettingValue } from '@/contract/types'
import { itemLabel, shown, type Scalar } from '@/data/config/fields'
export interface Names {
  readonly label: (id: string) => string
  /** A value of the setting as it is read: a number in its unit, a switch as on or off. */
  readonly show: (id: string, value: SettingValue) => string
}
const text = (value: Scalar): string => (typeof value === 'boolean' ? (value ? 'on' : 'off') : value === '' ? '—' : value)
export function namesOf(schema: ConfigSchema | null): Names {
  const find = (id: string) => schema?.fields.find((f) => f.id === id)
  return {
    label: (id) => {
      const f = find(id)
      const item = f?.items[0]
      return f === undefined ? id : item === undefined ? f.label : `${f.label} (${itemLabel(item)})`
    },
    show: (id, value) => {
      const f = find(id)
      return f === undefined ? (value === null ? '—' : String(value)) : text(shown(f, value))
    },
  }
}
