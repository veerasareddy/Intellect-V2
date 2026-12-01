import { describe, expect, it } from 'vitest'
import type { DefinitionList } from '@/data/studio'
import type { PortfolioTrade } from '@/data/portfolio'
import { lastClosed, runningNow } from './running'
const row = (id: string, kind: 'SCANNER' | 'STRATEGY', state: string) => ({ id, kind, state, name: id, sentence: 's' })
const list = (rows: ReturnType<typeof row>[]): DefinitionList => ({ definitions: rows }) as unknown as DefinitionList
describe('what is running now', () => {
  it('counts the active scanners and strategies, and the paused ones, and ignores retired and drafts in the sentence', () => {
    const r = runningNow(list([row('a', 'SCANNER', 'ACTIVE'), row('b', 'SCANNER', 'ACTIVE'), row('c', 'STRATEGY', 'ACTIVE'), row('d', 'SCANNER', 'PAUSED'), row('e', 'STRATEGY', 'DRAFT'), row('f', 'SCANNER', 'ARCHIVED')]))
    expect(r?.line).toBe('2 scanners and 1 strategy running. 1 is paused.')
    expect(r?.active.map((d) => d.id)).toEqual(['a', 'b', 'c'])
    expect(r).toMatchObject({ paused: 1, drafts: 1 })
  })
  it('says nothing is running, and says many paused in the plural', () => {
    expect(runningNow(list([row('a', 'SCANNER', 'PAUSED'), row('b', 'STRATEGY', 'PAUSED')]))?.line).toBe('Nothing is running. 2 are paused.')
    expect(runningNow(list([]))?.line).toBe('Nothing is running.')
  })
  it('is nothing before the list is heard', () => { expect(runningNow(null)).toBeNull() })
})
describe('the last closed trades', () => {
  const t = (id: string, closed_at: string) => ({ trade_id: id, closed_at }) as PortfolioTrade
  it('are the newest first, five at most, without changing the list given', () => {
    const all = ['2026-11-12T15:00:00Z', '2026-11-12T16:30:00Z', '2026-11-12T14:10:00Z', '2026-11-12T16:00:00Z', '2026-11-12T15:30:00Z', '2026-11-12T13:00:00Z'].map((c, i) => t(`T${String(i)}`, c))
    expect(lastClosed(all).map((x) => x.trade_id)).toEqual(['T1', 'T3', 'T4', 'T0', 'T2'])
    expect(all[0]?.trade_id).toBe('T0')
    expect(lastClosed([], 5)).toEqual([])
  })
})
