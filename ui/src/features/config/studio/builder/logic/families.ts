import type { Catalogue, ScannerGroup, ScannerNode } from '@/data/studio'
import { isGroup } from './tree'
/** The indicator families of the catalogue as the owner names them, in the order the picker shows them, each with its short name for a button. */
const SHORT: readonly (readonly [string, string])[] = [
  ['Heikin-Ashi and candles', 'Heikin-Ashi'], ['EMA, SMA, Hull, VWAP', 'EMA / SMA'], ['MACD', 'MACD'], ['RSI', 'RSI'], ['Veera Moxy', 'Veera Moxy'],
  ['Stochastic and ADX', 'Stochastic / ADX'], ['Price and range', 'Price'], ['Volume', 'Volume'], ['Market context', 'Trend decision'],
]
interface Family { readonly category: string; readonly label: string }
/** The families the catalogue has, in the owner's order, each with the short name for its button; a family the list does not know keeps its own name at the end. */
export function families(catalogue: Pick<Catalogue, 'rules'>): Family[] {
  const have = new Set(catalogue.rules.map((r) => r.category))
  const known = SHORT.filter(([c]) => have.has(c)).map(([category, label]) => ({ category, label }))
  const rest = [...have].filter((c) => !SHORT.some(([k]) => k === c)).map((c) => ({ category: c, label: c }))
  return [...known, ...rest]
}
const leaves = (n: ScannerNode): Extract<ScannerNode, { type: string }>[] => (isGroup(n) ? n.items.flatMap(leaves) : [n])
/** The short names of the families a tree uses, once each, in the order they first appear: what a scanner is made of at a glance. */
export function usedFamilies(root: ScannerGroup, catalogue: Pick<Catalogue, 'rules'>): string[] {
  const all = families(catalogue)
  const names = leaves(root).map((l) => { const category = catalogue.rules.find((r) => r.type === l.type)?.category; return all.find((f) => f.category === category)?.label })
  return [...new Set(names.filter((n): n is string => n !== undefined))]
}
