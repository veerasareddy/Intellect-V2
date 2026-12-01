import type { Catalogue, CatalogueRule } from '@/data/studio'
type Kind = 'instrument' | 'vix' | 'strike'
/** What a source is: the option strike, the VIX, or an instrument's chart. */
export const kindOf = (catalogue: Catalogue, on: string): Kind => (on === catalogue.strike_source ? 'strike' : on === catalogue.vix_source ? 'vix' : 'instrument')
/** A bar size to start from on that source: five minutes when it has them, else its first. */
export function defaultFrame(catalogue: Catalogue, on: string, wanted: string): string {
  const frames = catalogue.frames[kindOf(catalogue, on)]
  return frames.some((f) => f.value === wanted) ? wanted : (frames[0]?.value ?? '')
}
/** What a new condition looks at by default: the instrument the scanner signals when the condition may look at an instrument, otherwise the VIX, otherwise the option strike. */
export function defaultWhere(rule: CatalogueRule, catalogue: Catalogue, trade: string): { on: string; frame: string } {
  const on = rule.sources.includes('instrument') ? (trade === '' ? (catalogue.symbols[0] ?? '') : trade) : rule.sources.includes('vix') ? catalogue.vix_source : catalogue.strike_source
  return { on, frame: defaultFrame(catalogue, on, on === catalogue.strike_source ? '2m' : '5m') }
}
/** The things a condition may look at, for its own list of choices. */
export function sourceChoices(rule: CatalogueRule, catalogue: Catalogue): { value: string; label: string }[] {
  return [
    ...(rule.sources.includes('instrument') ? catalogue.symbols.map((s) => ({ value: s, label: s })) : []),
    ...(rule.sources.includes('vix') ? [{ value: catalogue.vix_source, label: 'VIX' }] : []),
    ...(rule.sources.includes('strike') ? [{ value: catalogue.strike_source, label: 'The option strike' }] : []),
  ]
}
