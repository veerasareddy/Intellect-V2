import { describe, expect, it } from 'vitest'
import { exitView } from './exits'
describe('exitView', () => {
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
