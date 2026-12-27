import { describe, expect, it } from 'vitest'
import type { Fact, JournalEvent, Trade } from '@/contract/types'
import { settingName, settingText } from '../story/config'
import { changesAfterEntry, factLines, stepsOf } from '../story/steps'
import { viewOf } from '@/shared/study/engineStudy'
import { stepsFor } from './dissection'
import { accountWords, label, spoken } from './names'
import { namedValue, priceText, took } from './values'
import { valueRows } from './words'

const word = (name: string, value: string): Fact => ({ name, value: { kind: 'TEXT', value } })
const event = (name: string, order: string | null = null, facts: Fact[] = []): JournalEvent =>
  ({ event_id: name, at: '2027-03-10T09:45:00.000-05:00', event: name, trade_id: 't', order_id: order, facts, reject: null })

describe('the words of a value', () => {
  it('names what the engine names in words', () => {
    expect(['nbbo_middle', 'greeks_age_ms', 'limit_px', 'something_new'].map(label)).toEqual(['Middle of bid and ask', 'Age of the Greeks', 'Limit price', 'Something new'])
    expect(['ACKED', 'FLAT_PENDING_FINAL', 'SPX', 'QQQ', 'BUY', 'sample name'].map(spoken)).toEqual(['Acknowledged', 'Closing', 'SPX', 'QQQ', 'Buy', 'sample name'])
    expect(accountWords('sim:paper:••••')).toBe('Simulator, paper account ••••')
    expect(accountWords('one')).toBe('one')
    expect(settingName('lane.x_1.vog.min_bars')).toBe('VOG fewest bars needed')
  })

  it('writes a date, a yes or no, a time of day with its zone, a span and a price', () => {
    expect(namedValue('session_date', '20270310', null)).toBe('2027-03-10')
    expect(namedValue('bypass', false, null)).toBe('no')
    expect(namedValue('last_trade', 1804697040000000000, null)).toBe('11:44:00 ET')
    expect(namedValue('greeks_age_ms', 2000, null)).toBe('2.00 s')
    expect(namedValue('no_go_cooldown_s', 300, null)).toBe('5m 00s')
    expect(namedValue('max_last_bar_age_min', 10, null)).toBe('10 min')
    expect(namedValue('windows', ['09:35-15:30 America/New_York'], null)).toBe('09:35–15:30 ET')
    expect(namedValue('price', '4.70', 'USD')).toBe('$4.70')
    expect(namedValue('loss_per_unit', '470.00', 'USD')).toBe('$470.00')
    expect(namedValue('risk_fraction', '0.01', null)).toBe('1.0%')
    expect(namedValue('plan', 'WM235K', null)).toBe('WM235K')
    expect(settingText('lane.x.wealth_plan', 'WM235K', null)).toBe('WM235K')
    expect(priceText('4.70', null)).toBe('4.70')
    expect([took(40), took(1500)]).toEqual(['40 µs', '2 ms'])
    expect(valueRows({ contract: 'internal', sizing_new: null }, null)).toEqual([['Sizing new', '—']])
    expect(settingText('lane.x.trade_windows', [], null)).toBe('—')
    expect(settingText('lane.x.shield', 'DAY', null)).toBe('Day')
  })

  it('writes the facts of an event with the currency of the trade', () => {
    expect(factLines([{ name: 'px', value: { kind: 'PRICE', value: '4.70' } }, word('account', 'ibkr:paper:••12'), word('execution', 'V1')], 'USD'))
      .toEqual([{ label: 'Price', value: '$4.70' }, { label: 'Account', value: 'IBKR, paper account ••12' }])
  })
})

describe('the steps of a trade', () => {
  const events = [
    event('OrderCreated', 'o-1', [word('role', 'ENTRY')]), event('OrderReplaced', 'o-1'), event('ExecutionConfirmed', 'o-1'),
    event('CommissionReported'), event('TradeStateChanged', null, [word('state', 'FLAT_PENDING_FINAL')]), event('SomethingNew'),
    event('OrderCreated', 'o-2', [word('role', 'PROTECT')]), event('OrderReplaceRequested', 'o-2', [{ name: 'limit_px', value: { kind: 'PRICE', value: '6.00' } }]),
    event('LedgerEntryPosted'),
  ]

  it('never puts an event under the heading of the one before', () => {
    expect(stepsOf(events, null, null).map((s) => s.phase)).toEqual(['entry', 'entry', 'entry', 'records', 'records', 'records', 'protection', 'protection', 'records'])
  })

  it('writes the state of the trade as the list does', () => {
    expect(stepsOf(events, null, null)[4]?.facts).toEqual([{ label: 'State', value: 'Closing' }])
  })

  it('leaves the bookkeeping out of the key steps', () => {
    const key = stepsFor(stepsOf(events, null, null), 'key').map((s) => s.title)
    expect(key).toEqual(['Order created', 'Order changed', 'Fill', 'Something new', 'Order created', 'Change requested'])
  })

  it('lists the changes of orders after the first fill, each with its time, and none from before it', () => {
    expect(changesAfterEntry(events, 'USD').map((s) => [s.title, s.ts, s.facts[0]?.value])).toEqual([['Change requested', '2027-03-10T09:45:00.000-05:00', '$6.00']])
    expect(changesAfterEntry(events.slice(0, 2), 'USD')).toEqual([])
  })
})

describe('the study of a trade', () => {
  it('marks the entry and the exit at their own times and prices', () => {
    const trade = { origin: 'MANUAL', contract: null, other_contract: 'X', qty: '1', opened: '2027-03-10T09:45:00-05:00', closed: '2027-03-10T09:55:00-05:00', entry_px: '3.10', exit_px: '3.80', exit_reason: null, net: null, return_on_premium_pct: null, scanner: null } as Trade
    const view = viewOf({ trade, vog: null, shield: null, target_pct: null, fills: [], currency: 'USD', time_zone: 'America/New_York', trigger: null, charts: null })
    expect(view.entry).toEqual({ t: '2027-03-10T09:45:00-05:00', price: 3.1 })
    expect(view.exit).toEqual({ t: '2027-03-10T09:55:00-05:00', price: 3.8 })
  })
})
