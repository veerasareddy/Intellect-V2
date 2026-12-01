import { describe, expect, it } from 'vitest'
import type { Catalogue, CatalogueRule, ScannerGroup } from '@/data/studio'
import { conditionText, describeGroup } from './describe'
const rule = (type: string, sentence: string, params: CatalogueRule['params']): CatalogueRule => ({ type, label: type, category: 'x', sentence, semantics: '', params, sources: ['instrument', 'vix', 'strike'], warmup_base: 1, warmup_add: [] })
const num = (key: string, def: number): CatalogueRule['params'][number] => ({ key, label: key, kind: 'int', default: def })
const pick = (key: string, def: string, options: [string, string][]): CatalogueRule['params'][number] => ({ key, label: key, kind: 'enum', default: def, options: options.map(([value, label]) => ({ value, label })) })
const cross = rule('ema_cross', 'EMA {fast} crosses {direction} EMA {slow}', [num('fast', 8), pick('direction', 'above', [['above', 'above'], ['below', 'below']]), num('slow', 21)])
const moxy = rule('moxy_momentum', 'Moxy momentum is {state}', [pick('state', 'bullish', [['bullish', 'bullish'], ['bearish', 'bearish']])])
const fresh = rule('moxy_cross_zero', 'Moxy crosses the zero line within the last {bars} bars', [num('bars', 1)])
const catalogue = { strike_source: 'STRIKE', vix_source: 'VIX', rules: [cross, moxy, fresh] } as unknown as Catalogue
describe('what a condition says in words', () => {
  it('puts its own settings in its sentence, with the labels of the choices', () => {
    expect(conditionText(cross, { fast: 8, direction: 'below', slow: 21 })).toBe('EMA 8 crosses below EMA 21')
    expect(conditionText(moxy, { state: 'bearish' })).toBe('Moxy momentum is bearish')
  })
  it('falls back to the default of a setting that is missing, and reads 1 in the singular', () => {
    expect(conditionText(cross, {})).toBe('EMA 8 crosses above EMA 21')
    expect(conditionText(fresh, { bars: 1 })).toBe('Moxy crosses the zero line within the last 1 bar')
    expect(conditionText(fresh, { bars: 3 })).toBe('Moxy crosses the zero line within the last 3 bars')
  })
})
describe('what a gate checks, one plain line each', () => {
  const root: ScannerGroup = { op: 'ALL', items: [
    { type: 'moxy_momentum', on: 'STRIKE', frame: '2m', params: { state: 'bullish' } },
    { op: 'ANY', items: [{ type: 'ema_cross', on: 'SPY', frame: '5m', params: { fast: 8, direction: 'above', slow: 21 } }, { type: 'nope', on: 'VIX', frame: '5m', params: {} }] },
  ] }
  it('names what each looks at and on which time frame, and indents a group under its own line', () => {
    expect(describeGroup(root, catalogue)).toEqual([
      { text: 'The option strike · 2m · Moxy momentum is bullish', indent: 0 },
      { text: 'Any one of these:', indent: 1 },
      { text: 'SPY · 5m · EMA 8 crosses above EMA 21', indent: 2 },
      { text: 'VIX · 5m · nope', indent: 2 },
    ])
  })
  it('has nothing to say about an empty gate', () => { expect(describeGroup({ op: 'ALL', items: [] }, catalogue)).toEqual([]) })
})
