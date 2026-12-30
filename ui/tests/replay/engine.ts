// Puts the replay where the desktop shell stands: the page finds Tauri's internals and runs its own
// bridge unchanged, and every call goes to the replay. A test that made a call with no recording
// fails at its end.
import { readFileSync } from 'node:fs'
import { expect, test as base, type Page } from '@playwright/test'
import { createReplay, readRecording } from './replay'
import { withBar } from './withBar'
import { withDashboard } from './withDashboard'

type Options = Parameters<typeof createReplay>[1] & {
  readonly late?: boolean
  /** Holds an answer back until the promise it gives is done; a test chooses when that is. */
  readonly before?: (command: string) => Promise<void> | undefined
  /**
   * Answers of a test's own, for calls that no recording can hold (a check that is renewed by the clock). Undefined leaves
   * the call to the recording; null is an answer that never comes.
   */
  readonly own?: (command: string, request: unknown) => { answer: unknown; events: readonly unknown[] } | null | undefined
}
interface Engine {
  /** Before the page is opened: the name of a file in `tests/fixtures`, or exchanges a test writes. */
  readonly play: (recording: string | object, options?: Options) => Promise<ReturnType<typeof createReplay>>
}

/** Runs in the page before its scripts. It can use nothing from outside its own body. */
function shim(late: boolean) {
  interface Call { channel?: { id: number }; request: { op?: string; topics?: string[] } }
  type Reply = { answer: unknown; events: { topic: string }[] } | null
  const page = window as unknown as Record<string, unknown> & { replayCall: (command: string, request: unknown) => Promise<Reply> }
  const callbacks = new Map<number, (message: unknown) => void>()
  const channels = new Map<string, number>()
  const delivered = new Map<number, number>()
  let ids = 0

  const send = (id: number, message: unknown) => {
    const index = delivered.get(id) ?? 0
    delivered.set(id, index + 1)
    callbacks.get(id)?.({ index, message })
  }
  const deliver = (message: { topic: string }) => {
    const id = channels.get(message.topic)
    if (id !== undefined) send(id, message)
  }
  // The heartbeat of the host (19 §5) is no part of a recording: it comes every 2 s on the channel
  // of the oldest subscription, and the call that answers it needs no exchange.
  setInterval(() => {
    // A test sets `replaySilent` to stand for an engine that has ended.
    if (page.replaySilent === true) return
    const [oldest] = channels.values()
    if (oldest !== undefined) send(oldest, { v: 1, kind: 'heartbeat', ts_ns: Date.now() * 1_000_000 })
  }, 2000)
  page.isTauri = true
  page.__TAURI_INTERNALS__ = {
    transformCallback: (callback: (message: unknown) => void) => { callbacks.set(++ids, callback); return ids },
    unregisterCallback: (id: number) => { callbacks.delete(id) },
    invoke: async (command: string, { channel, request }: Call) => {
      if (command === 'heartbeat') return null
      const reply = await page.replayCall(command, request)
      if (reply === null) throw new Error(`No recording for ${command} ${JSON.stringify(request)}`)
      for (const topic of request.topics ?? []) {
        if (request.op === 'subscribe' && channel) channels.set(topic, channel.id)
        else channels.delete(topic)
      }
      // Before the answer: the real shell can send a message before the call that caused it returns.
      if (late) setTimeout(() => { reply.events.forEach(deliver) })
      else reply.events.forEach(deliver)
      return reply.answer
    },
  }
}

const fixture = (name: string): unknown => JSON.parse(readFileSync(new URL(`../fixtures/${name}.json`, import.meta.url), 'utf8'))

async function install(page: Page, recording: string | object, options?: Options) {
  const exchanges = (typeof recording === 'string' ? fixture(recording) : recording) as Parameters<typeof withBar>[0]
  const replay = createReplay(readRecording(withBar(withDashboard(exchanges))), options)
  await page.exposeFunction('replayCall', async (command: string, request: unknown) => {
    const own = options?.own?.(command, request)
    const reply = own === undefined ? replay.call(command, request) : own
    await options?.before?.(command)
    return reply
  })
  await page.addInitScript(shim, options?.late === true)
  return replay
}

export const test = base.extend<{ engine: Engine }>({
  engine: async ({ page }, provide) => {
    const played: { misses: string[] }[] = []
    await provide({
      play: async (recording, options) => {
        const replay = await install(page, recording, options)
        played.push(replay)
        return replay
      },
    })
    expect(played.flatMap((replay) => replay.misses), 'calls with no recording').toEqual([])
  },
})
