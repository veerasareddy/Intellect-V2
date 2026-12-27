// The top bar and the Trade Story page read the topic `mode` at the same time (19 §5).
import { describe, expect, it } from 'vitest'
import type { Transport } from './bridge'
import { controlEngine } from './controls'
import { storyTopics, type StoryTopic } from './storyTopics'

const MODE = { environment: 'paper', dry_run: { paper: true, live: true }, manual_route: { paper: 'SIM', live: 'SIM' }, kill_switch: false, automated_book: 'DRY' }
const mode = (seq: number, kill_switch: boolean) => ({ v: 1, topic: 'mode', kind: seq === 0 ? 'snapshot' : 'delta', seq, ts_ns: 1, data: { ...MODE, kill_switch } })

/** Like the shell: one subscription of the window to a topic. A new one takes the place of the old. */
function shell() {
  const channels = new Map<string, (message: unknown) => void>()
  const sent: string[] = []
  let refuses = false
  const at: Transport = {
    invoke: (command, args) => {
      const { topics = [] } = args.request as { topics?: string[] }
      sent.push(`${command} ${topics.join(',')}`)
      if (command === 'subscribe' && refuses) return Promise.resolve({ reason_code: 'NOT_READY', message: 'Not ready.', evidence: {} })
      for (const topic of topics) {
        if (command === 'subscribe') channels.set(topic, args.channel as (message: unknown) => void)
        else channels.delete(topic)
      }
      return Promise.resolve(null)
    },
    channel: (onMessage) => onMessage,
    now: () => 0,
    randomBytes: (length) => new Uint8Array(length),
    after: () => () => undefined,
  }
  const bar = controlEngine(() => true, at)
  const page = storyTopics(() => true, at)
  if (bar === null || page === null) throw new Error('no engine')
  const told: string[] = []
  const heard = {
    changed: (topic: StoryTopic) => { told.push(`changed ${topic}`) },
    lost: (topic: StoryTopic, why: string | null) => { told.push(`lost ${topic}: ${why ?? 'no'}`) },
  }
  const refuse = (now: boolean) => { refuses = now }
  return { bar, follow: () => page.follow(heard), told, sent, refuse, hear: (message: unknown) => { channels.get('mode')?.(message) } }
}
const settle = () => new Promise<void>((resolve) => { setTimeout(resolve) })

describe('the mode of the top bar and of a page', () => {
  it('stays with the bar while the page follows it and after the page is left', async () => {
    const { bar, follow, told, sent, hear } = shell()
    bar.mode.subscribe(() => undefined)
    hear(mode(0, false))
    const leave = follow()
    expect(told).toEqual(['lost mode: no', 'changed mode'])
    hear(mode(1, true))
    expect(bar.mode.get()).toMatchObject({ data: { kill_switch: true }, current: true })
    expect(told).toHaveLength(4)
    await leave()
    hear(mode(2, false))
    expect(bar.mode.get()).toMatchObject({ data: { kill_switch: false }, current: true })
    expect(told).toHaveLength(4)
    expect(sent.filter((call) => call.includes('mode'))).toEqual(['subscribe mode'])
  })

  it('tells the page what was missed, and is had again for both when the page asks', async () => {
    const { bar, follow, told, refuse, hear } = shell()
    refuse(true)
    bar.mode.subscribe(() => undefined)
    const leave = follow()
    await settle()
    expect(told).toContain('lost mode: Not ready. (NOT_READY)')
    refuse(false)
    await leave()
    told.length = 0
    void follow()
    hear(mode(0, true))
    expect(bar.mode.get()).toMatchObject({ data: { kill_switch: true }, current: true })
    expect(told).toEqual(['lost mode: no', 'changed mode'])
    hear(mode(5, false))
    expect(told).toContain('lost mode: Changes were missed on the way.')
  })
})
