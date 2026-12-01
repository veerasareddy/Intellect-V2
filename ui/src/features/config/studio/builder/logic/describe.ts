import type { Catalogue, CatalogueRule, ScannerGroup, ScannerNode } from '@/data/studio'
import { isGroup } from './tree'
type Params = Readonly<Record<string, number | string | boolean>>
const singular = (t: string): string => t.replace(/\b1 ((?:[\w-]+ )?)(bars|candles)\b/g, (_m, mid: string, unit: string) => `1 ${mid}${unit.slice(0, -1)}`)
/** A condition's sentence with its own settings in it: `EMA 8 crosses above EMA 21`. */
export function conditionText(rule: CatalogueRule, params: Params): string {
  return singular(rule.sentence.replace(/\{(\w+)\}/g, (_m, key: string) => {
    const p = rule.params.find((x) => x.key === key)
    const v = params[key] ?? p?.default
    return String(p?.options?.find((o) => o.value === v)?.label ?? v ?? '')
  }))
}
interface Line { readonly text: string; readonly indent: number }
const JOIN: Readonly<Record<ScannerGroup['op'], string>> = { ALL: 'All of these', ANY: 'Any one of these', NOT: 'None of these' }
/** What a gate checks, one plain line per condition, a group introduced by its own line: nothing to decode, nothing to edit. */
export function describeGroup(root: ScannerGroup, catalogue: Catalogue, indent = 0): Line[] {
  const source = (on: string): string => (on === catalogue.strike_source ? 'The option strike' : on)
  const one = (n: ScannerNode): Line[] => {
    if (isGroup(n)) return [{ text: `${JOIN[n.op]}:`, indent: indent + 1 }, ...describeGroup(n, catalogue, indent + 2)]
    const rule = catalogue.rules.find((r) => r.type === n.type)
    return [{ text: `${source(n.on)} · ${n.frame} · ${rule ? conditionText(rule, n.params) : n.type}`, indent }]
  }
  return root.items.flatMap(one)
}
