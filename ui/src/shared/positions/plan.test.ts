import { describe, expect, it } from 'vitest'
import type { Order, Position } from '@/contract/types'
import { held, order, position, sale, waiting } from './testData'
import { askedBy, confirmationOf, priceFormOf, toAsk, type Action, type Commands, type Seen } from './plan'

const NOT_SAID = 'The broker has not confirmed what you hold. If you already sold there, this sale opens a short position.'
const AT_ONCE = 'Intellect judges this position by its rules at once. One of them is due now, so it can be sold right away.'
const LIVE = { manual_route: 'ACCOUNT', destination: 'IBKR ••••4567', real_money: true } as const

const seen = (positions: Position[] = [position()], orders: Order[] = [], unassigned = [sale()]): Seen => ({ data: held(positions, { unassigned }), orders })

/** An engine that writes down every command. */
function engine() {
  const sent: unknown[][] = []
  const record = (name: string) => (...args: unknown[]) => { sent.push([name, ...args]); return Promise.resolve({ kind: 'answer', data: { command_id: 'c' } }) }
  const at = Object.fromEntries(['flatten', 'flattenAll', 'cancel', 'cancelAll', 'takeOver', 'handBack', 'assign', 'limitExit', 'limitExitOverCost', 'modify'].map((n) => [n, record(n)]))
  return { at: at as unknown as Commands, sent }
}

async function pressed(action: Action, at: Seen, ticked = false) {
  const plan = confirmationOf(action, at)
  if (plan === null) throw new Error('no confirmation')
  const e = engine()
  await plan.run(e.at, ticked)
  return { plan, sent: e.sent }
}

describe('cancel all', () => {
  it('names the positions that it leaves without a sell order (13 §5c)', async () => {
    const at = seen([position(), position({ trade_id: 'T-B' })], [order()])
    const { plan } = await pressed({ kind: 'cancel-all' }, at)
    expect(plan.message).toContain('Left without a sell order: SPX 5970 Call (#T-A).')
    expect(plan.message).not.toContain('#T-B')
    expect((await pressed({ kind: 'cancel-all' }, seen([position()], []))).plan.message).not.toContain('Left without')
  })
})

describe('a limit sell above cost', () => {
  it('asks first and sends the share, not a price the page worked out', async () => {
    const { plan, sent } = await pressed({ kind: 'sell-above', trade: 'T-A', share: '0.1', words: '10%' }, seen())
    expect(plan.message).toContain('10% above what it cost')
    expect(sent).toEqual([['limitExitOverCost', 'T-A', '0.1']])
  })
})

describe('a sale at market', () => {
  it('asks first and sends the trade with no confirmation of the broker', async () => {
    const { plan, sent } = await pressed({ kind: 'sell', trade: 'T-A' }, seen())
    expect(plan).toMatchObject({ title: 'Sell at market?', confirmLabel: 'Sell at market', danger: true })
    expect(plan.message).not.toContain(NOT_SAID)
    expect(plan.message.startsWith('REAL ORDER')).toBe(false)
    expect(sent).toEqual([['flatten', 'T-A', false]])
  })

  it('carries the words of 13 §5c and the flag while the broker has not said what is held', async () => {
    const { plan, sent } = await pressed({ kind: 'sell', trade: 'T-A' }, seen([waiting('T-A')]))
    expect(plan.message).toContain(NOT_SAID)
    expect(plan.confirmLabel).toBe('Sell anyway')
    expect(sent).toEqual([['flatten', 'T-A', true]])
  })

  it('begins with REAL ORDER for real money only', () => {
    expect(confirmationOf({ kind: 'sell', trade: 'T-A' }, seen([position({ route: LIVE, book: 'LIVE' })]))?.message.startsWith('REAL ORDER. ')).toBe(true)
    expect(confirmationOf({ kind: 'sell', trade: 'T-A' }, seen([position({ route: LIVE, book: 'DRY' })]))?.message.startsWith('REAL ORDER')).toBe(false)
  })

  it('has no confirmation once the position is gone', () => {
    expect(confirmationOf({ kind: 'sell', trade: 'T-Z' }, seen())).toBeNull()
  })
})

