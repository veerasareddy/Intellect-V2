import { describe, expect, it } from 'vitest'
import type { CatalogueRule, ScannerGroup } from '@/data/studio'
import { addItem, countConditions, duplicateAt, emptyRoot, looksAtStrike, moveItem, newCondition, nodeAt, removeAt, setOp, setParam, setWhere } from './tree'
import { pieces, warmup } from './sentence'
const rule: CatalogueRule = {
  type: 'ema_cross', label: 'EMA crosses EMA', category: 'Trend', sentence: 'EMA {fast} crosses {direction} EMA {slow}', semantics: '', sources: ['instrument', 'vix', 'strike'], warmup_base: 1, warmup_add: ['slow'],
  params: [{ key: 'fast', label: 'Fast EMA', kind: 'int', default: 8 }, { key: 'slow', label: 'Slow EMA', kind: 'int', default: 21 }, { key: 'direction', label: 'Direction', kind: 'enum', default: 'above', options: [{ value: 'above', label: 'above' }, { value: 'below', label: 'below' }] }],
}
const a = newCondition({ ...rule, type: 'a' }, 'SPX', '5m'), b = newCondition({ ...rule, type: 'b' }, 'SPX', '5m'), c = newCondition({ ...rule, type: 'c' }, 'STRIKE', '2m')
const tree = (): ScannerGroup => ({ op: 'ALL', items: [a, { op: 'ANY', items: [b, c] }] })
const type = (g: ScannerGroup, path: number[]): string | undefined => { const n = nodeAt(g, path); return n !== null && 'type' in n ? n.type : undefined }
describe('editing the tree of conditions', () => {
  it('makes a condition with every setting at the catalogue default', () => {
    expect(newCondition(rule, 'VIX', '15m')).toEqual({ type: 'ema_cross', on: 'VIX', frame: '15m', params: { fast: 8, slow: 21, direction: 'above' } })
  })
  it('adds to the end of the root or of a nested group, leaving the old tree as it was', () => {
    const before = tree()
    const next = addItem(addItem(before, [], a), [1], b)
    expect(next.items).toHaveLength(3)
    expect(countConditions(next)).toBe(5)
    expect(countConditions(before)).toBe(3)
    expect(addItem(emptyRoot(), [], a).items).toEqual([a])
  })
  it('removes a condition or a whole group, and never the root', () => {
    expect(countConditions(removeAt(tree(), [1, 0]))).toBe(2)
    expect(removeAt(tree(), [1]).items).toEqual([a])
    expect(removeAt(tree(), [])).toEqual(tree())
  })
  it('moves a condition up or down inside its group and no further', () => {
    expect(type(moveItem(tree(), [1, 0], 1), [1, 0])).toBe('c')
    expect(type(moveItem(tree(), [1, 1], -1), [1, 0])).toBe('c')
    expect(moveItem(tree(), [1, 0], -1)).toEqual(tree())
    expect(moveItem(tree(), [1, 1], 1)).toEqual(tree())
  })
  it('duplicates a condition right after itself, as a copy that can be changed on its own', () => {
    const next = duplicateAt(tree(), [0])
    expect(next.items).toHaveLength(3)
    const changed = setParam(next, [1], 'fast', 5)
    expect(nodeAt(changed, [0])).toEqual(a)
    expect(nodeAt(changed, [1])).toMatchObject({ params: { fast: 5 } })
  })
  it('changes one setting, and a group\'s ALL, ANY or NOT, without touching anything else', () => {
    expect(nodeAt(setParam(tree(), [1, 1], 'slow', 50), [1, 1])).toMatchObject({ params: { slow: 50, fast: 8 } })
    expect(setOp(tree(), [1], 'NOT').items[1]).toMatchObject({ op: 'NOT' })
    expect(setOp(tree(), [], 'ANY').op).toBe('ANY')
    expect(setParam(tree(), [1], 'x', 1)).toEqual(tree())
  })
})
describe('what a condition looks at', () => {
  it('changes the source and the time frame of one condition and nothing else', () => {
    const next = setWhere(tree(), [0], 'VIX', '15m')
    expect(nodeAt(next, [0])).toMatchObject({ on: 'VIX', frame: '15m', params: { fast: 8 } })
    expect(nodeAt(next, [1, 0])).toEqual(b)
    expect(setWhere(tree(), [1], 'VIX', '1m')).toEqual(tree())
  })
  it('knows whether any condition, however deep, looks at the option strike', () => {
    expect(looksAtStrike(tree(), 'STRIKE')).toBe(true)
    expect(looksAtStrike(removeAt(tree(), [1, 1]), 'STRIKE')).toBe(false)
  })
})
describe('a condition as a sentence with its settings inside it', () => {
  it('cuts the sentence into words and settings, in order', () => {
    expect(pieces(rule).map((p) => (p.kind === 'text' ? p.text : `{${p.param.key}}`))).toEqual(['EMA ', '{fast}', ' crosses ', '{direction}', ' EMA ', '{slow}'])
  })
  it('keeps a brace that names no setting as plain text', () => {
    expect(pieces({ ...rule, sentence: 'EMA {nothing}' }).map((p) => p.kind)).toEqual(['text', 'text'])
  })
  it('works out the bars a condition needs from its own settings', () => {
    expect(warmup(rule, { slow: 21 })).toBe(22)
    expect(warmup(rule, { slow: 50 })).toBe(51)
  })
})
