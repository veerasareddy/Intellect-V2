import { beforeEach, describe, expect, it, vi } from 'vitest'
import { z } from 'zod'
import type { ConfigApply, ConfigDraftSaved, ConfigInForceItem, ConfigOutcome, ConfigSaveDraft, ConfigSection, ConfigSnapshot, ConfigWaitingItem, SystemVersion } from '@/contract/types'
import { ACCEPTED, contractSchema, createBridge, insideApp } from './bridge'
import type { Answer, TopicEvent, Transport } from './bridge'

const tauri = vi.hoisted(() => ({
  invoke: vi.fn<(command: string, args: Record<string, unknown>) => Promise<unknown>>(() => Promise.resolve(null)),
  isTauri: vi.fn(() => false),
  channels: [] as ((message: unknown) => void)[],
}))
vi.mock('@tauri-apps/api/core', () => ({
  invoke: tauri.invoke,
  isTauri: tauri.isTauri,
  Channel: class {
    readonly id: number
    constructor(onMessage: (message: unknown) => void) { this.id = tauri.channels.push(onMessage) }
  },
}))
const callsAtImport = tauri.invoke.mock.calls.length + tauri.isTauri.mock.calls.length

// The schemas a caller writes: one query, one command and the `config` topic.
const VERSION = contractSchema<SystemVersion>()(z.strictObject({ build_version: z.string(), build_commit: z.string(), contract_version: z.string() }))
const SETTING = z.union([z.boolean(), z.number(), z.string(), z.array(z.string()), z.null()])
const WAITING = contractSchema<ConfigWaitingItem>()(z.strictObject({ field: z.string(), in_force: SETTING, value: SETTING, version: z.int(), waits_for: z.enum(['NEXT_FLAT', 'RESTART']) }))
const SECTION = contractSchema<ConfigSection>()(z.strictObject({ version: z.int(), values: z.record(z.string(), SETTING), waiting: z.array(WAITING) }))
const SAVED = contractSchema<ConfigDraftSaved>()(z.strictObject({ draft_hash: z.string(), command_id: z.string() }))
const IN_FORCE = contractSchema<ConfigInForceItem>()(z.strictObject({ field: z.string(), value: SETTING, version: z.int() }))
const APPLIED = z.strictObject({ state: z.literal('APPLIED'), command_id: z.string().nullable(), version: z.int(), applied_ts_ns: z.number(), waiting: z.array(WAITING) })
const CONFIG = {
  snapshot: contractSchema<ConfigSnapshot>()(z.strictObject({ version: z.int(), waiting: z.array(WAITING) })),
  delta: contractSchema<ConfigOutcome>()(z.discriminatedUnion('state', [
    APPLIED,
    z.strictObject({ state: z.literal('REJECTED'), command_id: z.string().nullable(), reason_code: z.string(), evidence: z.record(z.string(), z.unknown()) }),
    z.strictObject({ state: z.literal('IN_FORCE'), fields: z.array(IN_FORCE) }),
  ])),
}

const version: SystemVersion = { build_version: '2.0.0', build_commit: 'abc', contract_version: 'def' }
const refusal = { reason_code: 'INVALID_SHAPE', message: 'body does not match', evidence: { field: 'body' } }
const draft: ConfigSaveDraft = { values: { 'backups.keep': 15 } }
const apply: ConfigApply = { draft_hash: '9f1c', reauth: null }
const NOW = 0x019b76daa87b

interface Call { command: string; args: Record<string, unknown> }

function fake(reply: (call: Call) => unknown = () => null, byte?: number) {
  const calls: Call[] = []
  const channels: ((message: unknown) => void)[] = []
  let draws = 0
  const transport: Transport = {
    invoke: (command, args) => {
      const call = { command, args }
      calls.push(call)
      return new Promise((resolve) => { resolve(reply(call)) })
    },
    channel: (onMessage) => { channels.push(onMessage); return `channel ${channels.length}` },
    now: () => NOW,
    randomBytes: (length) => { draws += 1; return new Uint8Array(length).fill(byte ?? draws) },
  }
  const send = (message: unknown) => { channels.forEach((channel) => { channel(message) }) }
  const sent = (command: string) => calls.filter((call) => call.command === command).map((call) => call.args)
  return { bridge: createBridge(transport), calls, send, sent }
}

