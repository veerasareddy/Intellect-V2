import { describe, expect, it } from 'vitest'
import { CONTRACT_VERSION } from '@/contract/version'
import type { SystemVersion } from '@/contract/types'
import type { Transport } from './bridge'
import { checkEngine, engineCheck } from './system'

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
    const { check } = engine(() => ({ ...same, build_version: CONTRACT_VERSION.slice(1), build_commit: 'other' }))
    expect(await check()).toEqual({ kind: 'match' })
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
