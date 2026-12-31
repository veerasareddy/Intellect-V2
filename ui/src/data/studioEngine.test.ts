// Every answer and every message of the engine's recordings passes the checks of the data layer,
// and each command goes out in the form that was recorded.
import { readFileSync } from 'node:fs'
import { describe, expect, it, vi } from 'vitest'
import type { Transport } from './bridge'
import { studioEngine, type StudioEngine } from './studioEngine'

interface Body { readonly id?: string; readonly name?: string; readonly version?: number; readonly draft_version?: number; readonly draft_hash?: string; readonly base_version?: number | null }
interface Request { readonly body?: Body; readonly id?: string }
interface Exchange {
  readonly line: { readonly op: string; readonly request?: Request }
  readonly answer: unknown
  readonly events: readonly { readonly topic: string; readonly seq: number }[]
}
const recorded = (name: string): readonly Exchange[] =>
  (JSON.parse(readFileSync(new URL(`../../tests/fixtures/${name}.json`, import.meta.url), 'utf8')) as { exchanges: Exchange[] }).exchanges

/** The calls of this page, each made as the recorded request says. */
const CALLS: Readonly<Record<string, (engine: StudioEngine, request: Request) => Promise<unknown>>> = {
  'studio.definitions': (e) => e.list(),
  'studio.templates': (e) => e.templates(),
  'studio.definition': (e, r) => e.detail(r.id ?? ''),
  'studio.archive_impact': (e, r) => e.impact(r.id ?? ''),
  'studio.create': (e, r) => e.create(r.body as never),
  'studio.duplicate': (e, r) => e.duplicate(r.body?.id ?? ''),
  'studio.rename': (e, r) => e.rename(r.body?.id ?? '', r.body?.name ?? ''),
  'studio.pause': (e, r) => e.pause(r.body?.id ?? '', r.body?.version ?? 0),
  'studio.resume': (e, r) => e.resume(r.body?.id ?? '', r.body?.version ?? 0),
  'studio.archive': (e, r) => e.archive(r.body?.id ?? ''),
  'studio.restore': (e, r) => e.restore(r.body?.id ?? '', 'typed'),
  'studio.catalogue': (e) => e.catalogue(),
  'studio.save_draft': (e, r) => e.saveDraft(r.body as never),
  'studio.validate': (e, r) => e.validate(r.body?.id ?? '', r.body?.draft_version ?? 0),
  'studio.preview': (e, r) => e.preview(r.body?.id ?? ''),
  'studio.apply': (e, r) => e.apply(r.body?.id ?? '', r.body?.draft_hash ?? '', r.body?.base_version ?? null),
}

function transport(reply: unknown) {
  const sent: { command: string; args: Record<string, unknown> }[] = []
  let receive: (message: unknown) => void = () => undefined
  const it: Transport = {
    invoke: (command, args) => { sent.push({ command, args }); return Promise.resolve(command.startsWith('studio_') ? reply : null) },
    channel: (onMessage) => { receive = onMessage; return {} },
    now: () => 0,
    randomBytes: (length) => new Uint8Array(length),
    after: () => () => undefined,
  }
  return { it, sent, receive: (message: unknown) => { receive(message) } }
}

/** A command carries its body in the envelope; a query is its own body. */
const sentBy = (request: unknown): unknown => (request as Request).body ?? request

/**
 * What the recorded line asks, as this page writes it: the recorder left out the two filters of the
 * list, which the contract has as null, and the password, which it never stores.
 */
function asked({ op, request }: Exchange['line']): unknown {
  if (op === 'studio.definitions') return { kind: null, state: null }
  if (op === 'studio.restore') return { ...request?.body, reauth: { password: 'typed' } }
  return request?.body ?? request
}

const NAMES = ['studio-drafts', 'studio-in-force-first-records-by-the-test', 'studio-not-readable-first-records-by-the-test', 'studio-preview-and-apply', 'studio-builder']

describe.each(NAMES)('the recording %s', (name) => {
  const calls = recorded(name).filter((one) => one.line.op in CALLS)

  it('holds answers that the page reads, and requests that it makes the same way', async () => {
    expect(calls.length).toBeGreaterThan(3)
    for (const { line, answer } of calls) {
      const through = transport(answer)
      const engine = studioEngine(() => true, through.it)
      if (engine === null) throw new Error('no engine')
      const got = await CALLS[line.op]?.(engine, line.request ?? {})
      expect(got, line.op).toMatchObject(typeof answer === 'object' && answer !== null && 'reason_code' in answer ? { kind: 'refused' } : { kind: 'answer', data: answer as object })
      expect(through.sent[0]?.command).toBe(line.op.replace('.', '_'))
      expect(sentBy(through.sent[0]?.args.request), line.op).toEqual(asked(line))
    }
  })

  it('holds messages that the page reads', async () => {
    const through = transport(null)
    const engine = studioEngine(() => true, through.it)
    const heard = vi.fn()
    engine?.watch(heard)
    await Promise.resolve()
    const messages = recorded(name).flatMap((one) => one.events).filter((message) => message.topic === 'studio')
    messages.forEach((message, seq) => { through.receive({ ...message, seq }) })
    expect(heard.mock.calls.map(([event]) => (event as { kind: string }).kind).filter((kind) => kind !== 'snapshot' && kind !== 'delta')).toEqual([])
    expect(heard).toHaveBeenCalledTimes(messages.length)
  })
})

describe('in a browser', () => {
  it('there is no engine', () => { expect(studioEngine(() => false)).toBeNull() })
})