const fail = (value: unknown) => (): never => { throw value }
const flush = () => new Promise<void>((resolve) => { setTimeout(resolve) })

/** `fromShell` is there for a call rejected with a text only; its own test holds it. */
function errorOf<T>(answer: Answer<T>): string {
  expect(Object.keys(answer).filter((key) => key !== 'fromShell')).toEqual(['kind', 'message'])
  expect(answer.kind).toBe('bridge_error')
  return answer.kind === 'bridge_error' ? answer.message : ''
}

const envelopeSent = z.object({ request: z.object({ command_id: z.string(), idempotency_key: z.string(), body: z.unknown() }) })
const envelopes = (args: Record<string, unknown>[]) => args.map((arg) => envelopeSent.parse(arg).request)

describe('query', () => {
  it('sends the operation under its command name and gives the checked answer', async () => {
    const { bridge, calls } = fake(() => version)
    expect(await bridge.query('system.version', {}, VERSION)).toEqual({ kind: 'answer', data: version })
    await bridge.query('config.section', { section: 'backups' }, SECTION)
    expect(calls).toEqual([
      { command: 'system_version', args: { request: {} } },
      { command: 'config_section', args: { request: { section: 'backups' } } },
    ])
  })

  it.each([
    ['a missing field', { build_version: '2.0.0', build_commit: 'abc' }],
    ['a wrong type', { ...version, build_commit: 7 }],
    ['an unknown field', { ...version, extra: true }],
    ['null', null],
    ['nothing', undefined],
    ['a text', 'ok'],
  ])('reports %s as a bridge error, never a default', async (_name, reply) => {
    const { bridge } = fake(() => reply)
    expect(errorOf(await bridge.query('system.version', {}, VERSION))).toContain('system.version')
  })

  it.each([['resolves', () => refusal], ['rejects', fail(refusal)]])('gives a refusal as a value when the transport %s with it', async (_how, reply) => {
    const { bridge } = fake(reply)
    expect(await bridge.query('system.version', {}, VERSION)).toEqual({ kind: 'refused', refusal })
  })

  it.each([
    ['an error', fail(new Error('ipc down')), 'ipc down'],
    ['a text', fail('Command not allowed by ACL'), 'not allowed'],
    ['a refusal with an unknown field', fail({ ...refusal, extra: 1 }), 'system.version'],
    ['a refusal without its evidence', () => ({ reason_code: 'X', message: 'y' }), 'system.version'],
  ])('reports a transport failure with %s as a bridge error', async (_name, reply, text) => {
    const { bridge } = fake(reply)
    expect(errorOf(await bridge.query('system.version', {}, VERSION))).toContain(text)
  })

  it('tells a failed start of the host from a rejection with a text and from any other', async () => {
    const reason = 'The folder cannot be written.\nFree "disk" space.'
    const rejected = (value: unknown) => fake(fail(value)).bridge.query('system.version', {}, VERSION)
    expect(await rejected({ start_failed: reason })).toMatchObject({ kind: 'bridge_error', startFailed: reason })
    expect(await rejected({ start_failed: reason })).not.toHaveProperty('fromShell')
    expect(await rejected(reason)).toMatchObject({ kind: 'bridge_error', fromShell: true })
    expect(await rejected(reason)).not.toHaveProperty('startFailed')
    for (const other of [new Error(reason), { start_failed: reason, extra: 1 }, { start_failed: 1 }]) {
      expect(await rejected(other)).not.toHaveProperty('startFailed')
      expect(await rejected(other)).not.toHaveProperty('fromShell')
    }
    // Only a rejection says so, never an answer.
    expect(await fake(() => ({ start_failed: reason })).bridge.query('system.version', {}, VERSION)).not.toHaveProperty('startFailed')
  })
})

