import { describe, expect, it } from 'vitest'
import type { ConfigWaitingItem } from '@/contract/types'
import type { Transport } from './bridge'
import { configEngine, KEEP_ID } from './configEngine'

interface Call { command: string; args: Record<string, unknown> }

function fake(reply: (call: Call) => unknown = () => null) {
  const calls: Call[] = []
  let push: (message: unknown) => void = () => undefined
  const transport: Transport = {
    invoke: (command, args) => {
      const call = { command, args }
      calls.push(call)
      return new Promise((resolve) => { resolve(reply(call)) })
    },
    channel: (onMessage) => { push = onMessage; return 'channel' },
    now: () => 0,
    randomBytes: (length) => new Uint8Array(length),
  }
  const port = configEngine(() => true, transport)
  if (port === null) throw new Error('no port inside the app')
  const bodies = (command: string) => calls.filter((c) => c.command === command)
    .map((c) => (c.args.request as { body: unknown }).body)
  return { port, calls, bodies, push: (message: unknown) => { push(message) } }
}

const item: ConfigWaitingItem = { field: 'market.option_bar_sessions', in_force: 5, value: 7, version: 44, waits_for: 'RESTART' }
const section = { version: 3, values: { 'backups.keep': 20 }, waiting: [item] }
const envelope = (kind: string, seq: number, data: unknown) => ({ v: 1, topic: 'config', kind, seq, ts_ns: 1, data })

describe('configEngine', () => {
  it('is nothing in a browser, and nothing is called', () => {
    let called = 0
    const transport = fake()
    expect(configEngine(() => false, { ...dummy, invoke: () => { called += 1; return Promise.resolve(null) } })).toBeNull()
    expect(called).toBe(0)
    expect(transport.calls).toEqual([])
  })

  it('reads the section of backups.keep and passes the answer, waiting list and all, as it was sent', async () => {
    const { port, calls } = fake(() => section)
    expect(await port.read()).toEqual({ kind: 'answer', data: section })
    expect(calls).toEqual([{ command: 'config_section', args: { request: { section: 'Updates & Backups' } } }])
    expect(KEEP_ID).toBe('backups.keep')
  })

  it.each([true, 20, '0.25', ['a'], null])('passes a value %j on as it was sent, in force, waiting and in the values', async (value) => {
    const answer = { version: 3, values: { 'a.setting': value }, waiting: [{ ...item, in_force: value, value }] }
    const { port } = fake(() => answer)
    expect(await port.read()).toEqual({ kind: 'answer', data: answer })
  })

  it('sends the edit by field id and then the hash it was given, and no section in either', async () => {
    const { port, bodies } = fake((c) => (c.command === 'config_save_draft' ? { command_id: 'a', draft_hash: '9f1c' } : { command_id: 'b' }))
    expect(await port.saveDraft(15)).toEqual({ kind: 'answer', data: { command_id: 'a', draft_hash: '9f1c' } })
    expect(await port.apply('9f1c')).toEqual({ kind: 'answer', data: { command_id: 'b' } })
    expect(bodies('config_save_draft')).toEqual([{ values: { 'backups.keep': 15 } }])
    expect(bodies('config_apply')).toEqual([{ draft_hash: '9f1c', reauth: null }])
  })

  it.each([
    ['a section answer with an unknown field', (p: ReturnType<typeof fake>['port']) => p.read(), { ...section, section: 'x' }],
    ['a waiting item with an unknown field', (p: ReturnType<typeof fake>['port']) => p.read(), { ...section, waiting: [{ ...item, extra: 1 }] }],
    ['a saved draft with an unknown field', (p: ReturnType<typeof fake>['port']) => p.saveDraft(15), { command_id: 'a', draft_hash: 'h', extra: 1 }],
    ['a section answer without its values', (p: ReturnType<typeof fake>['port']) => p.read(), { version: 1, waiting: [] }],
    ['a saved draft without its hash', (p: ReturnType<typeof fake>['port']) => p.saveDraft(15), { command_id: 'a' }],
    ['an accepted apply without its command', (p: ReturnType<typeof fake>['port']) => p.apply('h'), {}],
  ])('reports %s as a bridge error', async (_name, ask, reply) => {
    const { port } = fake(() => reply)
    expect((await ask(port)).kind).toBe('bridge_error')
  })

  it('gives the snapshot and both outcomes of the topic config, and unsubscribes', async () => {
    const { port, push, calls } = fake()
    const seen: unknown[] = []
    const stop = port.watch((event) => { seen.push(event) })
    const applied = { state: 'APPLIED', command_id: 'b', version: 4, applied_ts_ns: 5, waiting: [item] }
    const rejected = { state: 'REJECTED', command_id: null, reason_code: 'CONFIG_VALIDATION_FAILED', evidence: { target: 'config' } }
    push(envelope('snapshot', 0, { version: 3, waiting: [item] }))
    push(envelope('delta', 1, applied))
    push(envelope('delta', 2, rejected))
    expect(seen).toEqual([
      { kind: 'snapshot', data: { version: 3, waiting: [item] } },
      { kind: 'delta', data: applied },
      { kind: 'delta', data: rejected },
    ])
    await stop()
    expect(calls.map((c) => c.command)).toEqual(['subscribe', 'unsubscribe'])
  })

  it.each([
    ['applied', { state: 'APPLIED', version: 4, applied_ts_ns: 5, waiting: [] }],
    ['rejected', { state: 'REJECTED', reason_code: 'CONFIG_VALIDATION_FAILED', evidence: {} }],
  ])('reports an outcome %s that names no command as a bridge error', (_name, outcome) => {
    const { port, push } = fake()
    const seen: { kind: string }[] = []
    port.watch((event) => { seen.push(event) })
    push(envelope('snapshot', 0, { version: 3, waiting: [] }))
    push(envelope('delta', 1, outcome))
    expect(seen.map((event) => event.kind)).toEqual(['snapshot', 'bridge_error'])
  })
})

const dummy: Transport = { invoke: () => Promise.resolve(null), channel: () => null, now: () => 0, randomBytes: (n) => new Uint8Array(n) }
