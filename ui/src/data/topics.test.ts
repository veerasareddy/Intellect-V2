// The one copy of a topic (19 §5). It runs on the real bridge; only the transport is a stand-in, and
// its messages are TEST MESSAGES written here, not recordings of the engine.
import { describe, expect, it, vi } from 'vitest'
import { z } from 'zod'
import { createBridge, type TopicEvent, type Transport } from './bridge'
import { topicCopies } from './topics'
import type { ConfigOutcome, ConfigSnapshot } from '@/contract/types'

/** What the messages hold is checked by the bridge's own tests; here it is taken as it comes. */
const SCHEMAS = { snapshot: z.custom<ConfigSnapshot>(), delta: z.custom<ConfigOutcome>() }
const message = (kind: string, seq: number, data: unknown) => ({ v: 1, topic: 'config', kind, seq, ts_ns: 1, data })
const snapshot = (seq: number) => message('snapshot', seq, { version: seq, waiting: [] })
const delta = (seq: number) => message('delta', seq, { state: 'APPLIED', version: seq, applied_ts_ns: 1, waiting: [] })
const flush = () => new Promise<void>((resolve) => { setTimeout(resolve) })

function fake(reply: (command: string) => unknown = () => null) {
  const sent: string[] = []
  const channels: ((message: unknown) => void)[] = []
  const transport: Transport = {
    invoke: (command, args) => {
      const request = args.request as { op?: string; topic?: string; topics?: string[] }
      sent.push(`${command} ${request.topic ?? request.topics?.join(',') ?? ''}`)
      return new Promise((resolve) => { resolve(reply(command)) })
    },
    channel: (onMessage) => { channels.push(onMessage); return channels.length - 1 },
    now: () => 0,
    randomBytes: (length) => new Uint8Array(length),
  }
  const bridge = createBridge(transport)
  const keys: string[] = []
  const applied: number[] = []
  const config = topicCopies<ConfigSnapshot, ConfigOutcome>(
    (key, listener) => { keys.push(key); return bridge.subscribe('config', SCHEMAS, listener) },
    (held, change) => {
      if (change.state !== 'APPLIED') return held
      applied.push(change.version)
      return { version: held.version + 100, waiting: change.waiting }
    },
  )
  /** Sends on the channel of the `n`th subscription, the newest if none is named. */
  const push = (messageSent: unknown, n = channels.length - 1) => { channels[n]?.(messageSent) }
  const resyncs = () => sent.filter((call) => call.startsWith('resync')).length
  return { config, sent, push, resyncs, keys, applied, channels }
}

/** A reader that keeps what it was told. */
function reader<T>(copy: { get: () => T; subscribe: (told: () => void) => () => void }) {
  const seen: T[] = []
  const leave = copy.subscribe(() => { seen.push(copy.get()) })
  return { seen, leave }
}

const EMPTY = { data: null, current: false, problem: null }
const held = (version: number, current = true) => ({ data: { version, waiting: [] }, current, problem: null })