describe('the answer types', () => {
  it('takes only the schema of the operation or topic, which the compiler checks', () => {
    const { bridge, calls } = fake()
    // @ts-expect-error the schema of system.version is not the one of config.section
    void bridge.query('config.section', { section: 'backups' }, VERSION)
    // @ts-expect-error one field more than the answer of system.version
    void bridge.query('system.version', {}, VERSION.extend({ extra: z.string() }))
    // @ts-expect-error an accepted answer is not a saved draft
    bridge.command('config.save_draft', draft, ACCEPTED)
    // @ts-expect-error a saved draft has a field that an accepted answer has not
    bridge.command('config.apply', apply, SAVED)
    // @ts-expect-error a field that can be left out is missing in the schema
    contractSchema<{ id: string; note?: string }>()(z.strictObject({ id: z.string() }))
    contractSchema<{ id: string; note?: string }>()(z.strictObject({ id: z.string(), note: z.exactOptional(z.string()) }))
    // @ts-expect-error the snapshot and delta schemas are swapped
    bridge.subscribe('config', { snapshot: CONFIG.delta, delta: CONFIG.snapshot }, () => undefined)
    expect(calls.map((call) => call.command)).toEqual(['config_section', 'system_version', 'subscribe'])
  })
})

describe('a rejection that cannot be written as text', () => {
  const circular: Record<string, unknown> = {}
  circular.self = circular

  it.each([['a circular object', circular], ['a big integer', 1n]])('is still a bridge error, not an exception, for %s', async (_name, rejection) => {
    const { bridge } = fake(fail(rejection))
    expect(errorOf(await bridge.query('system.version', {}, VERSION))).toContain('system.version')
  })
})

describe('command', () => {
  const answered = () => ({ draft_hash: '9f1c', command_id: 'any' })

  it('sends the envelope and checks the answer', async () => {
    const { bridge, calls } = fake(answered)
    const result = await bridge.command('config.save_draft', draft, SAVED).send()
    expect(result).toEqual({ kind: 'answer', data: answered() })
    expect(calls.map((call) => call.command)).toEqual(['config_save_draft'])
    expect(envelopes(calls.map((call) => call.args))[0]?.body).toEqual(draft)
  })

  it('checks an accepted answer', async () => {
    const good = fake(() => ({ command_id: 'x' }))
    expect(await good.bridge.command('config.apply', apply, ACCEPTED).send()).toEqual({ kind: 'answer', data: { command_id: 'x' } })
    expect(good.calls[0]?.command).toBe('config_apply')
    const bad = fake(() => ({ accepted: true }))
    errorOf(await bad.bridge.command('config.apply', apply, ACCEPTED).send())
  })

  it.each([
    [0xff, '019b76da-a87b-7fff-bfff-ffffffffffff', 'ff'.repeat(32)],
    [0x00, '019b76da-a87b-7000-8000-000000000000', '00'.repeat(32)],
  ])('writes the known time and the random byte %i as a version-7 id and a 32-byte key', async (byte, id, key) => {
    const { bridge, calls } = fake(answered, byte)
    await bridge.command('config.save_draft', draft, SAVED).send()
    expect(envelopes(calls.map((call) => call.args))).toEqual([{ command_id: id, idempotency_key: key, body: draft }])
  })

  it('keeps id, key and body when the same action is sent again after a bridge error', async () => {
    let attempts = 0
    const { bridge, calls } = fake(() => {
      attempts += 1
      if (attempts === 1) throw new Error('ipc down')
      return answered()
    })
    const body = structuredClone(draft)
    const action = bridge.command('config.save_draft', body, SAVED)
    errorOf(await action.send())
    body.values['backups.keep'] = 99
    expect((await action.send()).kind).toBe('answer')
    const [first, second] = envelopes(calls.map((call) => call.args))
    expect(second).toEqual(first)
    expect(second?.body).toEqual(draft)
  })

  it('gives the same body a new id and key when it is a new action', async () => {
    const { bridge, calls } = fake(answered)
    await bridge.command('config.save_draft', draft, SAVED).send()
    await bridge.command('config.save_draft', draft, SAVED).send()
    const [first, second] = envelopes(calls.map((call) => call.args))
    expect(second?.command_id).not.toBe(first?.command_id)
    expect(second?.idempotency_key).not.toBe(first?.idempotency_key)
  })
})

