import { describe, expect, it } from 'vitest'
import type { ReadyItem } from './readiness'
import { scopeOf, verdictOf, type VerdictInput } from './verdict'
const item = (label: string, tone: ReadyItem['tone'], text = 'Ready'): ReadyItem => ({ label, tone, text })
const ok: VerdictInput = { items: [item('Price', 'ready'), item('ES Chain', 'ready'), item('SPX Bars', 'ready'), item('0DTE Flow', 'ready')], running: true, brokerConnected: true, unprotected: 0, holds: [] }
describe('the verdict at the top of the Dashboard (REQ-UI-011)', () => {
  it('is safe when every feed, the runtime, the broker and the positions are known and ready', () => {
    expect(verdictOf(ok)).toEqual({ kind: 'SAFE', headline: 'SAFE TO TRADE', lead: 'Every feed, broker and check that entries need is ready.', blockers: [], attention: [] })
  })
  it('is never safe while the top bar holds anything up', () => {
    const hold = { label: 'Kill switch', text: 'on: exits and cancels still work', scope: 'every new entry' }
    expect(verdictOf({ ...ok, holds: [hold] })).toMatchObject({ kind: 'NOT_SAFE', blockers: [hold] })
    expect(verdictOf({ ...ok, items: [item('Market', 'closed')], holds: [hold] }).kind).toBe('NOT_SAFE')
  })
  it('names each thing that holds up entries, with what it holds up', () => {
    const v = verdictOf({ ...ok, items: [item('Price', 'ready'), item('SPX Bars', 'loading', '71% (~12m)'), item('ES Chain', 'failed', 'No data')] })
    expect(v.kind).toBe('NOT_SAFE')
    expect(v.lead).toBe('2 things hold up new entries:')
    expect(v.blockers).toEqual([{ label: 'SPX Bars', text: '71% (~12m)', scope: 'entries on SPX' }, { label: 'ES Chain', text: 'No data', scope: 'entries on ES' }])
  })
  it('says one thing in the singular', () => { expect(verdictOf({ ...ok, items: [item('Price', 'failed', 'No data')] }).lead).toBe('One thing holds up new entries:') })
  it('is not safe with the runtime stopped or the broker not connected, and says what each holds up', () => {
    expect(verdictOf({ ...ok, running: false }).blockers[0]).toEqual({ label: 'Runtime', text: 'stopped', scope: 'everything' })
    expect(verdictOf({ ...ok, brokerConnected: false }).blockers[0]).toEqual({ label: 'Broker', text: 'not connected', scope: 'every order' })
  })
  it('never calls it safe while the positions are not known', () => {
    const v = verdictOf({ ...ok, unprotected: null })
    expect(v.kind).toBe('NOT_SAFE')
    expect(v.blockers).toEqual([{ label: 'Positions', text: 'not known yet', scope: 'every new entry' }])
  })
  it('is closed, not unsafe, when the only thing is the market being shut', () => {
    const v = verdictOf({ ...ok, items: [item('Price', 'ready'), item('ES Chain', 'closed', 'Outside RTH')] })
    expect(v).toMatchObject({ kind: 'CLOSED', headline: 'MARKET CLOSED', blockers: [] })
  })
  it('does not let the 0DTE flow decide: it is context, not a feed entries need', () => {
    expect(verdictOf({ ...ok, items: [item('Price', 'ready'), item('0DTE Flow', 'loading', 'Warming (3)')] }).kind).toBe('SAFE')
  })
  it('still says not safe when something is closed and something else fails', () => {
    expect(verdictOf({ ...ok, items: [item('ES Chain', 'closed'), item('SPX Bars', 'error')] }).kind).toBe('NOT_SAFE')
  })
})
describe('what needs attention without holding up entries', () => {
  it('says how many open positions have no protective order, and keeps the verdict as it is', () => {
    expect(verdictOf({ ...ok, unprotected: 1 })).toMatchObject({ kind: 'SAFE', attention: ['1 open position has no protective order'] })
    expect(verdictOf({ ...ok, unprotected: 2 }).attention).toEqual(['2 open positions have no protective order'])
  })
  it('says nothing needs attention before the positions are heard, and nothing when all are covered', () => {
    expect(verdictOf({ ...ok, unprotected: null }).attention).toEqual([])
    expect(verdictOf(ok).attention).toEqual([])
  })
  it('keeps the attention when entries are blocked too', () => {
    expect(verdictOf({ ...ok, running: false, unprotected: 1 })).toMatchObject({ kind: 'NOT_SAFE', attention: ['1 open position has no protective order'] })
  })
})
describe('what a feed holds up', () => {
  it('is the instrument\'s entries for an instrument feed, and every entry for the price feed', () => {
    expect(scopeOf('SPX Bars')).toBe('entries on SPX')
    expect(scopeOf('QQQ Chain')).toBe('entries on QQQ')
    expect(scopeOf('Price')).toBe('every entry')
  })
})