describe('one copy of a topic', () => {
  it('holds nothing before the snapshot, and no subscription before the first reader', () => {
    const t = fake()
    const copy = t.config()
    expect(copy.get()).toEqual(EMPTY)
    expect(t.sent).toEqual([])
    reader(copy)
    expect(copy.get()).toEqual(EMPTY)
    expect(t.sent).toEqual(['subscribe config'])
  })

  it('takes the snapshot, then applies each change by seq to the held copy', () => {
    const t = fake()
    const r = reader(t.config())
    t.push(snapshot(4))
    t.push(delta(5))
    t.push(delta(6))
    expect(t.applied).toEqual([5, 6])
    expect(r.seen).toEqual([held(4), held(104), held(204)])
  })

  it('gives a second reader the same copy and causes no second subscription', () => {
    const t = fake()
    const first = reader(t.config())
    t.push(snapshot(1))
    const second = reader(t.config())
    expect(t.config().get()).toEqual(held(1))
    t.push(delta(2))
    expect(second.seen).toEqual([held(101)])
    expect(first.seen.at(-1)).toBe(second.seen.at(-1))
    expect(t.sent).toEqual(['subscribe config'])
  })

  it('keeps one copy for each key, and says which key to open', () => {
    const t = fake()
    expect(t.config('SPX')).toBe(t.config('SPX'))
    expect(t.config('SPY')).not.toBe(t.config('SPX'))
    expect(t.config()).toBe(t.config(''))
    reader(t.config('SPX'))
    reader(t.config('SPY'))
    expect(t.keys).toEqual(['SPX', 'SPY'])
    t.push(snapshot(3), 0)
    expect(t.config('SPX').get()).toEqual(held(3))
    expect(t.config('SPY').get()).toEqual(EMPTY)
  })

  it('goes on while one of two readers leaves, and ends with the last', () => {
    const t = fake()
    const first = reader(t.config())
    const second = reader(t.config())
    first.leave()
    t.push(snapshot(1))
    expect(first.seen).toEqual([])
    expect(second.seen).toEqual([held(1)])
    expect(t.sent).toEqual(['subscribe config'])
    second.leave()
    expect(t.sent).toEqual(['subscribe config', 'unsubscribe config'])
    expect(t.config().get()).toEqual(EMPTY)
  })

  it('counts two readers that are the same function, and a reader that leaves twice once', () => {
    const t = fake()
    const told = () => undefined
    const first = t.config().subscribe(told)
    const second = t.config().subscribe(told)
    first()
    first()
    expect(t.sent).toEqual(['subscribe config'])
    second()
    second()
    expect(t.sent).toEqual(['subscribe config', 'unsubscribe config'])
  })

  it('starts from a snapshot when a reader comes back, and hears nothing of the old subscription', () => {
    const t = fake()
    const first = reader(t.config())
    t.push(snapshot(9))
    first.leave()
    const again = reader(t.config())
    expect(t.config().get()).toEqual(EMPTY)
    t.push(delta(10), 0) // still on the way from the subscription that ended
    expect(again.seen).toEqual([])
    t.push(delta(10)) // a change before the snapshot of the new one is not applied
    expect(t.config().get()).toEqual(EMPTY)
    expect(t.resyncs()).toBe(1)
    t.push(snapshot(20))
    expect(again.seen).toEqual([held(20)])
  })
})

describe('a change that is lost, doubled or out of order', () => {
  it.each([['a lost change', 7], ['a change that comes twice', 5], ['a change out of order', 4]])(
    'marks the copy stale at %s, asks for one resync and applies nothing until the snapshot',
    (_name, seq) => {
      const t = fake()
      const r = reader(t.config())
      t.push(snapshot(4))
      t.push(delta(5))
      t.push(delta(seq))
      t.push(delta(8)) // a change while the resync runs
      t.push(delta(9))
      expect(t.resyncs()).toBe(1)
      expect(t.applied).toEqual([5])
      expect(r.seen.at(-1)).toEqual(held(104, false))
      t.push(snapshot(30))
      expect(r.seen.at(-1)).toEqual(held(30))
      t.push(delta(31))
      expect(r.seen.at(-1)).toEqual(held(130))
      expect(t.resyncs()).toBe(1)
    },
  )
})

