import { describe, expect, it } from 'vitest'
import { compared, isWhole, powerOf, shifted } from './decimal'
describe('a decimal text moved by a power of ten', () => {
  it.each([
    ['0.200000', 2, '20'], ['0.25', 2, '25'], ['1.5', 0, '1.5'], ['2000', -3, '2'], ['2500', -3, '2.5'], ['0.05', 2, '5'],
    ['20', -2, '0.2'], ['2.5', 3, '2500'], ['0', 2, '0'], ['-0.10', 2, '-10'], ['1000.00', 0, '1000'], ['7', -3, '0.007'],
  ])('%s by %d is %s', (text, by, expected) => { expect(shifted(text, by)).toBe(expected) })
  it('gives nothing for a text that is no decimal, and never reads an exponent or a comma', () => {
    for (const bad of ['', 'x', '1e3', '1,5', '.5', '5.', '--1']) expect(shifted(bad, 1)).toBeNull()
  })
  it('keeps the digits of a number a float cannot hold', () => {
    expect(shifted('0.123456789012345678', 2)).toBe('12.3456789012345678')
    expect(shifted('9007199254740993', -1)).toBe('900719925474099.3')
  })
})
describe('the power of ten of a factor', () => {
  it.each([['1', 0], ['100', 2], ['0.001', -3], ['0.1', -1], ['10', 1], ['1.00', 0], ['100.00', 2], ['0.0010', -3]])('%s is %d', (factor, power) => { expect(powerOf(factor)).toBe(power) })
  it.each(['2', '0.5', '110', '', '0.0', '1.5', '200.00', 'x'])('%s is none', (factor) => { expect(powerOf(factor)).toBeNull() })
})
describe('two decimals compared as digits', () => {
  it('says below, equal and above, with signs and trailing zeros', () => {
    expect(compared('2', '3')).toBe(-1)
    expect(compared('0.10', '0.1')).toBe(0)
    expect(compared('-1', '-2')).toBe(1)
    expect(compared('-0.5', '0.5')).toBe(-1)
    expect(compared('9007199254740993', '9007199254740992')).toBe(1)
  })
  it('says nothing of a text that is no decimal', () => {
    expect(compared('x', '1')).toBeNull()
    expect(compared('1', '')).toBeNull()
  })
  it('knows a whole number from one with places', () => {
    expect(isWhole('12')).toBe(true)
    expect(isWhole('12.000')).toBe(true)
    expect(isWhole('12.5')).toBe(false)
    expect(isWhole('x')).toBe(false)
  })
})
