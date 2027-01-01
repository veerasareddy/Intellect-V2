// What the Positions page sends to the engine, and how its two topics are kept.
import { describe, expect, it } from 'vitest'
import { held, order, position, sale } from '../shared/positions/testData'
import type { Transport } from './bridge'
import { changedOrders, changedPositions, positionsCopy, positionsEngine, POSITIONS } from './positionsEngine'

interface Request { readonly body: object; readonly command_id: string; readonly idempotency_key: string }
function transport() {
  const sent: { command: string; request: Request }[] = []
  const channels: ((message: unknown) => void)[] = []
  let bytes = 0
  const at: Transport = {
    invoke: (command, args) => {
      sent.push({ command, request: args.request as Request })
      if (command === 'positions_flatten_all' || command === 'orders_cancel_all') return Promise.resolve({ command_id: 'c', left_out: [] })
      return Promise.resolve(command.includes('subscribe') || command === 'heartbeat' ? null : { command_id: 'c' })
    },
    channel: (onMessage) => channels.push(onMessage),
    now: () => 1_800_000_000_000,
    randomBytes: (length) => new Uint8Array(length).fill(bytes++ % 250),
    after: () => () => undefined,
  }
  return { at, sent, channels }
}
const message = (topic: string, data: object, kind = 'snapshot', seq = 0) => ({ v: 1, topic, kind, seq, ts_ns: 1, data })

describe('positionsEngine', () => {
  it('has no engine in a browser', () => {
    expect(positionsEngine(() => false)).toBeNull()
  })

  it('sends each command once, each press with a key of its own', async () => {
    const { at, sent } = transport()
    const engine = positionsEngine(() => true, at)
    if (engine === null) throw new Error('no engine')
    await engine.flatten('t', false)
    await engine.flatten('t', true)
    await engine.flattenAll([])
    await engine.flattenAll(['a', 'b'])
    await engine.cancel('o')
    await engine.cancelAll()
    await engine.modify('o', '5.9', '1')
    await engine.modify('o', '5.9', null)
    await engine.limitExit('t', '6.1')
    await engine.takeOver('t', true)
    await engine.handBack('t', 'PROTECTION_ONLY')
    await engine.assign('k', 't')
    expect(sent.map((one) => [one.command, one.request.body])).toEqual([
      ['positions_flatten', { trade_id: 't' }],
      ['positions_flatten', { trade_id: 't', position_unconfirmed: true }],
      ['positions_flatten_all', {}],
      ['positions_flatten_all', { position_unconfirmed: ['a', 'b'] }],
      ['orders_cancel', { order_id: 'o' }],
      ['orders_cancel_all', {}],
      ['orders_modify', { order_id: 'o', limit_px: '5.9', qty: '1' }],
      ['orders_modify', { order_id: 'o', limit_px: '5.9' }],
      ['positions_limit_exit', { trade_id: 't', price: { limit_px: '6.1' } }],
      ['positions_set_policy', { policy: 'USER_MANAGED', trade_id: 't', target_on: true }],
      ['positions_set_policy', { policy: 'PROTECTION_ONLY', trade_id: 't' }],
      ['positions_assign_execution', { exec_key: 'k', trade_id: 't' }],
    ])
    expect(new Set(sent.map((one) => one.request.idempotency_key)).size).toBe(sent.length)
  })

  it('keeps one copy of the positions for the whole app', () => {
    const { at } = transport()
    expect(positionsEngine(() => true, at)?.positions).toBe(positionsCopy(at))
  })

  it('takes a snapshot and a change as the engine sends them, and refuses what the contract does not say', () => {
    const { at, channels } = transport()
    const copy = positionsEngine(() => true, at)?.positions
    copy?.subscribe(() => undefined)
    channels[0]?.(message('positions', held()))
    expect(copy?.get().data).toEqual(held())
    const rest = { totals: held([]).totals, unassigned: [sale()] }
    channels[0]?.(message('positions', { ...rest, upsert: [], remove: ['T-A'] }, 'delta', 1))
    expect(copy?.get().data).toEqual({ ...rest, positions: [] })
    expect(POSITIONS.safeParse({ ...held(), extra: 1 }).success).toBe(false)
    expect(POSITIONS.safeParse(held([{ ...position(), policy: 'OTHER' as never }])).success).toBe(false)
  })

  it('replaces what changed where it stands, adds the new at the end and takes out what is gone', () => {
    const [a, b, c] = [position({ trade_id: 'a' }), position({ trade_id: 'b' }), position({ trade_id: 'c' })]
    const changed = changedPositions(held([a, b]), { ...held(), upsert: [{ ...a, qty: '9' }, c], remove: ['b'] })
    expect(changed.positions.map((p) => [p.trade_id, p.qty])).toEqual([['a', '9'], ['c', '2']])
    const orders = changedOrders({ orders: [order(), order({ order_id: 'o-2' })] }, order({ state: 'FILLED' }))
    expect(changedOrders(orders, order({ order_id: 'o-3' })).orders.map((o) => [o.order_id, o.state])).toEqual([['o-1', 'FILLED'], ['o-2', 'ACKED'], ['o-3', 'ACKED']])
  })
})
