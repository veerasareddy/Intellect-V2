import { describe, expect, it } from 'vitest'
import { dateWritten, percentDown, percentWritten, plainWord, signedWritten, written } from './decimal'

describe('how a decimal of the engine is written', () => {
  it('groups, keeps the places and uses a true minus sign', () => {
    expect(written('5971.43')).toBe('5,971.43')
    expect(written('7349', 0)).toBe('7,349')
    expect(written('-32.1', 3)).toBe('\u221232.100')
  })
  it('writes a missing value as a dash, never as zero', () => {
    for (const text of [written(null), signedWritten(null), percentWritten(null), percentDown(null)]) expect(text).toBe('—')
  })
  it('signs a change and writes a share as a percentage', () => {
    expect(signedWritten('15.77')).toBe('+15.77')
    expect(signedWritten('-0.49')).toBe('\u22120.49')
    expect(signedWritten('0')).toBe('0.00')
    expect(percentWritten('0.1552')).toBe('15.5%')
    expect(percentWritten('0.002633', 2)).toBe('0.26%')
  })
  it('never writes a share up to 100 percent', () => {
    expect(percentDown('1.00')).toBe('100%')
    expect(percentDown('1')).toBe('100%')
    expect(percentDown('0.999999')).toBe('99.99%')
    expect(percentDown('0.996')).toBe('99.6%')
    expect(percentDown('0.57')).toBe('57%')
    expect(percentDown('0.0005')).toBe('0.05%')
    expect(percentDown('0.00')).toBe('0%')
  })
  it('writes a date and a word of the engine in plain letters', () => {
    expect(dateWritten('20270310')).toBe('2027-03-10')
    expect(dateWritten('weekly')).toBe('weekly')
    expect(plainWord('VENDOR_UNAVAILABLE')).toBe('vendor unavailable')
  })
})
