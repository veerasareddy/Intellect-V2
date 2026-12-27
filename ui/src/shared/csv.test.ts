import { describe, expect, it } from 'vitest'
import { toCsv } from './csv'
describe('toCsv', () => {
  it('writes a header and rows, and a missing value as an empty cell', () => {
    expect(toCsv(['a', 'b'], [[1, 'x'], [null, undefined]])).toBe('a,b\r\n1,x\r\n,\r\n')
  })
  it('quotes commas, quotes and line breaks', () => {
    expect(toCsv(['t'], [['a,b'], ['say "hi"'], ['one\ntwo']])).toBe('t\r\n"a,b"\r\n"say ""hi"""\r\n"one\ntwo"\r\n')
  })
  it('keeps a formula-looking text a text', () => {
    expect(toCsv(['n'], [['=SUM(A1)'], ['+1'], ['-2x'], ['@cmd']])).toBe("n\r\n'=SUM(A1)\r\n'+1\r\n'-2x\r\n'@cmd\r\n")
  })
  it('leaves a plain decimal that the engine wrote as text a number, and guards the rest', () => {
    expect(toCsv(['pnl'], [['-40.00'], ['-7']])).toBe('pnl\r\n-40.00\r\n-7\r\n')
    expect(toCsv(['n'], [['-1+1'], ['-4.'], ['-.5'], ['+4.00'], ['-1\r']])).toBe("n\r\n'-1+1\r\n'-4.\r\n'-.5\r\n'+4.00\r\n\"'-1\r\"\r\n")
  })
  it('does not alter a negative number', () => {
    expect(toCsv(['pnl'], [[-975.2]])).toBe('pnl\r\n-975.2\r\n')
  })
})
