import { describe, expect, it } from 'vitest'
import type { Position } from '@/contract/types'
import { order, position, usd, waiting } from './testData'
import {
  beforeClose, contractName, isEnginesSell, isOwnersLimit, money, orderKind, percent, placedBy, price, protectionBadge, protectionPlace, quoteAge, realMoney,
  routeText, toneOf, unconfirmed,
} from './words'

type Held = Position['protection']
const held = (protection: Held, over: Partial<Position> = {}) => protectionBadge(position({ protection, ...over }), false)
const reject = { reason_code: 'X', message: 'Price outside the range', venue_text: 'Order price is invalid' }

describe('what protection reads', () => {
  it('says covered only for the state COVERED', () => {
    expect(held({ required: '2', working: '2', state: 'COVERED' })).toMatchObject({ text: 'Covered', tone: 'good' })
  })

  it('never shows as protected what is only sent, waiting, changing or refused', () => {
    const none = { required: '2', working: '0' }
    const states: Held[] = [
      { ...none, state: 'PLACING' }, { ...none, state: 'OBLIGATED', waits_for: null }, { ...none, state: 'REPLACING' },
      { ...none, state: 'OVERLAP_DETECTED' }, { ...none, state: 'EXIT_MODE' }, { ...none, state: 'CANNOT_PLACE', reject, class: 'PERMANENT' },
      { ...none, state: 'SLOW_RETRY', reject, class: 'TEMPORARY', next_try_ts_ns: 1, next_try: '2027-03-10T10:00:00-05:00' },
    ]
    for (const state of states) expect(held(state).tone, state.state).not.toBe('good')
    expect(states.map((s) => held(s).text)).toEqual(['Sent, not confirmed', 'Not placed yet', 'Changing', 'Too many sells', 'Exiting', 'Cannot protect', 'Refused, trying again'])
  })

  it('shows the gap as n of m, and none working as not covered', () => {
    expect(held({ required: '3', working: '1', state: 'GAP', waits_for: null })).toMatchObject({ text: 'Partial 1/3', tone: 'warn', detail: '1 of 3 contracts have a working sell order.' })
    expect(held({ required: '3', working: '0', state: 'GAP', waits_for: { reason_code: 'W', message: 'Waiting for the entry' } }))
      .toMatchObject({ text: 'Not covered', tone: 'bad', detail: '0 of 3 contracts have a working sell order. Waiting for the entry' })
  })

  it('says what a refused sell was refused for, in the broker’s words, and when it is tried again', () => {
    const retry = held({ required: '2', working: '0', state: 'SLOW_RETRY', reject, class: 'TEMPORARY', next_try_ts_ns: 1, next_try: '2027-03-10T10:00:00-05:00' })
    expect(retry.detail).toContain('Price outside the range. The broker said: “Order price is invalid”. Next try at 10:00:00 ET.')
    expect(held({ required: '2', working: '0', state: 'CANNOT_PLACE', reject: { ...reject, venue_text: null }, class: 'PERMANENT' }).detail).toBe('Price outside the range.')
  })

  it('says nothing of another try while no time for one is known (19 §4)', () => {
    const waits = held({ required: '2', working: '0', state: 'SLOW_RETRY', reject, class: 'TEMPORARY', next_try_ts_ns: null, next_try: null })
    expect(waits).toMatchObject({ text: 'Refused', detail: 'Price outside the range. The broker said: “Order price is invalid”. Next try: —.' })
  })

  it('says on the expiry day that only the owner sells the position (28)', () => {
    const mine = (over: Partial<Position> = {}) => position({ policy: 'USER_MANAGED', ...over })
    const spy = mine({ contract: { contract_id: 'c', instrument: 'SPY', expiry: '20270310', strike: '590', side: 'CALL' } })
    expect(beforeClose(mine(), '20270310')).toBe('Intellect does not sell this position before the close.')
    expect(beforeClose(spy, '20270310')).toContain('An option in the money can be exercised.')
    expect(beforeClose(mine(), null)).not.toBeNull()
    expect([beforeClose(mine(), '20270309'), beforeClose(position(), '20270310')]).toEqual([null, null])
  })

  it('gives the reason when there is none', () => {
    const none: Held = { required: '2', working: '0', state: 'NONE' }
    expect(held(none, { policy: 'USER_MANAGED' })).toMatchObject({ text: 'None', tone: 'muted' })
    expect(held(none, { policy: 'UNRESOLVED' }).tone).toBe('bad')
    expect(held(none, { entry_working: true })).toMatchObject({ text: 'None yet', tone: 'warn' })
    expect(held(none)).toMatchObject({ text: 'None', tone: 'bad' })
  })

  it('keeps an old word grey and marked, never green', () => {
    expect(protectionBadge(position(), true)).toMatchObject({ text: 'Covered (old)', tone: 'muted' })
  })

  it('does not show as protected what the broker has not confirmed', () => {
    expect(protectionBadge(waiting('T-A'), false)).toMatchObject({ text: 'Covered, not confirmed', tone: 'warn' })
    expect(protectionBadge(position({ reconciling: true }), false)).toMatchObject({ text: 'Covered, not confirmed', tone: 'warn' })
    expect(unconfirmed(position())).toBeNull()
  })

  it('says where the sell order and the shield live, and that a simulated one rests nowhere', () => {
    const live = { manual_route: 'ACCOUNT', destination: 'IBKR ••••4567', real_money: true } as const
    expect(protectionPlace(position({ route: live, book: 'LIVE' }))).toBe('the sell order rests at the broker; the shield runs on this computer and stops if it sleeps')
    expect(protectionPlace(position({ route: live, book: 'DRY' }))).toContain('simulated, nothing rests at a broker')
    expect(protectionPlace(position())).toContain('simulated')
    expect(protectionPlace(position({ shield: null, protection: { required: '2', working: '0', state: 'NONE' } }))).toBeNull()
  })
})

