// A condition as the sentence of the catalogue, and the bounds of what is typed into it.
import { describe, expect, it } from 'vitest'
import type { CatalogueParam, CatalogueRule, ConditionGroup } from '@/contract/types'
import { boundsText, pieces, typedValue, unfit } from './sentence'
const length: CatalogueParam = { name: 'length', label: 'Length', value_type: { int: { min: 2, max: 50, default: 14 } } }
const level: CatalogueParam = { name: 'min', label: 'Level', value_type: { decimal: { min: '0', max: '100', default: '20' } } }
const side: CatalogueParam = { name: 'di', label: 'Side', value_type: { choice: { options: [{ key: 'any', text: 'either direction' }, { key: 'plus', text: '+DI on top' }], default: 'any' } } }
const rule: CatalogueRule = {
  type: 'adx_threshold', label: 'ADX at least', family: 'f', sentence: 'ADX {length} is at least {min}, {di} {other}',
  params: [length, level, side], inputs: [], relations: [], warmup_bars: 1, semantics: 's', since: 1,
}
const condition = { type: 'adx_threshold', look_at: 'SPX', time_frame: '5m' as const, length: 14, min: '20', di: 'any' }
describe('the sentence of a rule', () => {
  it('has a gap for each value, and keeps a gap it does not know as written', () => {
    expect(pieces(rule).map((piece) => (piece.kind === 'text' ? piece.text : `[${piece.param.name}]`))).toEqual(['ADX ', '[length]', ' is at least ', '[min]', ', ', '[di]', ' ', '{other}'])
  })
})
describe('a typed value', () => {
  it('is a whole number inside the bounds of an int, and nothing else', () => {
    expect(typedValue(length, ' 50 ')).toBe(50)
    expect(['51', '1', '14.5', '1e1', '', 'x'].map((text) => typedValue(length, text))).toEqual([null, null, null, null, null, null])
  })
  it('stays the decimal text inside the bounds of a decimal, compared exactly', () => {
    expect(typedValue(level, '100.000')).toBe('100.000')
    expect(typedValue(level, '0.5')).toBe('0.5')
    expect(['100.000001', '-0.1', '1,5', '.5'].map((text) => typedValue(level, text))).toEqual([null, null, null, null])
  })
  it('is one of the keys of a choice', () => {
    expect(typedValue(side, 'plus')).toBe('plus')
    expect(typedValue(side, '+DI on top')).toBeNull()
  })
  it('says the bounds', () => {
    expect([length, level, side].map(boundsText)).toEqual(['A whole number from 2 to 50.', 'A number from 0 to 100.', 'One of the choices.'])
  })
})
describe('what keeps a draft from being sent', () => {
  it('counts each value outside its bounds and each condition the catalogue does not know, at any depth', () => {
    expect(unfit({ group: 'ALL', members: [condition] }, [rule])).toBe(0)
    const tree: ConditionGroup = { group: 'ALL', members: [{ ...condition, length: '51' }, { group: 'NOT', members: [{ ...condition, min: 'x', di: 'none' }, { ...condition, type: 'gone' }] }] }
    expect(unfit(tree, [rule])).toBe(4)
  })
})
