import type { Catalogue } from '@/data/studio'
type Kind = Catalogue['rules'][number]['sources'][number]
/** The catalogue as one place may use it: only the conditions that can look at an allowed source, each offering only those sources. A gate that looks at the market never offers the option strike. */
export function scoped(catalogue: Catalogue, allow: readonly Kind[]): Catalogue {
  return { ...catalogue, rules: catalogue.rules.flatMap((r) => { const sources = r.sources.filter((s) => allow.includes(s)); return sources.length === 0 ? [] : [{ ...r, sources }] }) }
}
