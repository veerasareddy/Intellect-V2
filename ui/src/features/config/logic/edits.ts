// What the owner has typed and not yet saved. An edit that puts a setting back to what it already is, is no edit.
import type { Edits, Scalar, SettingField } from '@/data/config/fields'
export const sameValue = (a: Scalar, b: Scalar): boolean => String(a) === String(b)
/** The edits with this setting set to `value`, or without it when `value` is what the setting already is. */
export function setEdit(edits: Edits, f: Pick<SettingField, 'id' | 'value'>, value: Scalar): Edits {
  const rest = Object.fromEntries(Object.entries(edits).filter(([id]) => id !== f.id))
  return sameValue(value, f.value) ? rest : { ...rest, [f.id]: value }
}
/** What to show in the setting's control: what was typed, or else what is saved. */
export const currentOf = (f: Pick<SettingField, 'id' | 'value'>, edits: Edits): Scalar => edits[f.id] ?? f.value
export const isEdited = (edits: Edits, id: string): boolean => id in edits
/** How many unsaved edits each section has. */
export function countBySection(edits: Edits, fields: readonly Pick<SettingField, 'id' | 'section'>[]): Readonly<Record<string, number>> {
  const out: Record<string, number> = {}
  for (const f of fields) if (f.id in edits) out[f.section] = (out[f.section] ?? 0) + 1
  return out
}
/** True when the setting stands at its default, counting what was typed. */
export const atDefault = (f: Pick<SettingField, 'id' | 'value' | 'default'>, edits: Edits): boolean => sameValue(currentOf(f, edits), f.default)
