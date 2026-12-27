import { describe, expect, it } from 'vitest'
import { sessionLeft } from './session'
describe('time left in the session', () => {
  it('reads hours and minutes, then minutes and seconds, then closed', () => {
    expect(sessionLeft(18_540)).toBe('5h 09m')
    expect(sessionLeft(2_530)).toBe('42m 10s')
    expect(sessionLeft(59)).toBe('0m 59s')
    expect(sessionLeft(0)).toBe('closed')
    expect(sessionLeft(-5)).toBe('closed')
  })
})
