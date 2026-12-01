import { describe, expect, it } from 'vitest'
import { parseDataSource } from './source'

describe('parseDataSource', () => {
  it('defaults to the mock when nothing is set', () => {
    expect(parseDataSource(undefined)).toBe('mock')
    expect(parseDataSource('')).toBe('mock')
  })

  it('accepts the two known sources', () => {
    expect(parseDataSource('mock')).toBe('mock')
    expect(parseDataSource('live')).toBe('live')
  })

  it('rejects anything else instead of guessing', () => {
    expect(() => parseDataSource('Mock')).toThrow(/VITE_DATA_SOURCE/)
    expect(() => parseDataSource('paper')).toThrow()
  })
})
