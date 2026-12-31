// The changes of a condition tree, and a new condition from its row of the catalogue.
import { describe, expect, it } from 'vitest'
import type { CatalogueRule, ConditionGroup } from '@/contract/types'
import { added, EMPTY, framesOf, fresh, removed, withJoin, withPlace, withValue } from './tree'
const rule: CatalogueRule = {
  type: 'adx_threshold', label: 'ADX at least', family: 'Stochastic and ADX', sentence: 'ADX {length} is at least {min}, {di}',
  params: [
    { name: 'length', label: 'Length', value_type: { int: { min: 2, max: 50, default: 14 } } },
    { name: 'min', label: 'Level', value_type: { decimal: { min: '0', max: '100', default: '20' } } },
    { name: 'di', label: 'Side', value_type: { choice: { options: [{ key: 'any', text: 'either direction' }], default: 'any' } } },
  ],
  inputs: [{ look_at: 'SPX', time_frames: ['5m', '15m'] }, { look_at: 'OPTION_STRIKE', time_frames: ['2m'] }],
  relations: [], warmup_bars: 100, semantics: 's', since: 1,
}
const condition = { type: 'adx_threshold', look_at: 'SPX', time_frame: '5m', length: 14, min: '20', di: 'any' } as const
const nested: ConditionGroup = { group: 'ALL', members: [condition, { group: 'ANY', members: [condition] }] }
describe('a new condition', () => {
  it('has the default of each value, and looks at what the scanner trades where the rule may', () => {
    expect(fresh(rule, 'SPX')).toEqual(condition)
  })
  it('looks at the first thing the rule may look at where it may not look at that', () => {
    expect(fresh({ ...rule, inputs: [{ look_at: 'OPTION_STRIKE', time_frames: ['2m'] }] }, 'SPY')).toMatchObject({ look_at: 'OPTION_STRIKE', time_frame: '2m' })
    expect(fresh(rule, null)).toMatchObject({ look_at: 'SPX', time_frame: '5m' })
  })
  it('is not made of a rule that may look at nothing', () => {
    expect(fresh({ ...rule, inputs: [] }, 'SPX')).toBeNull()
  })
  it('offers the time frames of what it looks at, and none of what the rule may not look at', () => {
    expect(framesOf(rule, 'OPTION_STRIKE')).toEqual(['2m'])
    expect(framesOf(rule, 'VIX')).toEqual([])
  })
})
describe('a change of the tree', () => {
  it('adds at the end of the group it names, at any depth', () => {
    expect(added(EMPTY, [], condition)).toEqual({ group: 'ALL', members: [condition] })
    expect(added(nested, [1], EMPTY).members[1]).toEqual({ group: 'ANY', members: [condition, EMPTY] })
  })
  it('takes out the member it names, and never the top group', () => {
    expect(removed(nested, [1, 0]).members[1]).toEqual({ group: 'ANY', members: [] })
    expect(removed(nested, [0]).members).toHaveLength(1)
    expect(removed(nested, [])).toEqual(nested)
  })
  it('changes the join of a group, a value, and what a condition looks at, and leaves the rest as it was', () => {
    expect(withJoin(nested, [1], 'NOT').members[1]).toMatchObject({ group: 'NOT' })
    const valued = withValue(nested, [1, 0], 'length', 21)
    expect(valued.members[1]).toEqual({ group: 'ANY', members: [{ ...condition, length: 21 }] })
    expect(valued.members[0]).toBe(condition)
    expect(withPlace(nested, [0], 'OPTION_STRIKE', '2m').members[0]).toMatchObject({ look_at: 'OPTION_STRIKE', time_frame: '2m', length: 14 })
  })
  it('changes no condition where a path names a group, and no group where it names a condition', () => {
    expect(withValue(nested, [1], 'length', 3)).toEqual(nested)
    expect(withJoin(nested, [0], 'ANY')).toEqual(nested)
    expect(added(nested, [0], condition)).toEqual(nested)
  })
})
