import { readFileSync } from 'node:fs'
import { describe, expect, it } from 'vitest'
import { stopListOf } from './stop'

/** The evidence of the first answer of a recording that asks. */
function recorded(name: string): unknown {
  const file = JSON.parse(readFileSync(`tests/fixtures/${name}.json`, 'utf8')) as { exchanges: { answer: { evidence?: unknown } | null }[] }
  return file.exchanges.find((one) => one.answer?.evidence !== undefined)?.answer?.evidence
}

// TEST MESSAGE: words and parts that no recording holds.
const LIST = {
  token: 'st_1', in_session_window: true, state_known: false,
  positions: [{ position: 'sim:dry:SIM:SPXW:SPX:20270310:5900:C', side: 'LONG', qty: '10', simulated: true, protection: 'WITH_ENGINE' }],
  orders: [{ order_id: 'o1', account: 'sim:dry:SIM', contract: 'SPXW:SPX:20270310:5950:C', side: 'BUY', open_qty: '5', simulated: true, state: 'ACKED', at_stop: 'ENDS' }],
  venues_not_ready: ['ibkr'],
  halt: { cause: 'database_integrity', since_ts_ns: 1, since: '2027-03-10T09:00:00-05:00', conditions: [{ invariant: 'database_integrity', healthy: false }] },
  fees_not_final: 2,
}

describe('stopListOf', () => {
  it('passes the list on as the engine sent it', () => {
    expect(stopListOf(LIST)).toEqual(LIST)
  })

  it('reads the engine’s own list with an open position and an order', () => {
    const list = stopListOf(recorded('player-load-open-position-by-the-test'))
    expect(list?.positions.map((one) => one.protection)).toEqual(['WITH_ENGINE'])
    expect(list?.orders.map((one) => [one.side, one.at_stop])).toEqual([['SELL', 'ENDS']])
  })

  it('passes a word on that this page does not know', () => {
    const later = {
      ...LIST,
      positions: [{ ...LIST.positions[0], side: 'FLAT', protection: 'SOMETHING_NEW' }],
      orders: [{ ...LIST.orders[0], side: 'SWAP', state: 'PARKED', at_stop: 'SOMETHING_ELSE' }],
      venues_not_ready: ['another'],
      halt: { ...LIST.halt, cause: 'a_new_cause', conditions: [] },
    }
    expect(stopListOf(later)).toEqual(later)
  })

  it.each([
    ['nothing', {}],
    ['no token', { ...LIST, token: undefined }],
    ['no positions', { ...LIST, positions: undefined }],
    ['a position without its protection', { ...LIST, positions: [{ position: 'p', side: 'LONG', qty: '1', simulated: false }] }],
    ['an order with a field that this page would leave out', { ...LIST, orders: [{ ...LIST.orders[0], legs: [] }] }],
    ['a position with such a field', { ...LIST, positions: [{ ...LIST.positions[0], legs: [] }] }],
    ['a list with such a field', { ...LIST, margin_call: true }],
    ['a halt with such a field', { ...LIST, halt: { ...LIST.halt, by: 'x' } }],
    ['a count that is no number', { ...LIST, fees_not_final: 'two' }],
  ])('gives no list for %s', (_name, evidence) => {
    expect(stopListOf(evidence)).toBeNull()
  })
})
