import type { SettingField } from '@/data/config/fields'
/** The settings whose name, explanation, id or item contain every word typed, in the order given. An empty search matches nothing. */
export function search(fields: readonly SettingField[], query: string, sectionLabel: (key: string) => string): SettingField[] {
  const words = query.toLowerCase().split(/\s+/).filter((w) => w !== '')
  if (words.length === 0) return []
  return fields.filter((f) => {
    const hay = `${f.label} ${f.help} ${f.id} ${f.item_label ?? ''} ${sectionLabel(f.section)}`.toLowerCase()
    return words.every((w) => hay.includes(w))
  })
}