describe('close all', () => {
  it('counts the long positions, names the shorts and sends one command', async () => {
    const { plan, sent } = await pressed({ kind: 'sell-all' }, seen([position(), position({ trade_id: 'T-B', side: 'SHORT' })]))
    expect(plan.message).toContain('Sell all 1 open position at market')
    expect(plan.message).toContain('Not sold, because they are short: SPX 5970 Call (#T-B).')
    expect(plan.box).toBeUndefined()
    expect(sent).toEqual([['flattenAll', []]])
  })

  it('asks once for every position that waits for the broker, and sells them only with the tick', async () => {
    const at = seen([waiting('T-A'), position({ trade_id: 'T-B' }), waiting('T-C')])
    const plain = await pressed({ kind: 'sell-all' }, at)
    expect(plain.plan.message).toContain(`${NOT_SAID} These wait for that: SPX 5970 Call (#T-A), SPX 5970 Call (#T-C).`)
    expect(plain.plan.message).toContain('they wait and the others are sold')
    expect(plain.plan.box).toBe('Sell these too: SPX 5970 Call (#T-A), SPX 5970 Call (#T-C)')
    expect(plain.sent).toEqual([['flattenAll', []]])
    expect((await pressed({ kind: 'sell-all' }, at, true)).sent).toEqual([['flattenAll', ['T-A', 'T-C']]])
  })

  it('has nothing to confirm with only a short', () => {
    expect(confirmationOf({ kind: 'sell-all' }, seen([position({ side: 'SHORT' })]))).toBeNull()
  })
})

describe('the question the page asks by itself (13 §5c)', () => {
  const data = (positions: Position[]) => held(positions)

  it('comes for a close that now waits for the broker, once', () => {
    expect(toAsk(data([waiting('T-A')]), new Set())).toEqual(['T-A'])
    expect(toAsk(data([waiting('T-A')]), new Set(['T-A']))).toEqual([])
    expect(toAsk(data([position()]), new Set())).toEqual([])
  })

  it('does not come for an exit that a rule decided', () => {
    const rule = waiting('T-A')
    expect(toAsk(data([{ ...rule, exit: rule.exit === null ? null : { ...rule.exit, reason: 'HARD_STOP' } }]), new Set())).toEqual([])
  })

  it('asks for all at once only where a close of all would sell nothing that was not asked for', () => {
    expect(toAsk(data([waiting('T-A'), waiting('T-B'), position({ trade_id: 'T-S', side: 'SHORT' })]), new Set())).toEqual(['T-A', 'T-B'])
    expect(toAsk(data([waiting('T-A'), waiting('T-B'), position({ trade_id: 'T-C' })]), new Set())).toEqual(['T-A'])
  })

  it('sends one flatten for one, one flatten of all for several', async () => {
    expect((await pressed({ kind: 'unconfirmed', trades: ['T-A'] }, seen([waiting('T-A')]))).sent).toEqual([['flatten', 'T-A', true]])
    const two = await pressed({ kind: 'unconfirmed', trades: ['T-A', 'T-B'] }, seen([waiting('T-A'), waiting('T-B')]))
    expect(two.plan.message).toContain(`${NOT_SAID} Waiting: SPX 5970 Call (#T-A), SPX 5970 Call (#T-B).`)
    expect(two.sent).toEqual([['flattenAll', ['T-A', 'T-B']]])
    expect(confirmationOf({ kind: 'unconfirmed', trades: ['T-A'] }, seen([position()]))).toBeNull()
  })

  it('knows which trades a dialog has already asked about', () => {
    const d = data([waiting('T-A'), waiting('T-B'), position({ trade_id: 'T-C' })])
    expect(askedBy({ kind: 'sell', trade: 'T-B' }, d)).toEqual(['T-B'])
    expect(askedBy({ kind: 'sell', trade: 'T-C' }, d)).toEqual([])
    expect(askedBy({ kind: 'sell-all' }, d)).toEqual(['T-A', 'T-B'])
    expect(askedBy({ kind: 'cancel-all' }, d)).toEqual([])
  })
})

