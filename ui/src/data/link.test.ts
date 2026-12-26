// The heartbeat of 19 §5, through the real bridge. The transport is a stand-in that holds the time and
// the timers, and its messages are TEST MESSAGES written here, not recordings of the engine.
import { afterEach, describe, expect, it, vi } from 'vitest'
import { z } from 'zod'
import type { ConfigOutcome, ConfigSnapshot, SystemStatus } from '@/contract/types'
import { createBridge, onLocked, type Transport } from './bridge'

/** What the topic messages hold is checked by the bridge's own tests; here it is taken as it comes. */
const SCHEMAS = { snapshot: z.custom<ConfigSnapshot>(), delta: z.custom<ConfigOutcome>() }
const message = (kind: string, seq: number, data: unknown) => ({ v: 1, topic: 'config', kind, seq, ts_ns: 1, data })
const snapshot = (seq: number) => message('snapshot', seq, { version: seq, waiting: [] })
const delta = (seq: number) => message('delta', seq, { state: 'APPLIED', version: seq, applied_ts_ns: 1, waiting: [] })
const HEARTBEAT = { v: 1, kind: 'heartbeat', ts_ns: 1_794_493_859_000_000_000 }
const flush = () => new Promise<void>((resolve) => { setImmediate(resolve) })
const locked = { reason_code: 'NOT_LOGGED_IN', message: 'Sign in first', evidence: {} }

interface Timer { at: number; run: () => void }

/** Time that only the test moves, and the timers that wait for it. */
function clock() {
  let now = 0
  const timers = new Set<Timer>()
  const after = (ms: number, run: () => void) => {
    const timer = { at: now + ms, run }
    timers.add(timer)
    return () => { timers.delete(timer) }
  }
  const pass = async (ms: number) => {
    const end = now + ms
    for (;;) {
      const [due] = [...timers].filter((timer) => timer.at <= end).sort((a, b) => a.at - b.at)
      if (due === undefined) break
      timers.delete(due)
      now = due.at
      due.run()
      await flush()
    }
    now = end
  }
  return { after, pass, waiting: () => timers.size }
}

type Reply = (command: string) => unknown

function page(reply: Reply = () => null) {
  const time = clock()
  const calls: { command: string; args: Record<string, unknown> }[] = []
  const channels: ((message: unknown) => void)[] = []
  const transport: Transport = {
    invoke: (command, args) => {
      calls.push({ command, args })
      return new Promise((resolve) => { resolve(reply(command)) })
    },
    channel: (onMessage) => channels.push(onMessage) - 1,
    now: () => 0,
    randomBytes: (length) => new Uint8Array(length),
    after: time.after,
  }
  const bridge = createBridge(transport)
  const count = (command: string) => calls.filter((call) => call.command === command).length
  /** Follows the topic once more; `n` is the number of its channel. */
  const follow = (through = bridge, atStale?: (leave: () => unknown) => void) => {
    const n = channels.length
    const heard: string[] = []
    const leave = through.subscribe('config', SCHEMAS, (event) => {
      heard.push(event.kind === 'snapshot' ? `snapshot ${event.data.version}` : event.kind)
      if (event.kind === 'stale') atStale?.(leave)
    })
    const push = (sent: unknown) => { channels[n]?.(sent) }
    const beat = async () => { push(HEARTBEAT); await flush() }
    return { heard, leave, push, beat }
  }
  return { ...time, bridge, transport, calls, follow, beats: () => count('heartbeat'), resyncs: () => count('resync') }
}

describe('a heartbeat', () => {
  it('is answered once with the call heartbeat, and is no message of the topic', async () => {
    const p = page()
    const topic = p.follow()
    topic.push(snapshot(4))
    await topic.beat()
    expect(p.calls.at(-1)).toEqual({ command: 'heartbeat', args: { request: { op: 'heartbeat' } } })
    expect(p.beats()).toBe(1)
    topic.push(delta(5))
    await topic.beat()
    expect(p.beats()).toBe(2)
    expect(topic.heard).toEqual(['snapshot 4', 'delta'])
    expect(p.resyncs()).toBe(0)
  })

  it('counts on the channel of any subscription', async () => {
    const p = page()
    p.follow()
    const second = p.follow()
    await p.pass(4000)
    await second.beat()
    await p.pass(4999)
    expect(p.bridge.linkStale()).toBe(false)
    expect(p.beats()).toBe(1)
  })

  it.each([
    ['another version', { ...HEARTBEAT, v: 2 }],
    ['an unknown field', { ...HEARTBEAT, extra: 1 }],
    ['a text as ts_ns', { ...HEARTBEAT, ts_ns: '1' }],
    ['no ts_ns', { v: 1, kind: 'heartbeat' }],
    ['a topic and a seq', { ...HEARTBEAT, topic: 'config', seq: 5, data: {} }],
  ])('with %s is a bridge error and no sign of life', async (_name, bad) => {
    const p = page()
    const topic = p.follow()
    await p.pass(4000)
    topic.push(bad)
    await flush()
    expect(topic.heard).toEqual(['bridge_error'])
    expect(p.resyncs()).toBe(1)
    expect(p.beats()).toBe(0)
    await p.pass(1000)
    expect(p.bridge.linkStale()).toBe(true)
  })
})

