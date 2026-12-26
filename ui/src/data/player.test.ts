import { describe, expect, it } from 'vitest'
import type { JournalEvent } from '@/contract/types'
import type { Transport } from './bridge'
import { EVENTS_KEPT, playerEngine, withEvent } from './player'

interface Call { command: string; args: Record<string, unknown> }

function fake(reply: (call: Call) => unknown = () => null) {
  const calls: Call[] = []
  const channels: ((message: unknown) => void)[] = []
  const transport: Transport = {
    invoke: (command, args) => {
      const call = { command, args }
      calls.push(call)
      return new Promise((resolve) => { resolve(reply(call)) })
    },
    channel: (onMessage) => { channels.push(onMessage); return channels.length },
    now: () => 0,
    randomBytes: (length) => new Uint8Array(length),
    after: () => () => undefined,
  }
  const port = playerEngine(() => true, transport)
  if (port === null) throw new Error('no port inside the app')
  const bodies = () => calls.filter((c) => c.command === 'player_control').map((c) => (c.args.request as { body: unknown }).body)
  return { port, calls, bodies, push: (channel: number, message: unknown) => { channels[channel]?.(message) } }
}

const loaded = { session: 'sample-day', kind: 'SYNTHETIC', date: '20270310', start_capital: '25000.00', runs: 'SHIPPED', position: '2027-03-10T09:29:00.000-05:00', playing: false, over: false, broker_unwatched: false }
const event: JournalEvent = { event_id: 'a', at: '2027-03-10T09:29:00.250-05:00', event: 'FeedQualityChanged', trade_id: null, order_id: null, facts: [{ name: 'to', value: { kind: 'TEXT', value: 'LIVE' } }], reject: null }
const message = (topic: string, kind: string, seq: number, data: unknown) => ({ v: 1, topic, kind, seq, ts_ns: 1, data })

