import type { CatalogueParam, CatalogueRule } from '@/data/studio'
/** A sentence cut into the words around its settings: `EMA {fast} crosses {direction} EMA {slow}` becomes text, a setting, text, a setting, text. */
type Piece = { readonly kind: 'text'; readonly text: string } | { readonly kind: 'param'; readonly param: CatalogueParam }
export function pieces(rule: CatalogueRule): Piece[] {
  return rule.sentence.split(/(\{\w+\})/).filter((s) => s !== '').flatMap((chunk): Piece[] => {
    const key = /^\{(\w+)\}$/.exec(chunk)?.[1]
    const param = key === undefined ? undefined : rule.params.find((p) => p.key === key)
    return param === undefined ? [{ kind: 'text', text: chunk }] : [{ kind: 'param', param }]
  })
}
/** The completed bars a condition needs, from its own settings. */
export function warmup(rule: CatalogueRule, params: Readonly<Record<string, number | string | boolean>>): number {
  return rule.warmup_base + rule.warmup_add.reduce((n, k) => n + (typeof params[k] === 'number' ? params[k] : 0), 0)
}
/** The word for a count of bars: one bar, two bars. */
export const barsOf = (n: number): string => `${String(n)} ${n === 1 ? 'bar' : 'bars'}`
/** The words after a setting set to 1 read in the singular: `within the last [1] bars` becomes `bar`. */
export const afterOne = (text: string): string => text.replace(/^((?:\s*[\w-]+){0,2}?\s*)(bars|candles)\b/, (_m, lead: string, unit: string) => `${lead}${unit.slice(0, -1)}`)
/** What a condition needs: `Needs 1 completed bar`, `Needs 22 completed bars`. */
export const completedBars = (n: number): string => `${String(n)} completed ${n === 1 ? 'bar' : 'bars'}`
