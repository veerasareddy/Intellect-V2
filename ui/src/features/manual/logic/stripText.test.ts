import { describe, expect, it } from 'vitest'
import type { PositionRow, WorkingOrder } from '@/data/positions'
import { doneText, wordsFor, type StripAction } from './stripText'
const row = { contract: 'SPX 5950C', trade_id: 'S1', qty: 3 } as PositionRow
const order = (role: string): WorkingOrder => ({ contract: 'SPX 5950C', trade_id: 'S1', side: 'SELL', role }) as WorkingOrder
const counts = { positions: 2, orders: 5, real: false }
describe('strip confirmations (REQ-UI-050)', () => {
  it('says what an exit sells, at market, and that the fill can differ from the bid', () => {
    const w = wordsFor({ kind: 'exit', row }, counts)
    expect(w?.message).toContain('Sell 3 contracts of SPX 5950C (S1) at market')
    expect(w?.message).toContain('can differ from the bid')
    expect(w?.danger).toBe(true)
  })
  it('begins REAL ORDER on a live account, and not otherwise', () => {
    expect(wordsFor({ kind: 'exit', row }, { ...counts, real: true })?.message.startsWith('REAL ORDER. ')).toBe(true)
    expect(wordsFor({ kind: 'exit', row }, counts)?.message.startsWith('REAL ORDER')).toBe(false)
    expect(wordsFor({ kind: 'flatten-all' }, { ...counts, real: true })?.message.startsWith('REAL ORDER. ')).toBe(true)
  })
  it('says that cancel all and close all act on every instrument, with the counts', () => {
    expect(wordsFor({ kind: 'cancel-all' }, counts)?.message).toContain('5 working orders on every instrument')
    expect(wordsFor({ kind: 'flatten-all' }, { ...counts, positions: 1 })?.message).toContain('1 position at market on every instrument')
  })
  it('warns that cancelling a protective target hands the position to the owner', () => {
    expect(wordsFor({ kind: 'cancel', order: order('PROTECT') }, counts)?.message).toContain('hands the position to you')
    expect(wordsFor({ kind: 'cancel', order: order('ENTRY') }, counts)?.message).not.toContain('hands the position')
  })
  it('asks before a quick limit sell, says the engine works the price out, and names the percent', () => {
    const w = wordsFor({ kind: 'sell-above', row, pct: 25 }, counts)
    expect(w?.title).toBe('Sell SPX 5950C at +25%?')
    expect(w?.message).toContain('25% above what it cost')
    expect(w?.message).toContain('puts it on the tick grid')
    expect(wordsFor({ kind: 'sell-above', row, pct: 10 }, { ...counts, real: true })?.message.startsWith('REAL ORDER. ')).toBe(true)
  })
  it('has no confirmation for the commands that have a form, and names every command once done', () => {
    expect(wordsFor({ kind: 'limit', row }, counts)).toBeNull()
    expect(wordsFor({ kind: 'modify', order: order('ENTRY') }, counts)).toBeNull()
    const all: StripAction[] = [{ kind: 'exit', row }, { kind: 'limit', row }, { kind: 'sell-above', row, pct: 10 }, { kind: 'modify', order: order('ENTRY') }, { kind: 'cancel', order: order('ENTRY') }, { kind: 'cancel-all' }, { kind: 'flatten-all' }]
    expect(new Set(all.map(doneText)).size).toBe(7)
  })
})
