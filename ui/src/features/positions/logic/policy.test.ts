import { describe, expect, it } from 'vitest'
import { CHOICES, needsConfirmation, POLICIES } from './policy'
describe('management policy', () => {
  it('offers three choices and never offers UNRESOLVED', () => {
    expect(CHOICES).toEqual(['SYSTEM_MANAGED', 'PROTECTION_ONLY', 'USER_MANAGED'])
    expect(CHOICES).not.toContain('UNRESOLVED')
  })
  it('explains every policy, including the one that is only a state', () => {
    for (const key of [...CHOICES, 'UNRESOLVED'] as const) expect(POLICIES[key].detail.length).toBeGreaterThan(10)
  })
  it('asks before the owner takes over, and only then', () => {
    expect(needsConfirmation('SYSTEM_MANAGED', 'USER_MANAGED')).toBe(true)
    expect(needsConfirmation('PROTECTION_ONLY', 'USER_MANAGED')).toBe(true)
    expect(needsConfirmation('USER_MANAGED', 'USER_MANAGED')).toBe(false)
    expect(needsConfirmation('USER_MANAGED', 'SYSTEM_MANAGED')).toBe(false)
  })
})
