import { describe, expect, it } from 'vitest'
import { protectionBadge, protectionPlace } from './protection'
interface Row { policy: string; entry_working: boolean; protection: { state: string; required: number; working: number }; shield: unknown }
interface Overrides extends Partial<Omit<Row, 'protection'>> { protection?: Partial<Row['protection']> }
const row = (over: Overrides): Row => ({
  policy: 'SYSTEM_MANAGED', entry_working: false, shield: null, ...over,
  protection: { state: 'NONE', required: 3, working: 0, ...over.protection },
})
describe('protection badge (REQ-UI-026)', () => {
  it('says covered, with how many contracts', () => {
    expect(protectionBadge(row({ protection: { state: 'COVERED', working: 3 } }))).toMatchObject({ text: 'Covered', tone: 'good' })
  })
  it('says partial n of m, and how many are unprotected', () => {
    const badge = protectionBadge(row({ protection: { state: 'GAP', working: 2 } }))
    expect(badge.text).toBe('Partial 2/3')
    expect(badge.detail).toContain('1 contracts have no protective order')
  })
  it('says none, with the reason: owner-managed, entry still filling, or a real gap', () => {
    expect(protectionBadge(row({ policy: 'USER_MANAGED' }))).toMatchObject({ text: 'None', tone: 'muted' })
    expect(protectionBadge(row({ entry_working: true }))).toMatchObject({ text: 'None yet', tone: 'warn' })
    expect(protectionBadge(row({}))).toMatchObject({ text: 'None', tone: 'bad' })
  })
  it('flags over-coverage and shows placing and exiting', () => {
    expect(protectionBadge(row({ protection: { state: 'OVER', working: 4 } })).tone).toBe('bad')
    expect(protectionBadge(row({ protection: { state: 'PLACING' } })).text).toBe('Placing')
    expect(protectionBadge(row({ protection: { state: 'EXIT_MODE' } })).text).toBe('Exiting')
  })
  it('says where protection lives: the target at the broker, the shield in the engine', () => {
    const shield = { name: 'DAY', state: 'ARMED', next_rule: 'time stop', eta_s: 60, profit_locked: false, hard_stop_px: 1, ladder_rung: null }
    expect(protectionPlace(row({ protection: { working: 3 }, shield }))).toEqual(['target rests at the broker', 'shield runs in the engine and stops if this machine sleeps'])
    expect(protectionPlace(row({}))).toEqual([])
  })
})
