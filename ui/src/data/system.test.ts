import { describe, expect, it } from 'vitest'
import { CONTRACT_VERSION } from '@/contract/version'
import type { SystemVersion } from '@/contract/types'
import type { Transport } from './bridge'
import { checkEngine, engineCheck, quitQuestion, startQuestion } from './system'

/** An engine that answers every call with `reply`; what it was asked is kept. */
function engine(reply: () => unknown) {
  const calls: { command: string; args: Record<string, unknown> }[] = []
  const transport: Transport = {
    invoke: (command, args) => {
      calls.push({ command, args })
      return new Promise((resolve) => { resolve(reply()) })
    },
    channel: () => null,
    now: () => 0,
    randomBytes: (length) => new Uint8Array(length),
  }
  return { calls, check: engineCheck(() => true, transport) }
}

const same: SystemVersion = { build_version: '2.0.0', build_commit: 'abc1234', contract_version: CONTRACT_VERSION }
const fail = (value: unknown) => (): never => { throw value }

describe('the start check inside the app', () => {
  it('asks system.version once, however often it is read', async () => {
    const { calls, check } = engine(() => same)
    const first = check()
    expect(check()).toBe(first)
    await first
    void check()
    expect(calls).toEqual([{ command: 'system_version', args: { request: {} } }])
  })

  it('is a match when the two contract versions are equal, whatever the build says', async () => {
    const answer = { ...same, build_version: CONTRACT_VERSION.slice(1), build_commit: 'other' }
    const { check } = engine(() => answer)
    expect(await check()).toEqual({ kind: 'match', engine: answer })
  })

  it('is a mismatch when they differ, even when the build version equals the UI contract version', async () => {
    const answer = { ...same, build_version: CONTRACT_VERSION, contract_version: 'another' }
    const { check } = engine(() => answer)
    expect(await check()).toEqual({ kind: 'mismatch', ui: CONTRACT_VERSION, engine: answer })
  })

  it.each([
    ['a bridge error', fail(new Error('ipc down')), 'ipc down'],
    ['a refusal', fail({ reason_code: 'NOT_READY', message: 'the engine is starting', evidence: {} }), 'NOT_READY: the engine is starting'],
    ['an answer without the contract version', () => ({ build_version: '2.0.0', build_commit: 'abc1234' }), 'does not match the contract'],
    ['an answer with an unknown field', () => ({ ...same, extra: true }), 'does not match the contract'],
  ])('is unanswered, never a match, after %s', async (_name, reply, reason) => {
    const { check } = engine(reply)
    expect(await check()).toEqual({ kind: 'unanswered', ui: CONTRACT_VERSION, reason: expect.stringContaining(reason) as string })
  })
})

const REASON = 'The data folder cannot be written: /tmp/x\nGive Intellect access to it, or free disk space.'

describe('a failed start', () => {
  it('is told in the engine’s own words, whole, when the version question is rejected with them', async () => {
    const { check } = engine(fail({ start_failed: REASON }))
    expect(await check()).toEqual({ kind: 'failed', reason: REASON })
  })

  it.each([
    ['a plain text', 'Command system_version not found'],
    ['another object', { start_failed: REASON, extra: 1 }],
  ])('is not one after %s', async (_name, rejection) => {
    const { check } = engine(fail(rejection))
    expect(await check()).toMatchObject({ kind: 'unanswered' })
  })
})

describe('one question about the start', () => {
  const ask = (reply: () => unknown) => {
    const calls: { command: string; args: Record<string, unknown> }[] = []
    const transport: Transport = {
      invoke: (command, args) => {
        calls.push({ command, args })
        return new Promise((resolve) => { resolve(reply()) })
      },
      channel: () => null,
      now: () => 0,
      randomBytes: (length) => new Uint8Array(length),
    }
    return { calls, question: startQuestion(transport) }
  }
  const owner = { state: 'NONE', earlier_install: false, setup_due: false }

  it('is system.status', async () => {
    const { calls, question } = ask(() => ({ data_state: 'CHECKING' }))
    await question()
    expect(calls).toEqual([{ command: 'system_status', args: { request: {} } }])
  })

  it.each(['CHECKING', 'UPDATING'] as const)('says to wait at %s, which comes with no owner', async (step) => {
    expect(await ask(() => ({ data_state: step })).question()).toEqual({ kind: 'waiting', step })
  })

  it.each(['CHECKING', 'UPDATING'] as const)('says that a Quit follows the end of the check at %s, when the engine says so', async (step) => {
    expect(await ask(() => ({ data_state: step, quit_waits: true })).question()).toEqual({ kind: 'waiting', step, quitWaits: true })
    expect(await ask(() => ({ data_state: step, quit_waits: false })).question()).toEqual({ kind: 'waiting', step })
  })
  it('says ready at READY', async () => {
    expect(await ask(() => ({ data_state: 'READY', owner })).question()).toEqual({ kind: 'ready' })
  })

  it('says why the start failed, with the line breaks, and without words of the page', async () => {
    expect(await ask(fail({ start_failed: REASON })).question()).toEqual({ kind: 'failed', reason: REASON })
  })

  it.each([REASON, 'Command system_status not found', 'system_status not allowed'])('is unanswered after the plain text %s', async (text) => {
    expect(await ask(fail(text)).question()).toEqual({ kind: 'unanswered', ui: CONTRACT_VERSION, reason: expect.stringContaining('system.status failed') as string })
  })

  it.each([
    ['a bridge error', fail(new Error('ipc down')), 'Intellect could not read from its engine whether it has started.'],
    ['a refusal', fail({ reason_code: 'PLATFORM_NOT_READY', message: 'not yet', evidence: {} }), 'Intellect’s engine refused to say whether it has started (PLATFORM_NOT_READY).'],
    ['another data state', () => ({ data_state: 'BOOTING' }), 'Intellect could not read from its engine whether it has started.'],
    ['an unknown field', () => ({ data_state: 'CHECKING', percent: 3 }), 'Intellect could not read from its engine whether it has started.'],
  ])('is failed, never ready, after %s, in the page’s plain words with its advice', async (_name, reply, reason) => {
    expect(await ask(reply).question()).toEqual({ kind: 'failed', reason, advise: true })
  })
})

describe('Quit where no engine runs', () => {
  it('is system.shutdown with nothing in it, and wants no answer', async () => {
    const calls: { command: string; request: unknown }[] = []
    const transport: Transport = {
      invoke: (command, args) => {
        calls.push({ command, request: args.request })
        return new Promise((resolve) => { resolve(fail({ start_failed: REASON })()) })
      },
      channel: () => null,
      now: () => 0,
      randomBytes: (length) => new Uint8Array(length),
    }
    await expect(quitQuestion(transport)()).resolves.toBeUndefined()
    expect(calls).toHaveLength(1)
    expect(calls[0]?.command).toBe('system_shutdown')
    expect((calls[0]?.request as { body: unknown }).body).toEqual({})
  })
})
describe('the start check in a browser', () => {
  it('makes no call and has nothing to wait for', () => {
    const calls: string[] = []
    const transport: Transport = {
      invoke: (command) => { calls.push(command); return Promise.resolve(same) },
      channel: () => null,
      now: () => 0,
      randomBytes: (length) => new Uint8Array(length),
    }
    expect(engineCheck(() => false, transport)()).toBeNull()
    expect(calls).toEqual([])
  })

  it('is what the app gets when the page is not inside Tauri', () => {
    expect(checkEngine()).toBeNull()
  })
})
