import { afterEach, describe, expect, it, vi } from 'vitest'
import { onLocked, type Transport } from './bridge'
import { ownerEngine, STATUS_LIMIT_MS } from './owner'

interface Call { command: string; request: unknown }

function fake(reply: (command: string) => unknown) {
  const calls: Call[] = []
  const transport: Transport = {
    invoke: (command, args) => {
      calls.push({ command, request: args.request })
      return Promise.resolve(reply(command))
    },
    channel: () => null,
    now: () => 0,
    randomBytes: (length) => new Uint8Array(length),
  }
  const engine = ownerEngine(() => true, transport)
  if (engine === null) throw new Error('no engine')
  return { engine, calls }
}

const status = { data_state: 'READY', owner: { state: 'NONE', earlier_install: false, setup_due: false } }
const body = (call: Call | undefined) => (call?.request as { body: unknown } | undefined)?.body

afterEach(() => { vi.useRealTimers() })

describe('the owner of the engine', () => {
  it('is not there in a browser', () => {
    expect(ownerEngine(() => false)).toBeNull()
  })

  it('sends each command under its own name with the body of 19 §4', async () => {
    const { engine, calls } = fake(() => ({ command_id: 'c' }))
    await engine.create('one', 'two')
    await engine.login('three')
    await engine.logout()
    await engine.confirmation('FOUR').send(vi.fn())
    await engine.recover('FIVE', 'six', 'seven')
    await engine.finishSetup(false)
    expect(calls.map((call) => [call.command, body(call)])).toEqual([
      ['owner_create', { password: 'one', password_again: 'two' }],
      ['session_login', { password: 'three' }],
      ['session_logout', {}],
      ['owner_confirm_recovery_code', { recovery_code: 'FOUR' }],
      ['owner_recover', { recovery_code: 'FIVE', password: 'six', password_again: 'seven' }],
      ['owner_finish_setup', { show_again: false }],
    ])
  })

  it.each(['logout', 'confirmCode'] as const)('gives %s up as unanswered after the same limit', async (name) => {
    vi.useFakeTimers()
    const { engine } = fake(() => new Promise(() => undefined))
    let got: string | null = null
    void (name === 'logout' ? engine.logout() : engine.confirmation('x').send(vi.fn())).then((answer) => { got = answer.kind })
    await vi.advanceTimersByTimeAsync(STATUS_LIMIT_MS - 1)
    expect(got).toBeNull()
    await vi.advanceTimersByTimeAsync(1)
    expect(got).toBe('bridge_error')
  })

  it('sends one confirmation as one action, and hands on an answer that comes after the limit', async () => {
    vi.useFakeTimers()
    let accept: (value: unknown) => void = () => undefined
    const first = new Promise((resolve) => { accept = resolve })
    let sends = 0
    const { engine, calls } = fake(() => (sends++ === 0 ? first : { command_id: 'c' }))
    const action = engine.confirmation('FOUR')
    const late = vi.fn()
    const unanswered = action.send(late)
    await vi.advanceTimersByTimeAsync(STATUS_LIMIT_MS)
    expect((await unanswered).kind).toBe('bridge_error')
    const soon = vi.fn()
    expect((await action.send(soon)).kind).toBe('answer')
    expect(calls[1]?.request).toEqual(calls[0]?.request)
    expect(late).not.toHaveBeenCalled()
    accept({ command_id: 'c' })
    await vi.advanceTimersByTimeAsync(0)
    expect(late).toHaveBeenCalledWith({ kind: 'answer', data: { command_id: 'c' } })
    expect(soon).not.toHaveBeenCalled() // an answer in time is not a late one
  })

  it.each(['create', 'login', 'recover'] as const)('never gives %s up, because it may still take effect', async (name) => {
    vi.useFakeTimers()
    const { engine } = fake(() => new Promise(() => undefined))
    let got: string | null = null
    const sent = { create: () => engine.create('x', 'x'), login: () => engine.login('x'), recover: () => engine.recover('x', 'y', 'y') }
    void sent[name]().then((answer) => { got = answer.kind })
    await vi.advanceTimersByTimeAsync(STATUS_LIMIT_MS * 100)
    expect(got).toBeNull()
  })

  it('takes a recovery code when one comes, and refuses an answer with anything else', async () => {
    expect(await fake(() => ({ command_id: 'c', recovery_code: 'ABCD' })).engine.login('x')).toEqual({ kind: 'answer', data: { command_id: 'c', recovery_code: 'ABCD' } })
    expect(await fake(() => ({ command_id: 'c' })).engine.login('x')).toEqual({ kind: 'answer', data: { command_id: 'c' } })
    expect((await fake(() => ({ command_id: 'c', more: 1 })).engine.login('x')).kind).toBe('bridge_error')
  })

  it('takes the word of a Quit that waits, and no other value for it', async () => {
    const waiting = { data_state: 'CHECKING', quit_waits: true }
    expect(await fake(() => waiting).engine.status()).toEqual({ kind: 'answer', data: waiting })
    expect((await fake(() => ({ ...waiting, quit_waits: 'yes' })).engine.status()).kind).toBe('bridge_error')
  })
  it('asks for the state and the version, and takes no other shape of the state', async () => {
    const { engine, calls } = fake((command) => (command === 'system_status' ? status : { build_version: '1', build_commit: 'c', contract_version: 'v' }))
    expect(await engine.status()).toEqual({ kind: 'answer', data: status })
    expect((await engine.version()).kind).toBe('answer')
    expect(calls.map((call) => call.command)).toEqual(['system_status', 'system_version'])
    expect((await fake(() => ({ ...status, owner: { state: 'SOME', earlier_install: false, setup_due: false } })).engine.status()).kind).toBe('bridge_error')
  })

  it('takes the sessions of today beside the owner', async () => {
    const spx = { id: 'SPX', state: 'CLOSED', reason: 'HOLIDAY', open: null, close: null, next_open: '2027-03-11T09:30:00-05:00' }
    const today = { ...status, sessions: { now: '2027-03-10T09:00:00-05:00', instruments: [spx] } }
    expect(await fake(() => today).engine.status()).toEqual({ kind: 'answer', data: today })
    for (const instruments of [[{ ...spx, state: 'HALF' }], [{ id: 'SPX' }], null]) {
      const other = { ...status, sessions: { ...today.sessions, instruments } }
      expect((await fake(() => other).engine.status()).kind).toBe('bridge_error')
    }
  })

  it('takes a state without an owner, as the engine sends it before the data is ready, and no null', async () => {
    const early = { data_state: 'CHECKING' }
    expect(await fake(() => early).engine.status()).toEqual({ kind: 'answer', data: early })
    expect((await fake(() => ({ ...early, owner: null })).engine.status()).kind).toBe('bridge_error')
  })

  it('takes the loaded session and its label, and no other shape of it', async () => {
    const loaded = { ...status, session: { session: 'sample-day', kind: 'SYNTHETIC' } }
    expect(await fake(() => loaded).engine.status()).toEqual({ kind: 'answer', data: loaded })
    for (const session of [{ session: 'sample-day' }, { session: 'sample-day', kind: 'OTHER' }, null]) {
      expect((await fake(() => ({ ...status, session })).engine.status()).kind).toBe('bridge_error')
    }
  })

  it('says after the limit, and not before, that a question about the state got no answer', async () => {
    vi.useFakeTimers()
    const { engine } = fake(() => new Promise(() => undefined))
    const heard = vi.fn()
    void engine.status().then(heard)
    await vi.advanceTimersByTimeAsync(STATUS_LIMIT_MS - 1)
    expect(heard).not.toHaveBeenCalled()
    await vi.advanceTimersByTimeAsync(1)
    expect(heard).toHaveBeenCalledWith({ kind: 'bridge_error', message: 'The engine did not answer in time' })
    expect(STATUS_LIMIT_MS).toBe(10_000)
  })
})

describe('a refusal that says that no session is open', () => {
  const locked = { reason_code: 'NOT_LOGGED_IN', message: 'The app is locked. Sign in to go on', evidence: {} }

  it('is told to every reader, with the engine’s words, until the reader stops', async () => {
    const first = vi.fn()
    const second = vi.fn()
    const stopFirst = onLocked(first)
    const stopSecond = onLocked(second)
    await fake(() => locked).engine.logout()
    expect(first).toHaveBeenCalledWith(locked.message)
    expect(second).toHaveBeenCalledTimes(1)
    stopFirst()
    await fake(() => locked).engine.logout()
    expect(first).toHaveBeenCalledTimes(1)
    expect(second).toHaveBeenCalledTimes(2)
    stopSecond()
  })

  it('is no other refusal', async () => {
    const told = vi.fn()
    const stop = onLocked(told)
    await fake(() => ({ ...locked, reason_code: 'SIGN_IN_REFUSED' })).engine.login('x')
    expect(told).not.toHaveBeenCalled()
    stop()
  })
})
