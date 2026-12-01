import { describe, expect, it } from 'vitest'
import type { ScannerGroup } from '@/data/studio'
import { where } from './where'
const c = { type: 'x', on: 'SPX', frame: '5m', params: {} }
const root: ScannerGroup = { op: 'ALL', items: [c, { op: 'ANY', items: [c, c] }, c, { op: 'NOT', items: [c] }] }
describe('saying where a problem is', () => {
  it('numbers conditions and groups separately, as the owner counts them', () => {
    expect(where(root, [0])).toBe('Condition 1')
    expect(where(root, [2])).toBe('Condition 2')
    expect(where(root, [1])).toBe('Group 1')
    expect(where(root, [3])).toBe('Group 2')
    expect(where(root, [1, 1])).toBe('Group 1 › Condition 2')
  })
  it('names the whole scanner when there is no path', () => {
    expect(where(root, [])).toBe('The scanner')
  })
})
