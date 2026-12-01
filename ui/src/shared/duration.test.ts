import { describe, expect, it } from 'vitest'
import { formatHold } from './duration'
describe('formatHold', () => {
  it('shows minutes and seconds under an hour, always both', () => {
    expect([formatHold(0), formatHold(35), formatHold(125), formatHold(899.6)]).toEqual(['0m 0s', '0m 35s', '2m 5s', '15m 0s'])
  })
  it('adds hours above an hour', () => {
    expect(formatHold(3849)).toBe('1h 4m 9s')
  })
  it('shows a dash when unknown or negative', () => {
    expect([formatHold(null), formatHold(undefined), formatHold(-1)]).toEqual(['—', '—', '—'])
  })
})