describe('playerEngine', () => {
  it('is nothing in a browser', () => {
    const calls: unknown[] = []
    const transport: Transport = { invoke: (c) => { calls.push(c); return Promise.resolve(null) }, channel: () => 0, now: () => 0, randomBytes: (n) => new Uint8Array(n) }
    expect(playerEngine(() => false, transport)).toBeNull()
    expect(calls).toEqual([])
  })

  it('asks for the sessions and passes them as they were sent', async () => {
    const answer = { sessions: [{ session: 'sample-day', kind: 'SYNTHETIC', date: '20270310' }] }
    const { port, calls } = fake(() => answer)
    expect(await port.sessions()).toEqual({ kind: 'answer', data: answer })
    expect(calls).toEqual([{ command: 'player_sessions', args: { request: {} } }])
  })

  it.each([
    ['an unknown field', { sessions: [], more: 1 }],
    ['an unknown kind', { sessions: [{ session: 's', kind: 'LIVE', date: 'd' }] }],
    ['a session without its date', { sessions: [{ session: 's', kind: 'RECORDED' }] }],
  ])('reports sessions with %s as a bridge error', async (_name, reply) => {
    expect((await fake(() => reply).port.sessions()).kind).toBe('bridge_error')
  })

  it('sends a LOAD with the typed capital, unchanged, and no token', async () => {
    const { port, bodies } = fake(() => ({ command_id: 'c' }))
    expect(await port.load('sample-day', '25000', 'SHIPPED')).toEqual({ kind: 'answer', data: { command_id: 'c' } })
    expect(bodies()).toEqual([{ action: 'LOAD', session: 'sample-day', start_capital: '25000', runs: 'SHIPPED', token: null }])
  })

  it.each(['PLAY', 'PAUSE', 'STEP'] as const)('sends %s with nothing but its action', async (action) => {
    const { port, bodies } = fake(() => ({ command_id: 'c' }))
    await port.drive(action)
    expect(bodies()).toEqual([{ action }])
  })

  it('sends LEAVE with no token', async () => {
    const { port, bodies } = fake(() => ({ command_id: 'c' }))
    await port.leave()
    expect(bodies()).toEqual([{ action: 'LEAVE', token: null }])
  })

  it('sends the same command again with the token of the list, under a new id and a new key', async () => {
    let drawn = 0
    const envelopes: { command_id: string; idempotency_key: string; body: unknown }[] = []
    const port = playerEngine(() => true, {
      invoke: (_command, args) => { envelopes.push(args.request as (typeof envelopes)[number]); return Promise.resolve({ command_id: 'c' }) },
      channel: () => 0, now: () => 0, randomBytes: (length) => new Uint8Array(length).fill(++drawn), after: () => () => undefined,
    })
    await port?.load('sample-day', '25000', 'SHIPPED')
    await port?.load('sample-day', '25000', 'SHIPPED', 'st_1')
    await port?.leave('st_2')
    expect(envelopes.map((one) => one.body)).toEqual([
      { action: 'LOAD', session: 'sample-day', start_capital: '25000', runs: 'SHIPPED', token: null },
      { action: 'LOAD', session: 'sample-day', start_capital: '25000', runs: 'SHIPPED', token: 'st_1' },
      { action: 'LEAVE', token: 'st_2' },
    ])
    expect(new Set(envelopes.map((one) => one.command_id)).size).toBe(3)
    expect(new Set(envelopes.map((one) => one.idempotency_key)).size).toBe(3)
  })

  it('keeps the topic player: snapshot, then each change in its place', () => {
    const { port, push } = fake()
    const stop = port.player.subscribe(() => undefined)
    expect(port.player.get()).toEqual({ data: null, current: false, problem: null })
    push(0, message('player', 'snapshot', 0, { loaded: null }))
    expect(port.player.get().data).toEqual({ loaded: null })
    push(0, message('player', 'delta', 1, { loaded }))
    expect(port.player.get()).toEqual({ data: { loaded }, current: true, problem: null })
    stop()
  })

  it('takes why a day was not loaded with its reason', () => {
    const { port, push } = fake()
    port.player.subscribe(() => undefined)
    const not_loaded = { reason_code: 'CONFIG_NOT_READABLE', message: 'no', evidence: { problem: 'x' } }
    push(0, message('player', 'snapshot', 0, { loaded: null, not_loaded }))
    expect(port.player.get().data).toEqual({ loaded: null, not_loaded })
  })

  it.each([
    ['a loaded day without its position', { loaded: { ...loaded, position: undefined } }],
    ['a loaded day that does not say whether it is over', { loaded: { ...loaded, over: undefined } }],
    ['an unknown field', { loaded: null, extra: true }],
    ['a state without loaded', {}],
    ['a choice that is neither', { loaded: { ...loaded, runs: 'BOTH' } }],
  ])('refuses a player state with %s', (_name, data) => {
    const { port, push } = fake()
    port.player.subscribe(() => undefined)
    push(0, message('player', 'snapshot', 0, data))
    expect(port.player.get().data).toBeNull()
    expect(port.player.get().problem).toContain('does not match the contract')
  })

  it('keeps the events newest first and puts a new one in front', () => {
    const { port, push } = fake()
    port.events.subscribe(() => undefined)
    push(0, message('events', 'snapshot', 0, { events: [event] }))
    const later = { ...event, event_id: 'b', reject: { venue_text: null, reason_code: 'R', message: 'm' } }
    push(0, message('events', 'delta', 1, later))
    expect(port.events.get().data).toEqual({ events: [later, event] })
  })

  it.each([
    ['TEXT', { kind: 'TEXT', value: 'x' }],
    ['COUNT', { kind: 'COUNT', value: 3 }],
    ['QTY', { kind: 'QTY', value: '1' }],
    ['PRICE', { kind: 'PRICE', value: '1.00' }],
    ['PERCENT', { kind: 'PERCENT', value: '5' }],
    ['MONEY', { kind: 'MONEY', value: { amount: '1.00', currency: 'USD' } }],
    ['REASON', { kind: 'REASON', value: { reason_code: 'R', message: 'm' } }],
  ])('takes a fact of kind %s', (_kind, value) => {
    const { port, push } = fake()
    port.events.subscribe(() => undefined)
    push(0, message('events', 'snapshot', 0, { events: [{ ...event, facts: [{ name: 'n', value }] }] }))
    expect(port.events.get().problem).toBeNull()
  })

  it('keeps no more than the newest 150', () => {
    const many = Array.from({ length: EVENTS_KEPT }, (_, i) => ({ ...event, event_id: String(i) }))
    const next = withEvent({ events: many }, { ...event, event_id: 'new' })
    expect(EVENTS_KEPT).toBe(150)
    expect(next.events).toHaveLength(150)
    expect(next.events[0]?.event_id).toBe('new')
    expect(next.events.at(-1)?.event_id).toBe('148')
  })
})
