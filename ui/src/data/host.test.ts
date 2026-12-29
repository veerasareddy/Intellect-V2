// The page and the host are judged by the same exchange. Here the page makes these calls when it gets
// these answers and messages, and `desktop/tests/contract.rs` checks that the host gives them.
import { readFileSync } from 'node:fs'
import { afterEach, expect, it, vi } from 'vitest'
import { z } from 'zod'
import { onLocked, type Transport } from './bridge'
import { configEngine } from './config/engine'

const STEP = z.union([
  z.strictObject({ page: z.strictObject({ command: z.string(), args: z.record(z.string(), z.unknown()) }), answer: z.unknown() }),
  z.strictObject({ host: z.unknown() }),
  z.strictObject({ silent_seconds: z.number() }), // the page cannot call, so it counts as silent
  z.strictObject({ signed_out: z.literal(true) }),
  z.strictObject({ no_heartbeat_seconds: z.number() }), // the page could call, and its topic has ended
])
const steps = z.array(STEP).parse(JSON.parse(readFileSync(new URL('../../tests/host/heartbeat.json', import.meta.url), 'utf8')))

interface Call { command: string; args: Record<string, unknown>; answer: (reply: unknown) => void }

function page() {
  const calls: Call[] = []
  const channels: ((message: unknown) => void)[] = []
  const transport: Transport = {
    invoke: (command, { channel, ...args }) => new Promise((answer) => {
      // The host takes a channel from this command only, and refuses it from the others.
      expect(channel !== undefined).toBe(command === 'subscribe')
      calls.push({ command, args, answer })
    }),
    channel: (onMessage) => channels.push(onMessage),
    now: () => 0,
    randomBytes: (length) => new Uint8Array(length),
  }
  const heard: string[] = []
  configEngine(() => true, transport)?.watch((event) => { heard.push(event.kind) })
  return { calls, heard, push: (message: unknown) => { channels.forEach((channel) => { channel(message) }) } }
}

afterEach(() => { vi.useRealTimers() })

it('makes the calls of the exchange that the host is tested with, and no other', async () => {
  vi.useFakeTimers()
  const locked: string[] = []
  const stop = onLocked((message) => { locked.push(message) })
  const { calls, heard, push } = page()
  for (const step of steps) {
    if ('page' in step) {
      const call = calls.shift()
      expect({ command: call?.command, args: call?.args }).toEqual(step.page)
      call?.answer(step.answer)
    } else {
      expect(calls).toEqual([])
      if ('host' in step) push(step.host)
    }
    const seconds = 'silent_seconds' in step ? step.silent_seconds : 'no_heartbeat_seconds' in step ? step.no_heartbeat_seconds : 0
    await vi.advanceTimersByTimeAsync(seconds * 1000)
  }
  // The last answer ends the link: nothing is asked again.
  await vi.advanceTimersByTimeAsync(60_000)
  stop()
  expect(calls).toEqual([])
  expect(heard).toEqual(['snapshot', 'stale', 'snapshot', 'stale'])
  // The refusal is no matter of the topic: it brings the lock screen, as that of any call.
  expect(locked).toEqual(['The app is locked. Sign in to go on'])
})