describe('cancel', () => {
  it('warns that cancelling Intellect’s own sell hands the position to the owner', async () => {
    const { plan, sent } = await pressed({ kind: 'cancel', order: 'o-1' }, seen(undefined, [order()]))
    expect(plan.message).toContain('moves to "You manage": nothing protects the position')
    expect(plan.danger).toBe(true)
    expect(sent).toEqual([['cancel', 'o-1']])
  })

  it('keeps the choice of who manages when the owner’s own limit order is cancelled', () => {
    const plan = confirmationOf({ kind: 'cancel', order: 'o-1' }, seen(undefined, [order({ reason: 'OWNER_LIMIT_EXIT' })]))
    expect(plan).toMatchObject({ title: 'Cancel this order?', danger: false })
    expect(plan?.message).toContain('stays as it is')
    expect(confirmationOf({ kind: 'cancel', order: 'o-1' }, seen(undefined, [{ ...order(), role: 'ENTRY' }]))?.message).not.toContain('stays as it is')
  })

  it('names the exits that go on after every order is cancelled', async () => {
    const stuck = waiting('T-B')
    const paused = { ...stuck, trade_id: 'T-C', exit: stuck.exit === null ? null : { ...stuck.exit, step: 'ROUND_PAUSE' as const } }
    const selling = { ...stuck, trade_id: 'T-D', exit: stuck.exit === null ? null : { ...stuck.exit, step: 'MKT' as const } }
    const { plan, sent } = await pressed({ kind: 'cancel-all' }, seen([position(), stuck, paused, selling]))
    expect(plan.message).toContain('the exit of SPX 5970 Call (#T-B), SPX 5970 Call (#T-C) has no working order and goes on.')
    expect(plan.message).not.toContain('#T-D')
    expect(confirmationOf({ kind: 'cancel-all' }, seen())?.message).not.toContain('goes on')
    expect(sent).toEqual([['cancelAll']])
  })
})

describe('who manages a position', () => {
  it('asks before the owner takes over, keeping the target only if there is one', async () => {
    const { plan, sent } = await pressed({ kind: 'takeover', trade: 'T-A' }, seen())
    expect(plan.message).toContain('Its target sell order stays')
    expect(sent).toEqual([['takeOver', 'T-A', true]])
    const none = await pressed({ kind: 'takeover', trade: 'T-A' }, seen([position({ target: null })]))
    expect(none.plan.message).toContain('No target sell is placed.')
    expect(none.sent).toEqual([['takeOver', 'T-A', false]])
  })

  it('says that a takeover ends an exit that runs', () => {
    const runs = confirmationOf({ kind: 'takeover', trade: 'T-A' }, seen([waiting('T-A')]))
    expect(runs?.message).toContain('The exit that runs now ends')
    expect(confirmationOf({ kind: 'takeover', trade: 'T-A' }, seen())?.message).not.toContain('ends')
  })

  it('says before a hand back that a rule is due, or that nobody knows', async () => {
    const back = (over: Partial<Position>) => confirmationOf({ kind: 'handback', trade: 'T-A', to: 'PROTECTION_ONLY' }, seen([position({ policy: 'USER_MANAGED', ...over })]))
    expect(back({ hand_back: { due: 'HARD_STOP' } })).toMatchObject({ message: `${AT_ONCE} The rule: hard stop.`, danger: true })
    expect(back({ hand_back: null })?.message).toContain('not known')
    expect(back({ hand_back: { due: null } })).toMatchObject({ danger: false })
    expect(back({ hand_back: { due: null } })?.message).not.toContain('right away')
    expect((await pressed({ kind: 'handback', trade: 'T-A', to: 'PROTECTION_ONLY' }, seen([position({ policy: 'USER_MANAGED' })]))).sent).toEqual([['handBack', 'T-A', 'PROTECTION_ONLY']])
  })
})