const message = (kind: string, seq: number, data: unknown) => ({ v: 1, topic: 'config', kind, seq, ts_ns: 1_762_960_000_123_000_000, data })
const applied = (version: number, waiting: unknown[] = []) => ({ state: 'APPLIED', command_id: 'any', version, applied_ts_ns: 1_794_508_200_000_000_000, waiting })
const snapshot = (seq: number) => message('snapshot', seq, { version: seq, waiting: [] })
const delta = (seq: number) => message('delta', seq, applied(seq))

function listening(reply?: (call: Call) => unknown) {
  const transport = fake(reply)
  const events: TopicEvent<ConfigSnapshot, ConfigOutcome>[] = []
  const unsubscribe = transport.bridge.subscribe('config', CONFIG, (event) => { events.push(event) })
  const seen = () => events.map((event) => {
    if (event.kind === 'snapshot') return `snapshot ${event.data.version}`
    if (event.kind === 'delta') return `delta ${event.data.state === 'APPLIED' ? event.data.version : '?'}`
    return event.kind
  })
  const resyncs = () => transport.sent('resync')
  const push = (...messages: unknown[]) => { messages.forEach(transport.send) }
  return { ...transport, events, seen, resyncs, push, unsubscribe }
}

const RESYNC = { request: { op: 'resync', topic: 'config' } }

