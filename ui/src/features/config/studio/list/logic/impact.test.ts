// What an archive affects, as the page words it from the engine's answer.
import { describe, expect, it } from 'vitest'
import type { ArchiveImpact } from '@/contract/types'
import { blocked, impactLines } from './impact'

const using = (state: ArchiveImpact['referenced_by'][number]['state']) => ({ id: 's', name: 'S', state, in_force_version: 1 })
const impact = (more: Partial<ArchiveImpact> = {}): ArchiveImpact => ({
  id: 'a', kind: 'SCANNER', state: 'ACTIVE', version: 2, referenced_by: [], alert_routes: [], open: { open_trades: 0, working_orders: 0 }, history_kept: { decisions: 3, trades: 1, versions: 2 }, ...more,
})

describe('an archive', () => {
  it('of a scanner is held back by a strategy that is on or paused, and by no other', () => {
    for (const state of ['ACTIVE', 'PAUSED'] as const) expect(blocked(impact({ referenced_by: [using(state)] }))).toBe(true)
    for (const state of ['DRAFT', 'ARCHIVED'] as const) expect(blocked(impact({ referenced_by: [using(state)] }))).toBe(false)
    expect(blocked(impact())).toBe(false)
    expect(blocked(impact({ kind: 'STRATEGY', referenced_by: [using('ACTIVE')] }))).toBe(false)
  })

  it('says who listens and what to do with them', () => {
    expect(impactLines(impact({ referenced_by: [using('PAUSED')] }))).toContain('These strategies listen to it: S (Paused). Archive them first.')
    expect(impactLines(impact({ referenced_by: [using('DRAFT')] }))).toContain('Also named by: S (Draft).')
  })

  it('says of a strategy that an unfilled entry is cancelled, its open trades and its working orders each as told', () => {
    const lines = impactLines(impact({ kind: 'STRATEGY', open: { open_trades: 1, working_orders: 2 } }))
    expect(lines).toEqual([
      'An entry that is not filled yet is cancelled.',
      '1 open trade and 2 working orders now. An open trade keeps its protection and finishes under the version it entered with.',
      'Kept for you: every version, 3 decisions and 1 trade.',
    ])
  })
})
