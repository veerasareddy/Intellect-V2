import { describe, expect, it } from 'vitest'
import contract from '@/contract/types.ts?raw'
import { exitView } from './exits'

/** The exit reasons as the contract lists them, read from its file, so that a new one is met here. */
const REASONS = [...(/ exit_reason: ((?:"[A-Z_]+" \| )+)null/.exec(contract)?.[1] ?? '').matchAll(/[A-Z_]+/g)].map((m) => m[0])

describe('exitView', () => {
  it('names every exit reason of the contract by its own name', () => {
    expect(REASONS.length).toBeGreaterThanOrEqual(12)
    const names = REASONS.map((reason) => exitView(reason).label)
    expect(new Set(names).size).toBe(REASONS.length)
    expect(exitView('FILL_PROTECTION').label).toBe('Target')
    expect(exitView('TIME_STOP_PROFIT_LOCK').label).toBe('Profit lock at the time stop')
    // A name of its own is not the name of a family.
    for (const reason of REASONS) expect(['Stop', 'Shield', 'End of day', 'Time limit'], reason).not.toContain(exitView(reason).label)
  })
  it('names the reasons the engine uses', () => {
    expect(exitView('TARGET')).toEqual({ icon: '✅', label: 'Target' })
    expect(exitView('OWNER_FLATTEN').label).toBe('Closed by owner')
  })
  it('recognises a family of reasons by its name', () => {
    expect(exitView('RAPID_SHIELD_HARD_STOP').label).toBe('Stop')
    expect(exitView('DAY_SHIELD_CLOSE').label).toBe('Shield')
    expect(exitView('EOD_FORCE_CLOSE').label).toBe('End of day')
  })
  it('shows a reason it does not know in words, and says when none was recorded', () => {
    expect(exitView('LATE_FILL_WATCH').label).toBe('Late fill watch')
    expect(exitView(null)).toEqual({ icon: '—', label: 'Not recorded' })
    expect(exitView('').label).toBe('Not recorded')
  })
})