describe('a lost connection', () => {
  it.each([
    ['a failure', () => { throw new Error('ipc down') }, 'The call subscribe failed: ipc down'],
    ['a refusal', () => ({ reason_code: 'NOT_LOGGED_IN', message: 'Sign in first', evidence: {} }), 'Sign in first (NOT_LOGGED_IN)'],
  ])('shows %s of the subscription as a problem, with no data made up', async (_name, reply, problem) => {
    const t = fake(reply)
    const r = reader(t.config())
    await flush()
    expect(r.seen.at(-1)).toEqual({ data: null, current: false, problem })
  })

  it('keeps the data as stale when a message cannot be read, until the next snapshot', () => {
    const t = fake()
    const r = reader(t.config())
    t.push(snapshot(1))
    t.push('not a message')
    expect(r.seen.at(-1)).toMatchObject({ data: { version: 1 }, current: false })
    expect(r.seen.at(-1)?.problem).toContain('config')
    t.push(snapshot(2))
    expect(r.seen.at(-1)).toEqual(held(2))
  })

  it('opens a new subscription on retry, shows the old data as stale and starts again from a snapshot', () => {
    const t = fake()
    const r = reader(t.config())
    t.push(snapshot(6))
    t.push('not a message')
    t.config().retry()
    expect(t.sent.filter((call) => call.startsWith('subscribe') || call.startsWith('unsubscribe'))).toEqual(['subscribe config', 'unsubscribe config', 'subscribe config'])
    expect(r.seen.at(-1)).toEqual(held(6, false))
    t.push(delta(7)) // no snapshot of the new subscription yet
    expect(t.applied).toEqual([])
    t.push(snapshot(8))
    expect(r.seen.at(-1)).toEqual(held(8))
  })

  it('shows a current copy as stale while its new subscription has no snapshot yet', () => {
    const t = fake()
    const r = reader(t.config())
    t.push(snapshot(6))
    t.config().retry()
    expect(r.seen.at(-1)).toEqual(held(6, false))
  })

  // The bridge already holds such a change back; the copy does not lean on that.
  it('applies no change to a copy that is not current', () => {
    let send: (event: TopicEvent<number, number>) => void = () => undefined
    const sum = topicCopies<number, number>((_key, listener) => { send = listener; return () => Promise.resolve() }, (held, change) => held + change)()
    sum.subscribe(() => undefined)
    send({ kind: 'snapshot', data: 1 })
    send({ kind: 'stale' })
    send({ kind: 'delta', data: 10 })
    expect(sum.get()).toEqual({ data: 1, current: false, problem: null })
  })

  it('leaves no subscription open when the last reader leaves while retry tells it', () => {
    const t = fake()
    const copy = t.config()
    let leaving = false
    const leave: () => void = copy.subscribe(() => { if (leaving) leave() })
    t.push(snapshot(1))
    leaving = true
    copy.retry()
    expect(t.sent).toEqual(['subscribe config', 'unsubscribe config', 'subscribe config', 'unsubscribe config'])
    expect(copy.get()).toEqual(EMPTY)
  })

  it('starts one new subscription for a reader that asks for a retry whenever the copy is not current', () => {
    const t = fake()
    const copy = t.config()
    const calls = () => t.sent.filter((call) => /^(un)?subscribe/.test(call))
    copy.subscribe(() => { if (!copy.get().current) copy.retry() })
    t.push(snapshot(1))
    t.push('not a message')
    expect(calls()).toEqual(['subscribe config', 'unsubscribe config', 'subscribe config'])
    t.push(snapshot(2))
    expect(copy.get()).toEqual(held(2))
    t.push('not a message') // the next failure is healed as well
    expect(calls()).toHaveLength(5)
  })

  it('is not current after a change that could not be applied, until retry heals it', () => {
    let send: (event: TopicEvent<number, number>) => void = () => undefined
    const sum = topicCopies<number, number>((_key, listener) => { send = listener; return () => Promise.resolve() }, (held, change) => {
      if (change === 0) throw new Error('no such row')
      return held + change
    })()
    sum.subscribe(() => undefined)
    send({ kind: 'snapshot', data: 1 })
    send({ kind: 'delta', data: 0 })
    expect(sum.get()).toEqual({ data: 1, current: false, problem: 'A change could not be applied: no such row' })
    send({ kind: 'delta', data: 10 })
    expect(sum.get().data).toBe(1)
    sum.retry()
    send({ kind: 'snapshot', data: 5 })
    expect(sum.get()).toEqual({ data: 5, current: true, problem: null })
  })

  it('tells the readers after one that throws, and lets the error be seen', () => {
    const later: (() => void)[] = []
    vi.stubGlobal('queueMicrotask', (task: () => void) => { later.push(task) })
    const t = fake()
    t.config().subscribe(() => { throw new Error('a broken reader') })
    const second = reader(t.config())
    t.push(snapshot(1))
    vi.unstubAllGlobals()
    expect(second.seen).toEqual([held(1)])
    expect(later).toHaveLength(1)
    expect(later[0]).toThrow('a broken reader')
  })

  it('opens nothing on retry while nobody reads', () => {
    const t = fake()
    t.config().retry()
    expect(t.sent).toEqual([])
  })
})
