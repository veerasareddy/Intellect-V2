import { describe, expect, it } from 'vitest'
import type { Position } from '@/contract/types'
import { order } from '@/shared/positions/testData'
import { exitWords } from './exit'

type Exit = NonNullable<Position['exit']>
const exit = (over: Partial<Exit> = {}): Exit => ({ step: 'RUNG1', reason: 'HARD_STOP', round: 2, waits_for: null, next_try_ts_ns: null, next_try: null, stop_stands: false, ...over })
const cause = (reason_code: string, over: Partial<NonNullable<Exit['waits_for']>> = {}) =>
  ({ reason_code, message: 'The engine says why', order_id: null, only_owner_can_end: false, position_unconfirmed: false, ...over })
const lines = (e: Exit, unassigned = false) => exitWords(e, unassigned, []).lines.join(' ')
const LOST = 'Intellect cannot sell while this order may still fill. To close the position now, sell at the broker. If the lost order fills after that, you are short.'

describe('an exit that has not closed the position', () => {
  it('shows its step, why it runs and the round', () => {
    expect(exitWords(exit(), false)).toEqual({ step: 'Selling: limit order, try 2 of 4', lines: ['Why: hard stop, round 2.'], stuck: false })
  })

  it('is stuck when it is held, paused, ended or stands over a stop, and not while it sells', () => {
    for (const step of ['HELD', 'ROUND_PAUSE', 'ENDED'] as const) expect(exitWords(exit({ step }), false).stuck, step).toBe(true)
    for (const step of ['CLEARING', 'RUNG0', 'MKT', 'OWNER_ORDER'] as const) expect(exitWords(exit({ step }), false).stuck, step).toBe(false)
    expect(exitWords(exit({ step: 'OWNER_ORDER', stop_stands: true }), false).stuck).toBe(true)
    expect(lines(exit({ stop_stands: true }))).toContain('To sell at once, press Sell.')
    expect(lines(exit({ step: 'ENDED' }))).toContain('Order the exit again with Sell, or close it at the broker.')
  })

  it('shows the cause and what frees an exit that a lost sell holds', () => {
    const held = exit({ step: 'HELD', waits_for: cause('MARKET_SELL_REFUSED_LIVE_SELL') })
    expect(lines(held)).toContain(`The engine says why. ${LOST}`)
    expect(lines(held)).not.toContain('which trade it was')
    expect(lines(held, true)).toContain('which trade it was')
  })

  it('names assigning a sale for the causes that such a sale holds', () => {
    for (const code of ['SELL_OVERLAP', 'SELL_WOULD_EXCEED_LONG', 'EXPOSURE_RECONCILING']) {
      expect(lines(exit({ step: 'HELD', waits_for: cause(code) })), code).toContain('which trade it was')
      expect(lines(exit({ step: 'HELD', waits_for: cause(code) })), code).not.toContain(LOST)
    }
    expect(lines(exit({ step: 'HELD', waits_for: cause('VENUE_NOT_READY') }), true)).not.toContain('which trade')
  })

  it('names the order that holds it (28)', () => {
    const held = (order_id: string) => exit({ step: 'HELD', waits_for: cause('X', { order_id }) })
    expect(exitWords(held('o-1'), false, [order()]).lines).toContain('It is held by the SELL 2 target order at $5.90 on #T-A.')
    expect(lines(held('o-9'))).toContain('It is held by order o-9, which is not in the list of working orders.')
  })

  it('says when only the owner can end what is in the way, when the broker has not answered, and when it tries next', () => {
    expect(lines(exit({ waits_for: cause('X', { only_owner_can_end: true }) }))).toContain('Only you can end the order that is in the way, at the broker.')
    expect(lines(exit({ waits_for: cause('VENUE_NOT_READY', { position_unconfirmed: true }) }))).toContain('The broker has not confirmed what you hold. Press Sell to sell anyway.')
    expect(lines(exit({ next_try: '2027-03-10T10:00:00-05:00' }))).toContain('Next try at 10:00:00 ET.')
  })
})
