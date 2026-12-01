import { describe, expect, it } from 'vitest'
import { checkOwnerForm } from './ownerForm'
describe('checkOwnerForm', () => {
  it('requires a reason of at least five characters, ignoring spaces around it', () => {
    expect(checkOwnerForm('WITHDRAWAL', '10', 'abcd').ok).toBe(false)
    expect(checkOwnerForm('WITHDRAWAL', '10', '   abcd   ').ok).toBe(false)
    expect(checkOwnerForm('WITHDRAWAL', '10', ' abcde ')).toEqual({ ok: true, amount: '10', reason: 'abcde' })
  })
  it('accepts a withdrawal only as a positive amount in cents', () => {
    for (const bad of ['', '0', '0.00', '-5', 'abc', '1e3', '1.234', '1,000', '.5']) expect(checkOwnerForm('WITHDRAWAL', bad, 'monthly draw').ok).toBe(false)
    for (const good of ['5', '5.5', '5.55', '1000']) expect(checkOwnerForm('WITHDRAWAL', good, 'monthly draw').ok).toBe(true)
  })
  it('accepts an adjustment as a signed, non-zero amount', () => {
    expect(checkOwnerForm('MANUAL_ADJUST', '-12.50', 'fee correction')).toEqual({ ok: true, amount: '-12.50', reason: 'fee correction' })
    expect(checkOwnerForm('REPAIR', '3', 'repair drift').ok).toBe(true)
    expect(checkOwnerForm('REPAIR', '-0', 'repair drift').ok).toBe(false)
    expect(checkOwnerForm('REPAIR', '+3', 'repair drift').ok).toBe(false)
  })
  it('needs no amount for a reset, but still needs the reason', () => {
    expect(checkOwnerForm('RESET', '', 'start over')).toEqual({ ok: true, amount: '', reason: 'start over' })
    expect(checkOwnerForm('RESET', '', 'no').ok).toBe(false)
  })
})
