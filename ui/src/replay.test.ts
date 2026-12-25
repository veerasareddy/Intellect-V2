// The provider of the browser tests (T-UI-057): what it answers, what it refuses to answer, the form
// of the recordings, and that it imports no logic. The exchanges written here are TEST MESSAGES that
// check the provider; they are not recordings of the engine.
import { existsSync, readdirSync, readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { describe, expect, it } from 'vitest'
import { createReplay, readRecording } from '../tests/replay/replay'

const TESTS = fileURLToPath(new URL('../tests', import.meta.url))

const envelope = (body: unknown, id = 'recorded') => ({ command_id: `${id}-id`, idempotency_key: `${id}-key`, body })
const read = (answer: unknown, events: unknown[] = []) => ({ line: { op: 'config.section', request: { section: 'S' } }, answer, events })
const save = (keep: number, answer: unknown, events: unknown[] = []) => ({ line: { op: 'config.save_draft', request: envelope({ keep }) }, answer, events })
const subscribe = (events: unknown[]) => ({ line: { op: 'subscribe', topics: ['config', 'mode'] }, answer: null, events })
const event = (seq: number, kind = 'delta') => ({ topic: 'config', kind, seq })

const RECORDING = {
  exchanges: [
    subscribe([event(0, 'snapshot')]), read('before'),
    save(15, 'saved 15', [event(1)]), read('between'),
    save(16, 'saved 16', [event(2), event(3)]), read('after'),
  ],
}
const replayed = (options?: Parameters<typeof createReplay>[1]) => createReplay(readRecording(RECORDING), options)
const section = { section: 'S' }
const answer = (replay: ReturnType<typeof createReplay>, command: string, request: unknown) => replay.call(command, request)?.answer

describe('the replay', () => {
  it('answers a read as often as it is asked, with the answer recorded after the last command', () => {
    const replay = replayed()
    expect([answer(replay, 'config_section', section), answer(replay, 'config_section', section)]).toEqual(['before', 'before'])
    expect(answer(replay, 'config_save_draft', envelope({ keep: 15 }, 'page'))).toBe('saved 15')
    expect(answer(replay, 'config_section', section)).toBe('between')
    expect(answer(replay, 'config_save_draft', envelope({ keep: 16 }, 'page'))).toBe('saved 16')
    expect(answer(replay, 'config_section', section)).toBe('after')
    expect(replay.misses).toEqual([])
  })

  it('gives the messages recorded with the line, as they are', () => {
    const replay = replayed()
    expect(replay.call('subscribe', { op: 'subscribe', topics: ['config', 'mode'] })?.events).toEqual([event(0, 'snapshot')])
    expect(replay.call('config_save_draft', envelope({ keep: 15 }))?.events).toEqual([event(1)])
  })

  it('sends commands in the recorded order, each once', () => {
    const replay = replayed()
    expect(replay.call('config_save_draft', envelope({ keep: 16 }))).toBeNull() // the second one first
    expect(replay.call('config_save_draft', envelope({ keep: 15 }))).not.toBeNull()
    expect(replay.call('config_save_draft', envelope({ keep: 15 }))).toBeNull()
    expect(replay.call('config_save_draft', envelope({ keep: 16 }))).not.toBeNull()
    expect(replay.call('config_save_draft', envelope({ keep: 16 }))).toBeNull()
    expect(replay.misses).toHaveLength(3)
  })

  it.each([
    ['an operation that was not recorded', 'system_version', {}],
    ['other arguments', 'config_section', { section: 'T' }],
    ['one argument more', 'config_section', { section: 'S', more: 1 }],
    ['the same operation under the name of another', 'config_apply', envelope({ keep: 15 })],
    ['another body', 'config_save_draft', envelope({ keep: 17 })],
    ['topics in another order', 'subscribe', { op: 'subscribe', topics: ['mode', 'config'] }],
    ['a call that was not recorded', 'resync', { op: 'resync', topic: 'config' }],
  ])('has no answer for %s, and says so', (_name, command, request) => {
    const replay = replayed()
    expect(replay.call(command, request)).toBeNull()
    expect(replay.misses).toEqual([`${command} ${JSON.stringify(request)}`])
  })

  it.each(['command_id', 'idempotency_key'])('has no answer for a command without its %s', (name) => {
    const without = Object.fromEntries(Object.entries(envelope({ keep: 15 })).filter(([key]) => key !== name))
    expect(replayed().call('config_save_draft', without)).toBeNull()
  })

  const entry = (body: unknown) => ({ line: { op: 'session.login', request: envelope(body) }, answer: 'in', events: [] })
  const login = (body: unknown) => createReplay(readRecording({ exchanges: [entry(body)] }))

  it.each(['password', 'password_again', 'recovery_code'])('passes over the value of %s, which no recording holds', (key) => {
    const answered = login({ [key]: 'not stored' }).call('session_login', envelope({ [key]: 'typed by the page' }))
    expect(answered?.answer).toBe('in')
  })

  it.each([
    ['a secret under another name', { passwort: 'x' }],
    ['a secret that is missing', {}],
    ['a secret and a field more', { password: 'x', totp: '1' }],
  ])('has no answer for %s', (_name, body) => {
    expect(login({ password: 'not stored' }).call('session_login', envelope(body))).toBeNull()
  })

  it('still compares every other value of a body', () => {
    expect(login({ keep: 1 }).call('session_login', envelope({ keep: 2 }))).toBeNull()
  })

  it('does not take one command for another that carries the same body', () => {
    const apply = { line: { op: 'config.apply', request: envelope({ keep: 15 }) }, answer: 'applied', events: [] }
    const replay = createReplay(readRecording({ exchanges: [save(15, 'saved'), apply] }))
    expect(replay.call('config_apply', envelope({ keep: 15 }))).toBeNull()
  })

  it('answers a recorded resync', () => {
    const resync = { line: { op: 'resync', topic: 'config' }, answer: null, events: [event(4, 'snapshot')] }
    const replay = createReplay(readRecording({ exchanges: [resync] }))
    expect(replay.call('resync', { op: 'resync', topic: 'config' })).toEqual({ answer: null, events: [event(4, 'snapshot')] })
  })

  it('compares an argument whatever the order of its keys', () => {
    const recording = { exchanges: [{ line: { op: 'a.b', request: { x: 1, y: [{ p: 1, q: 2 }] } }, answer: 7, events: [] }] }
    expect(createReplay(readRecording(recording)).call('a_b', { y: [{ q: 2, p: 1 }], x: 1 })?.answer).toBe(7)
  })

  it('loses the one change it is told to lose, and no other message', () => {
    const replay = replayed({ loseChange: 2 })
    expect(replay.call('subscribe', { op: 'subscribe', topics: ['config', 'mode'] })?.events).toEqual([event(0, 'snapshot')])
    expect(replay.call('config_save_draft', envelope({ keep: 15 }))?.events).toEqual([event(1)])
    expect(replay.call('config_save_draft', envelope({ keep: 16 }))?.events).toEqual([event(3)])
  })
})

describe('the form of a recording', () => {
  const one = read('a')
  it.each([
    ['no object', []],
    ['no exchanges', {}],
    ['an empty list', { exchanges: [] }],
    ['another key beside them', { exchanges: [one], note: 'x' }],
    ['an exchange without its answer', { exchanges: [{ line: one.line, events: [] }] }],
    ['an exchange without its messages', { exchanges: [{ line: one.line, answer: 1 }] }],
    ['an exchange with a key more', { exchanges: [{ ...one, at: 1 }] }],
    ['a line without an operation', { exchanges: [{ ...one, line: { request: {} } }] }],
    ['a request line without its request', { exchanges: [{ ...one, line: { op: 'config.section' } }] }],
    ['a message without a topic', { exchanges: [{ ...one, events: [{ seq: 1 }] }] }],
    ['two equal reads with different answers in one stretch', { exchanges: [read('a'), read('b')] }],
    ['two equal reads with different messages in one stretch', { exchanges: [subscribe([event(0)]), subscribe([event(1)])] }],
  ])('refuses %s', (_name, value) => {
    expect(() => readRecording(value)).toThrow(/recording/)
  })

  it('takes two equal reads with equal answers, and different ones on two sides of a command', () => {
    expect(() => readRecording({ exchanges: [read('a'), read('a'), save(1, 'x'), read('b')] })).not.toThrow()
  })
})

const DIRECTORY = `${TESTS}/fixtures`
const fixtures = existsSync(DIRECTORY) ? readdirSync(DIRECTORY) : []
/** The browser specs, and the tests of the data layer beside this file. */
const readers = [TESTS, fileURLToPath(new URL('.', import.meta.url))]
  .flatMap((dir) => readdirSync(dir).filter((f) => /\.(spec|test)\.ts$/.test(f) && f !== 'replay.test.ts').map((f) => readFileSync(`${dir}/${f}`, 'utf8')))
  .join('\n')

describe('tests/fixtures holds recordings, each read by a test', () => {
  it('has no other file', () => {
    expect(fixtures.filter((f) => !f.endsWith('.json'))).toEqual([])
  })

  it.each(fixtures)('%s has the form of a recording and a test reads it', (file) => {
    expect(() => readRecording(JSON.parse(readFileSync(`${DIRECTORY}/${file}`, 'utf8')))).not.toThrow()
    expect(readers).toContain(`'${file.replace(/\.json$/, '')}'`)
  })
})

/** What a file imports: the text of every import, export-from, `import()` and `require()`. */
const importsOf = (code: string): string[] => [...code.matchAll(/(?:\bfrom|\bimport|\brequire)\s*\(?\s*['"`]([^'"`]+)['"`]/g)].map((m) => m[1] ?? '')
const ALLOWED = /^(@playwright\/test|node:[a-z/_]+|\.\/[\w-]+)$/

describe('the provider imports no logic (T-UI-057)', () => {
  const directory = `${TESTS}/replay`
  it.each(readdirSync(directory))('%s imports only Playwright, Node and the provider itself', (file) => {
    expect(importsOf(readFileSync(`${directory}/${file}`, 'utf8')).filter((name) => !ALLOWED.test(name))).toEqual([])
  })

  it.each([
    "import { x } from '../../src/engine/engine'", "import '../../src/mock/install'", "export { y } from '@engine/spreadPayoff'",
    "const z = await import('@/shared/money')", "const w = require('../helpers')", "import type { A } from '@/data/bridge'", "import './../x'",
  ])('would see %s', (code) => {
    expect(importsOf(code).filter((name) => !ALLOWED.test(name))).toHaveLength(1)
  })
})
