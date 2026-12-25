import { describe, expect, it } from 'vitest'
import { formatVersionLabel } from './version'

describe('formatVersionLabel', () => {
  it('shows the backend version with a single v', () => {
    expect(formatVersionLabel('v1.2.523')).toBe('v1.2.523')
    expect(formatVersionLabel('1.2.523')).toBe('v1.2.523')
  })

  it('shows nothing while the version is unknown', () => {
    expect(formatVersionLabel(undefined)).toBe('')
    expect(formatVersionLabel(null)).toBe('')
    expect(formatVersionLabel('  ')).toBe('')
    expect(formatVersionLabel('unknown')).toBe('') // a build that was not given its version
  })
})