describe('subscribe', () => {
  it('subscribes with a channel and delivers a snapshot and its deltas', () => {
    const topic = listening()
    topic.push(snapshot(5), delta(6), delta(7))
    expect(topic.calls).toEqual([{ command: 'subscribe', args: { request: { op: 'subscribe', topics: ['config'] }, channel: 'channel 1' } }])
    expect(topic.seen()).toEqual(['snapshot 5', 'delta 6', 'delta 7'])
  })

  it('asks once for a resync at a gap and drops deltas until the next snapshot', () => {
    const topic = listening()
    topic.push(snapshot(1), delta(3), delta(4), delta(2))
    expect(topic.seen()).toEqual(['snapshot 1', 'stale'])
    expect(topic.resyncs()).toEqual([RESYNC])
    topic.push(snapshot(9), delta(10))
    expect(topic.seen()).toEqual(['snapshot 1', 'stale', 'snapshot 9', 'delta 10'])
    topic.push(delta(12))
    expect(topic.resyncs()).toEqual([RESYNC, RESYNC])
  })

  it('says once, at the gap, that the data is not current until the next snapshot', () => {
    const topic = listening()
    topic.push(snapshot(1), delta(3))
    expect(topic.events.at(-1)).toEqual({ kind: 'stale' })
    topic.push(delta(4), delta(5))
    expect(topic.seen()).toEqual(['snapshot 1', 'stale'])
    topic.push(snapshot(8), delta(20))
    expect(topic.seen()).toEqual(['snapshot 1', 'stale', 'snapshot 8', 'stale'])
  })

  it.each([['an equal', 5], ['a lower', 4]])('treats %s seq in a delta as a gap', (_name, seq) => {
    const topic = listening()
    topic.push(snapshot(4), delta(5), delta(seq), delta(6))
    expect(topic.seen()).toEqual(['snapshot 4', 'delta 5', 'stale'])
    expect(topic.resyncs()).toEqual([RESYNC])
  })

  it('takes a snapshot with any seq as the new start', () => {
    const topic = listening()
    topic.push(snapshot(9), snapshot(2), delta(3))
    expect(topic.seen()).toEqual(['snapshot 9', 'snapshot 2', 'delta 3'])
    expect(topic.resyncs()).toEqual([])
  })

  it('asks for a resync, with nothing to mark as stale, when the first message is a delta', () => {
    const topic = listening()
    topic.push(delta(1), delta(2))
    expect(topic.seen()).toEqual([])
    expect(topic.resyncs()).toEqual([RESYNC])
  })

  it.each([
    ['another version', { ...delta(2), v: 2 }],
    ['another topic', { ...delta(2), topic: 'orders' }],
    ['another kind', { ...delta(2), kind: 'patch' }],
    ['an unknown field', { ...delta(2), extra: 1 }],
    ['a text as ts_ns', { ...delta(2), ts_ns: '1' }],
    ['a seq with a fraction', { ...delta(2), seq: 1.5 }],
    ['the data of the other kind', message('delta', 2, { version: 2, waiting: [] })],
    ['an unknown field in the data', message('snapshot', 2, { version: 2, waiting: [], extra: 1 })],
    ['an applied delta that names a section', message('delta', 2, { ...applied(2), section: 'backups' })],
    ['no envelope', 'hello'],
  ])('shows a message with %s as an error, delivers nothing of it and resyncs', (_name, bad) => {
    const topic = listening()
    topic.push(snapshot(1), bad, delta(2))
    expect(topic.seen()).toEqual(['snapshot 1', 'bridge_error'])
    expect(topic.events[1]).toEqual({ kind: 'bridge_error', message: expect.stringContaining('config') as string })
    expect(topic.resyncs()).toEqual([RESYNC])
  })

  it.each([['a failure', fail(new Error('ipc down')), 'bridge_error'], ['a refusal', fail(refusal), 'refused']])('shows %s of the subscribe call to the listener', async (_name, reply, kind) => {
    const topic = listening(reply)
    await flush()
    expect(topic.seen()).toEqual([kind])
  })

  it('shows a failed resync and asks again at the next delta', async () => {
    const topic = listening((call) => (call.command === 'resync' ? fail(new Error('ipc down'))() : null))
    topic.push(snapshot(1), delta(3))
    await flush()
    expect(topic.seen()).toEqual(['snapshot 1', 'stale', 'bridge_error'])
    topic.push(delta(4))
    expect(topic.resyncs()).toEqual([RESYNC, RESYNC])
  })

  it('stops delivering at unsubscribe and sends the call', async () => {
    const topic = listening()
    topic.push(snapshot(1))
    const stopped = topic.unsubscribe()
    topic.push(delta(2), delta(9), 'hello')
    expect(await stopped).toEqual({ kind: 'answer', data: null })
    expect(topic.seen()).toEqual(['snapshot 1'])
    expect(topic.calls.map((call) => call.command)).toEqual(['subscribe', 'unsubscribe'])
    expect(topic.sent('unsubscribe')).toEqual([{ request: { op: 'unsubscribe', topics: ['config'] } }])
  })

  it('reports an unexpected answer of a transport call as a bridge error', async () => {
    const topic = listening((call) => (call.command === 'unsubscribe' ? 'done' : null))
    errorOf(await topic.unsubscribe())
  })
})

