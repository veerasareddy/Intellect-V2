import { describe, expect, it } from 'vitest'
import type { DefinitionRow } from '@/contract/types'
import { draftWaits, isFinishing, nameParts, plainName, rowNotes, sharedNames, shownRows, standing, tabCount } from './view'

const row = (id: string, state: DefinitionRow['state'], more: Partial<DefinitionRow> = {}): DefinitionRow => ({
  id, kind: 'SCANNER', name: `name ${id}`, state, version: 1, draft_version: null, live_approved: null, open_trades: null, sentence: `says ${id}`, problem: null, ...more,
})
const rows = [row('d', 'DRAFT'), row('z', 'ARCHIVED'), row('p', 'PAUSED'), row('a', 'ACTIVE'), row('s', 'ACTIVE', { kind: 'STRATEGY' })]
const ids = (found: readonly DefinitionRow[]) => found.map((d) => d.id).join('')

describe('the shown rows', () => {
  it('are of one kind, those that are on first and the archived last', () => {
    expect(ids(shownRows(rows, 'SCANNER', 'ALL', ''))).toBe('apdz')
    expect(ids(shownRows(rows, 'STRATEGY', 'ALL', ''))).toBe('s')
  })
  it('are those of the chosen state', () => {
    for (const [show, id] of [['ACTIVE', 'a'], ['PAUSED', 'p'], ['DRAFT', 'd'], ['ARCHIVED', 'z']] as const) expect(ids(shownRows(rows, 'SCANNER', show, ''))).toBe(id)
  })
  it('are found by name, sentence or id', () => {
    expect(ids(shownRows(rows, 'SCANNER', 'ALL', ' NAME P '))).toBe('p')
    expect(ids(shownRows(rows, 'SCANNER', 'ALL', 'says d'))).toBe('d')
    expect(ids(shownRows([row('qq', 'DRAFT', { name: 'x', sentence: 'y' })], 'SCANNER', 'ALL', 'qq'))).toBe('qq')
  })
  it('count on a tab what is not archived, and nothing before the list is there', () => {
    expect(tabCount(rows, 'SCANNER')).toBe('3')
    expect(tabCount(null, 'SCANNER')).toBe('—')
  })
  it('say that a draft waits beside what is not itself a draft', () => {
    expect(draftWaits(row('a', 'ACTIVE', { draft_version: 3 }))).toBe(true)
    expect(draftWaits(row('a', 'DRAFT', { draft_version: 3 }))).toBe(false)
    expect(draftWaits(row('a', 'PAUSED'))).toBe(false)
  })
  it('know the names that more than one has, over both kinds', () => {
    expect([...sharedNames([row('a', 'DRAFT', { name: 'x' }), row('b', 'DRAFT', { name: 'x ', kind: 'STRATEGY' }), row('c', 'DRAFT', { name: 'y' })])]).toEqual(['x'])
  })
})

describe('what still runs', () => {
  const strategy = (state: DefinitionRow['state'], open: number | null, more: Partial<DefinitionRow> = {}) => row('s', state, { kind: 'STRATEGY', open_trades: open, ...more })

  it('is told of a strategy that is off or put away, and of no other', () => {
    for (const state of ['PAUSED', 'ARCHIVED'] as const) {
      expect(isFinishing(strategy(state, 2))).toBe(true)
      expect(rowNotes(strategy(state, 2), new Set())).toBe('Finishing 2 open trades')
      expect(standing(strategy(state, 1))).toBe('Finishing 1 open trade')
      expect(rowNotes(strategy(state, 0), new Set())).toBe('')
      expect(standing(strategy(state, 0))).toBe('Open trades: 0')
      expect(rowNotes(strategy(state, null), new Set())).toBe('Open trades: —')
      expect(standing(strategy(state, null))).toBe('Open trades: —')
    }
    for (const d of [strategy('ACTIVE', 2), strategy('DRAFT', 2), row('a', 'PAUSED', { open_trades: 2 })]) {
      expect(isFinishing(d)).toBe(false)
      expect(`${rowNotes(d, new Set())}${standing(d)}`).toBe('')
    }
  })
  it('stands beside the id of a shared name, the dry run and a waiting draft', () => {
    const d = strategy('PAUSED', 1, { live_approved: false, draft_version: 3 })
    expect(rowNotes(d, new Set(['name s']))).toBe('id s · DRY RUN ONLY · Finishing 1 open trade')
    expect(standing(d)).toBe('Finishing 1 open trade · DRY RUN ONLY · A draft waits beside it')
  })
})

describe('a name', () => {
  const marks = (name: string) => nameParts(name).map((part) => part.mark ?? part.text)
  it('shows a mark for each line break', () => {
    for (const sign of ['\n', '\r', '\v', '\f', '\u0085', '\u2028', '\u2029']) expect(marks(`a${sign}b`)).toEqual(['a', 'line break', 'b'])
  })
  it('shows a mark for each sign that nobody sees or that turns the text around', () => {
    for (const sign of ['\t', '\u0000', '\u200b', '\u200d', '\u202e', '\u2066', '\ufeff', '\u00ad', '\u3164', '\u2800']) expect(marks(`a${sign}b`)).toEqual(['a', 'invisible sign', 'b'])
  })
  it('leaves an ordinary name, its spaces and its pictures alone', () => {
    for (const name of ['SPX calls, 2 min', 'café — ünd 中文', 'careful ⚠️', 'up 📈', 'by 👩‍💻 and 👩🏽‍💻, 🏳️‍🌈']) expect(marks(name)).toEqual([name])
  })
  it('still marks a joiner that stands between anything else', () => {
    expect(marks('a\u200d📈')).toEqual(['a', 'invisible sign', '📈'])
    expect(marks('📈\u200da')).toEqual(['📈', 'invisible sign', 'a'])
  })
  it('has the same marks in words where only plain text can stand', () => {
    expect(plainName('a\nb\u200bc')).toBe('a [line break] b [invisible sign] c')
  })
})