describe('a link without a heartbeat', () => {
  it('is stale 5 s after the first subscription, and each topic in step says so once', async () => {
    const p = page()
    const first = p.follow()
    first.push(snapshot(1))
    await p.pass(4000)
    const second = p.follow()
    second.push(snapshot(1))
    const never = p.follow()
    await p.pass(999)
    expect([p.bridge.linkStale(), p.beats()]).toEqual([false, 0])
    await p.pass(1)
    expect([p.bridge.linkStale(), p.beats()]).toEqual([true, 1])
    expect(first.heard).toEqual(['snapshot 1', 'stale'])
    expect(second.heard).toEqual(['snapshot 1', 'stale'])
    expect(never.heard).toEqual([])
    await p.pass(10_000)
    expect(first.heard).toEqual(['snapshot 1', 'stale'])
  })

  it('asks every 2 s while it is stale', async () => {
    const p = page()
    p.follow()
    await p.pass(5000)
    expect(p.beats()).toBe(1)
    await p.pass(1999)
    expect(p.beats()).toBe(1)
    await p.pass(1)
    expect(p.beats()).toBe(2)
    await p.pass(2000)
    expect(p.beats()).toBe(3)
    expect(p.waiting()).toBe(1)
  })

  it('is measured from the last heartbeat', async () => {
    const p = page()
    const topic = p.follow()
    topic.push(snapshot(1))
    await p.pass(3000)
    await topic.beat()
    await p.pass(4999)
    expect(p.bridge.linkStale()).toBe(false)
    await p.pass(1)
    expect(p.bridge.linkStale()).toBe(true)
    expect(topic.heard).toEqual(['snapshot 1', 'stale'])
  })

  it('ends with a heartbeat, and the repeating with it', async () => {
    const p = page()
    const topic = p.follow()
    await p.pass(7000)
    await topic.beat()
    expect([p.bridge.linkStale(), p.beats()]).toEqual([false, 3])
    await p.pass(4999)
    expect([p.bridge.linkStale(), p.beats()]).toEqual([false, 3])
    await p.pass(1)
    expect([p.bridge.linkStale(), p.beats()]).toEqual([true, 4])
  })

  it('takes the snapshot of the topic begun again and asks for nothing more', async () => {
    const p = page()
    const topic = p.follow()
    topic.push(snapshot(9))
    await p.pass(5000)
    topic.push(snapshot(1))
    await topic.beat()
    topic.push(delta(2))
    expect(topic.heard).toEqual(['snapshot 9', 'stale', 'snapshot 1', 'delta'])
    expect(p.resyncs()).toBe(0)
  })

  // The host begins again only if it too counted the page as silent. When it did not, the resync
  // alone brings the topic back; the heartbeat never does.
  it('asks once for a resync for a topic that no snapshot has followed', async () => {
    const p = page()
    const topic = p.follow()
    const never = p.follow()
    topic.push(snapshot(1))
    await p.pass(5000)
    await topic.beat()
    await topic.beat()
    expect(p.resyncs()).toBe(1)
    expect(never.heard).toEqual([])
    topic.push(delta(2))
    expect(topic.heard).toEqual(['snapshot 1', 'stale'])
    topic.push(snapshot(7))
    topic.push(delta(8))
    expect(topic.heard).toEqual(['snapshot 1', 'stale', 'snapshot 7', 'delta'])
    expect(p.resyncs()).toBe(1)
  })

  it('ends in step when the host has begun again and also answers the resync', async () => {
    const p = page()
    const topic = p.follow()
    topic.push(snapshot(9))
    await p.pass(5000)
    await topic.beat() // before the snapshot of the new subscription
    topic.push(snapshot(1))
    topic.push(delta(2))
    topic.push(snapshot(3))
    topic.push(delta(4))
    expect(topic.heard).toEqual(['snapshot 9', 'stale', 'snapshot 1', 'delta', 'snapshot 3', 'delta'])
    expect(p.resyncs()).toBe(1)
  })

  it('asks for one resync for each topic and each time the link is stale', async () => {
    const p = page()
    const first = p.follow()
    const second = p.follow()
    for (const time of [1, 2]) {
      first.push(snapshot(time))
      second.push(snapshot(time))
      await p.pass(7000)
      await first.beat()
      await first.beat()
      expect(p.resyncs()).toBe(2 * time)
    }
  })

  it('does not ask again at a later heartbeat for a topic that it has asked for', async () => {
    const p = page((command) => { if (command === 'resync') throw new Error('ipc down') })
    const topic = p.follow()
    topic.push(snapshot(1))
    await p.pass(5000)
    await topic.beat()
    await topic.beat()
    expect(p.resyncs()).toBe(1)
  })

  it('does not take a delta after it until a snapshot', async () => {
    const p = page()
    const topic = p.follow()
    topic.push(snapshot(1))
    await p.pass(5000)
    topic.push(delta(2))
    expect(topic.heard).toEqual(['snapshot 1', 'stale'])
    expect(p.resyncs()).toBe(1)
  })

  it('holds a snapshot that came while it was stale for one repeat, and no longer', async () => {
    const p = page()
    const topic = p.follow()
    await p.pass(5000)
    topic.push(snapshot(3))
    await p.pass(2000)
    expect(topic.heard).toEqual(['snapshot 3'])
    await p.pass(2000)
    expect(topic.heard).toEqual(['snapshot 3', 'stale'])
  })

  it('takes a topic out of step that had its snapshot just before', async () => {
    const p = page()
    const topic = p.follow()
    await p.pass(5000)
    topic.push(snapshot(1))
    await topic.beat()
    await p.pass(4999)
    topic.push(snapshot(2))
    await p.pass(1)
    expect(topic.heard).toEqual(['snapshot 1', 'snapshot 2', 'stale'])
  })

  it('takes a topic out of step after 5 s also in the second silence', async () => {
    const p = page()
    const topic = p.follow()
    topic.push(snapshot(1))
    await p.pass(5000)
    topic.push(snapshot(1))
    for (let n = 0; n < 3; n += 1) {
      await topic.beat()
      await p.pass(2000)
    }
    await topic.beat()
    expect(topic.heard).toEqual(['snapshot 1', 'stale', 'snapshot 1'])
    await p.pass(5000)
    topic.push(delta(2))
    expect(topic.heard).toEqual(['snapshot 1', 'stale', 'snapshot 1', 'stale'])
  })

  it('takes a topic whose first snapshot came in a silence out of step after 5 s of the next one', async () => {
    const p = page()
    const topic = p.follow()
    await p.pass(5000)
    topic.push(snapshot(1))
    await topic.beat()
    await p.pass(5000)
    expect(topic.heard).toEqual(['snapshot 1', 'stale'])
  })
})