describe('a sale in no trade', () => {
  it('is counted in a trade only after a confirmation that says it cannot be taken back', async () => {
    const { plan, sent } = await pressed({ kind: 'assign', sale: 'ibkr:X1', trade: 'T-B' }, seen())
    expect(plan.message).toContain('The sale of 1 SPX 5970 Call at $5.10 is booked to this trade. It cannot be taken back.')
    expect(sent).toEqual([['assign', 'ibkr:X1', 'T-B']])
    expect(confirmationOf({ kind: 'assign', sale: 'ibkr:X1', trade: 'T-B' }, seen(undefined, [], [sale({ px: null })]))?.message).toContain('at a price the broker has not said')
    expect(confirmationOf({ kind: 'assign', sale: 'gone', trade: 'T-B' }, seen())).toBeNull()
  })
})

describe('price forms', () => {
  const form = (action: Action, at: Seen) => {
    const f = priceFormOf(action, at)
    if (f === null) throw new Error('no form')
    return f
  }

  it('offers the target, else the bid, and sends the price as text', async () => {
    expect(form({ kind: 'limit', trade: 'T-A' }, seen()).initialPrice).toBe('5.90')
    expect(form({ kind: 'limit', trade: 'T-A' }, seen([position({ target: null })])).initialPrice).toBe('4.90')
    const e = engine()
    await form({ kind: 'limit', trade: 'T-A' }, seen()).run(e.at, '6.1', null)
    expect(e.sent).toEqual([['limitExit', 'T-A', '6.1']])
  })

  it('buys back a short at the ask', () => {
    const f = form({ kind: 'limit', trade: 'T-A' }, seen([position({ side: 'SHORT', route: LIVE, book: 'LIVE' })]))
    expect(f).toMatchObject({ title: 'Buy back #T-A', initialPrice: '5.00', priceLabel: 'Buy limit price' })
    expect(f.context.startsWith('REAL ORDER. ')).toBe(true)
  })

  const ENTRY: Order = { ...order({ side: 'BUY', limit_px: '4.50' }), role: 'ENTRY' }
  const modify = (o: Order, positions: Position[]) => form({ kind: 'modify', order: 'o-1' }, seen(positions, [o]))

  it('changes price and quantity of an entry, and only the price of a sell (trading_core modify)', async () => {
    const f = modify(ENTRY, [])
    expect([f.initialPrice, f.initialQty]).toEqual(['4.50', '2'])
    const e = engine()
    await f.run(e.at, '6', '1')
    expect(e.sent).toEqual([['modify', 'o-1', '6', '1']])
    for (const sell of [order(), order({ reason: 'OWNER_LIMIT_EXIT' })]) expect(modify(sell, [position()]).initialQty).toBeUndefined()
  })

  it('keeps an automated entry to its size and limit, also before it holds anything, and says why (28, 16 §7)', () => {
    const SIZED = 'The engine sized this entry. To buy more, place your own order beside it. To pay more, cancel it and place your own order.'
    for (const positions of [[position()], []]) {
      const own = modify(ENTRY, positions)
      expect(own.atMost).toEqual({ price: 4.5, qty: 2, why: SIZED })
      expect(own.context).toContain(SIZED)
    }
    for (const origin of ['MANUAL', 'EXTERNAL'] as const) {
      const theirs = modify({ ...ENTRY, origin }, [])
      expect(theirs.atMost).toBeUndefined()
      expect(theirs.context).not.toContain('sized')
    }
  })

  it('says that a later stop replaces the owner’s limit, where Intellect’s stops run (19 §4)', () => {
    const LATER = 'A stop that is due later replaces your order.'
    expect(form({ kind: 'limit', trade: 'T-A' }, seen()).context).toContain(LATER)
    expect(modify(order({ reason: 'OWNER_LIMIT_EXIT' }), [position({ policy: 'PROTECTION_ONLY' })]).context).toContain(LATER)
    expect(form({ kind: 'limit', trade: 'T-A' }, seen([position({ policy: 'USER_MANAGED' })])).context).not.toContain(LATER)
  })

  it('has no form for anything else', () => {
    expect(priceFormOf({ kind: 'sell', trade: 'T-A' }, seen())).toBeNull()
    expect(priceFormOf({ kind: 'modify', order: 'gone' }, seen())).toBeNull()
  })
})