describe('the config shapes of 19 §4', () => {
  const item: ConfigWaitingItem = { field: 'market.option_bar_sessions', in_force: 5, value: 7, version: 44, waits_for: 'RESTART' }
  const section: ConfigSection = { version: 44, values: { 'instrument.SPX.strike_window': 20, 'market.option_bar_sessions': 5 }, waiting: [item] }
  const asked = (reply: unknown) => fake(() => reply).bridge.query('config.section', { section: 'Instruments' }, SECTION)

  it('gives the answer of config.section as it was sent', async () => {
    expect(await asked(section)).toEqual({ kind: 'answer', data: section })
  })

  it.each([
    ['without its version', { values: section.values, waiting: section.waiting }],
    ['without its waiting list', { version: section.version, values: section.values }],
    ['that still names its section', { ...section, section: 'Instruments' }],
  ])('reports an answer of config.section %s as a bridge error', async (_name, reply) => {
    expect(errorOf(await asked(reply))).toContain('config.section')
  })

  it('delivers a snapshot and an applied delta with a waiting item as they were sent', () => {
    const topic = listening()
    const held: ConfigSnapshot = { version: 44, waiting: [item] }
    topic.push(message('snapshot', 1, held), message('delta', 2, applied(45, [{ ...item, waits_for: 'NEXT_FLAT' }])))
    expect(topic.events).toEqual([
      { kind: 'snapshot', data: held },
      { kind: 'delta', data: applied(45, [{ ...item, waits_for: 'NEXT_FLAT' }]) },
    ])
  })

  it('delivers a delta of waiting values that took effect as it was sent', () => {
    const topic = listening()
    const took = { state: 'IN_FORCE', fields: [{ field: 'market.option_bar_sessions', value: 7, version: 44 }] }
    topic.push(snapshot(1), message('delta', 2, took))
    expect(topic.events[1]).toEqual({ kind: 'delta', data: took })
  })

  it('reads the waiting item with one schema in the three lists', () => {
    for (const list of [SECTION.shape.waiting, CONFIG.snapshot.shape.waiting, APPLIED.shape.waiting]) expect(list.element).toBe(WAITING)
  })

  it.each([
    ['an unknown field', { ...item, extra: 1 }],
    ['an unknown wait', { ...item, waits_for: 'NEVER' }],
    ['no value in force', { field: item.field, value: item.value, version: item.version, waits_for: item.waits_for }],
  ])('refuses a waiting item with %s', async (_name, bad) => {
    errorOf(await asked({ ...section, waiting: [bad] }))
    for (const sent of [message('snapshot', 1, { version: 44, waiting: [bad] }), message('delta', 1, applied(44, [bad]))]) {
      const topic = listening()
      topic.push(sent)
      expect(topic.seen()).toEqual(['bridge_error'])
    }
  })
})

describe('the Tauri transport', () => {
  beforeEach(() => { tauri.invoke.mockClear() })

  it('is not touched by the import', () => {
    expect(callsAtImport).toBe(0)
  })

  it('says whether the page runs inside the app', () => {
    expect(insideApp()).toBe(false)
    tauri.isTauri.mockReturnValueOnce(true)
    expect(insideApp()).toBe(true)
  })

  it('calls invoke and a Channel, with ids from the clock and Web Crypto', async () => {
    const bridge = createBridge()
    const before = Date.now()
    await bridge.command('config.apply', apply, ACCEPTED).send()
    await bridge.command('config.apply', apply, ACCEPTED).send()
    const after = Date.now()
    const sent = envelopes(tauri.invoke.mock.calls.map(([, args]) => args))
    for (const envelope of sent) {
      expect(envelope.command_id).toMatch(/^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/)
      expect(envelope.idempotency_key).toMatch(/^[0-9a-f]{64}$/)
      const time = Number.parseInt(envelope.command_id.replace('-', '').slice(0, 12), 16)
      expect(time).toBeGreaterThanOrEqual(before)
      expect(time).toBeLessThanOrEqual(after)
    }
    expect(new Set(sent.map((envelope) => envelope.command_id)).size).toBe(2)
    expect(new Set(sent.map((envelope) => envelope.idempotency_key)).size).toBe(2)
  })

  it('delivers what the channel receives', () => {
    const events: string[] = []
    void createBridge().subscribe('config', CONFIG, (event) => { events.push(event.kind) })
    tauri.channels.at(-1)?.(snapshot(1))
    expect(events).toEqual(['snapshot'])
  })
})