describe('a topic that leaves', () => {
  it('still lets a heartbeat on its channel count for those that stay', async () => {
    const p = page()
    const first = p.follow()
    p.follow()
    await p.pass(4000)
    void first.leave()
    await first.beat()
    expect(p.beats()).toBe(1)
    await p.pass(4999)
    expect(p.bridge.linkStale()).toBe(false)
  })

  it('leaves no timer when it is the last and leaves at being told that it is stale', async () => {
    const p = page()
    p.follow(p.bridge, (leave) => { void leave() }).push(snapshot(1))
    await p.pass(5000)
    expect([p.waiting(), p.bridge.linkStale()]).toEqual([0, false])
  })
})

describe('the call heartbeat', () => {
  it('is open once at most, and a call without an answer hides no silence', async () => {
    let answer: (value: null) => void = () => undefined
    const p = page((command) => (command === 'heartbeat' ? new Promise<null>((resolve) => { answer = resolve }) : null))
    const topic = p.follow()
    topic.push(snapshot(1))
    await topic.beat()
    await topic.beat()
    expect(p.beats()).toBe(1)
    await p.pass(9000)
    expect(p.beats()).toBe(1)
    expect(topic.heard).toEqual(['snapshot 1', 'stale'])
    expect(p.bridge.linkStale()).toBe(true)
    answer(null)
    await flush()
    await p.pass(2000)
    expect(p.beats()).toBe(2)
  })

  it.each([
    ['another refusal', () => ({ ...locked, reason_code: 'PLATFORM_NOT_READY' })],
    ['a failure, as when the engine has stopped,', () => { throw new Error('ipc down') }],
  ])('goes on after %s and leaves no topic in step', async (_name, reply) => {
    const p = page((command) => (command === 'heartbeat' ? reply() : null))
    const topic = p.follow()
    topic.push(snapshot(1))
    await p.pass(7000)
    expect([p.bridge.linkStale(), p.beats()]).toEqual([true, 2])
    expect(topic.heard).toEqual(['snapshot 1', 'stale'])
  })

  it('that finds no session ends the repeating until the page subscribes again', async () => {
    let session = false
    const p = page((command) => (command === 'heartbeat' && !session ? locked : null))
    const told: string[] = []
    const stop = onLocked((words) => { told.push(words) })
    const topic = p.follow()
    topic.push(snapshot(1))
    await topic.beat()
    stop()
    expect(told).toEqual(['Sign in first'])
    expect(topic.heard).toEqual(['snapshot 1', 'stale'])
    expect([p.waiting(), p.bridge.linkStale()]).toEqual([0, false])
    await topic.beat()
    await p.pass(20_000)
    expect([p.waiting(), p.beats()]).toEqual([0, 1])
    session = true
    const again = p.follow()
    await p.pass(5000)
    expect([p.bridge.linkStale(), p.beats()]).toEqual([true, 2])
    void topic.leave()
    expect(p.waiting()).toBe(1)
    void again.leave()
    expect(p.waiting()).toBe(0)
  })

  it('takes out of step, at the end of the session, also a topic just begun while stale', async () => {
    let session = true
    const p = page((command) => (command === 'heartbeat' && !session ? locked : null))
    const topic = p.follow()
    await p.pass(5000)
    topic.push(snapshot(1))
    session = false
    await p.pass(2000)
    expect(topic.heard).toEqual(['snapshot 1', 'stale'])
  })
})

