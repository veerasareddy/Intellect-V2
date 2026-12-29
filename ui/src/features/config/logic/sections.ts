import type { SettingField } from '@/data/config/fields'
export interface Row {
  readonly template: string
  readonly label: string
  readonly help: string
  readonly basic: boolean
  /** The setting of each column (an instrument, a shield, a broker, a structure), by item. */
  readonly cells: ReadonlyMap<string, SettingField>
}
export interface Table {
  /** What the columns are: Instrument, Shield, Broker, Structure. */
  readonly kind: string
  readonly columns: readonly { readonly item: string; readonly label: string }[]
  readonly rows: readonly Row[]
}
/**
 * A section's settings laid out for reading: the settings that stand alone as cards, and the settings that repeat for each instrument, shield, broker
 * or structure as one table per kind, a row for each setting and a column for each item. One place for each thing; no tabs to hunt through.
 */
export function layout(fields: readonly SettingField[]): { plain: SettingField[]; tables: Table[] } {
  const plain = fields.filter((f) => f.item === null)
  const byKind = new Map<string, SettingField[]>()
  for (const f of fields) if (f.item !== null) byKind.set(f.item_kind ?? 'Item', [...(byKind.get(f.item_kind ?? 'Item') ?? []), f])
  const tables = [...byKind].map(([kind, list]): Table => {
    const items = new Map<string, string>()
    for (const f of list) if (f.item !== null) items.set(f.item, f.item_label ?? f.item)
    const rows = new Map<string, Row>()
    for (const f of list) {
      const cells = new Map(rows.get(f.template)?.cells ?? [])
      if (f.item !== null) cells.set(f.item, f)
      rows.set(f.template, { template: f.template, label: f.label, help: f.help.replace(f.item_label ?? '\u0000', 'it'), basic: f.basic, cells })
    }
    return { kind, columns: [...items].map(([item, label]) => ({ item, label })), rows: [...rows.values()] }
  })
  return { plain, tables }
}
/** The important settings first, the rest under Advanced (REQ-CFG-008). */
export function split<T extends { readonly basic: boolean }>(items: readonly T[]): { basic: T[]; advanced: T[] } {
  const basic = items.filter((f) => f.basic), advanced = items.filter((f) => !f.basic)
  return { basic, advanced }
}