describe('figures and names', () => {
  it('writes what the engine sent and a dash for what it did not', () => {
    expect([money(usd('-12.50'), { sign: true }), money(null), price('4.7'), price('2.2667'), price(null), percent('0.0426'), percent(null)])
      .toEqual(['-$12.50', '—', '$4.70', '$2.2667', '—', '+4.3%', '—'])
    expect([toneOf(usd('-1')), toneOf(usd('1')), toneOf(usd('0.00')), toneOf(null)]).toEqual(['bad', 'good', 'muted', 'muted'])
  })

  it('names a contract by its parts, or by the words for what else is held', () => {
    expect(contractName(position())).toBe('SPX 5970 Call')
    expect(contractName({ contract: null, other_contract: '100 SPY shares' })).toBe('100 SPY shares')
    expect(contractName({ contract: null, other_contract: null })).toBe('—')
  })

  it('counts real money only at a real account, and never in a dry run', () => {
    const real = { manual_route: 'ACCOUNT', destination: 'd', real_money: true } as const
    expect([realMoney(real, 'LIVE'), realMoney(real, 'DRY'), realMoney({ ...real, real_money: false }, 'PAPER'), realMoney({ manual_route: 'SIM' }, 'LIVE')])
      .toEqual([true, false, false, false])
    expect([routeText(real), routeText({ manual_route: 'SIM' })]).toEqual(['d', 'Simulator'])
  })

  it('colours a quote by its age, and an unknown age as old', () => {
    expect([quoteAge(1999), quoteAge(2000), quoteAge(5000), quoteAge(null)].map((q) => q.tone)).toEqual(['good', 'warn', 'bad', 'bad'])
  })

  it('tells the engine’s own sells from the owner’s limit order', () => {
    expect([isEnginesSell(order()), isEnginesSell(order({ role: 'PROTECT', reason: 'OWNER_LIMIT_EXIT' })), isOwnersLimit(order({ reason: 'OWNER_LIMIT_EXIT' }))]).toEqual([true, false, true])
    expect(orderKind({ ...order(), role: 'UNKNOWN' } as never)).toBe('purpose unknown')
  })
  it('says who placed an order by the origin of its trade (19 §4, ADR-0060)', () => {
    const by = (['STRATEGY', 'MANUAL', 'EXTERNAL'] as const).map((origin) => placedBy(order({ origin })))
    expect(by).toEqual(['placed by Intellect', 'placed by you', 'placed outside Intellect'])
  })
})