describe('the end of the session', () => {
  it('takes a topic out of step whose snapshot came while the call was open', async () => {
    let answer: (value: unknown) => void = () => undefined
    const p = page((command) => (command === 'heartbeat' ? new Promise((resolve) => { answer = resolve }) : null))
    const topic = p.follow()
    await p.pass(5000)
    topic.push(snapshot(1))
    answer(locked)
    await flush()
    expect(topic.heard).toEqual(['snapshot 1', 'stale'])
  })
})

describe('the timers', () => {
  it('are none before a subscription, also with a call made', async () => {
    const p = page(() => null)
    await p.bridge.query('system.status', {}, z.custom<SystemStatus>())
    expect([p.waiting(), p.bridge.linkStale()]).toEqual([0, false])
  })

  it('end with the last topic, also while the link is stale, and begin anew', async () => {
    const p = page()
    const first = p.follow()
    const second = p.follow()
    await p.pass(6000)
    void first.leave()
    expect([p.waiting(), p.bridge.linkStale()]).toEqual([1, true])
    void second.leave()
    expect([p.waiting(), p.bridge.linkStale()]).toEqual([0, false])
    await first.beat()
    expect([p.waiting(), p.beats()]).toEqual([0, 1])
    const third = p.follow()
    await p.pass(4999)
    expect(p.bridge.linkStale()).toBe(false)
    void third.leave()
    expect(p.waiting()).toBe(0)
  })

  it('do not count a subscription that was refused', async () => {
    const p = page((command) => (command === 'subscribe' ? locked : null))
    p.follow()
    await flush()
    expect(p.waiting()).toBe(0)
  })

  it('count a subscription whose outcome is unknown', async () => {
    const p = page((command) => { if (command === 'subscribe') throw new Error('ipc down') })
    p.follow()
    await flush()
    await p.pass(5000)
    expect(p.bridge.linkStale()).toBe(true)
  })

  it('are one link for the page, however many bridges it makes', async () => {
    const p = page()
    const other = createBridge(p.transport)
    const first = p.follow()
    p.follow(other)
    await p.pass(3000)
    await first.beat()
    await p.pass(4999)
    expect([p.bridge.linkStale(), other.linkStale()]).toEqual([false, false])
    await p.pass(1)
    expect([p.bridge.linkStale(), other.linkStale(), p.beats(), p.waiting()]).toEqual([true, true, 2, 1])
  })
})

describe('a transport without timers of its own', () => {
  afterEach(() => { vi.useRealTimers() })

  it('uses those of the window', async () => {
    vi.useFakeTimers()
    const calls: string[] = []
    const transport: Transport = {
      invoke: (command) => { calls.push(command); return Promise.resolve(null) },
      channel: () => null,
      now: () => 0,
      randomBytes: (length) => new Uint8Array(length),
    }
    const bridge = createBridge(transport)
    const leave = bridge.subscribe('config', SCHEMAS, () => undefined)
    await vi.advanceTimersByTimeAsync(4999)
    expect(bridge.linkStale()).toBe(false)
    await vi.advanceTimersByTimeAsync(1)
    expect(bridge.linkStale()).toBe(true)
    expect(calls).toEqual(['subscribe', 'heartbeat'])
    await leave()
    expect(vi.getTimerCount()).toBe(0)
  })
})
