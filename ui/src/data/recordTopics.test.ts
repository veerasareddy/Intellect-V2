import { describe, expect, it } from 'vitest'
import type { Transport } from './bridge'
import { recordTopics } from './recordTopics'

/** A transport that keeps what is subscribed and gives the test the channel of each call. */
function standing() {
  const channels: { topics: string[]; send: (message: unknown) => void }[] = []
  const sent: { op: string; topics?: string[] }[] = []
  let last: (message: unknown) => void = () => undefined
  const transport: Transport = {
    invoke: (_command, args) => {
      const request = args.request as { op: string; topics?: string[] }
      sent.push(request)
      if (request.op === 'subscribe') channels.push({ topics: request.topics ?? [], send: last })
      return Promise.resolve(null)
    },
    channel: (onMessage) => { last = onMessage; return {} },
    now: () => 0,
    randomBytes: (length) => new Uint8Array(length),
    after: () => () => undefined,
  }
  const send = (topic: string, message: unknown) => { channels.find((c) => c.topics.includes(topic))?.send(message) }
  return { transport, send, sent }
}

const envelope = (topic: string, kind: string, seq: number, data: unknown) => ({ v: 1, topic, kind, seq, ts_ns: 1, data })

describe('the topics of Portfolio and Analytics', () => {
  it('tells of a snapshot and of each change of the trades, and says what was lost', async () => {
    const { transport, send, sent } = standing()
    const heard: string[] = []
    const stop = recordTopics(() => true, transport)?.({
      changed: (topic) => { heard.push(`changed ${topic}`) },
      lost: (topic, why) => { heard.push(`lost ${topic} ${String(why)}`) },
    })
    send('trades', envelope('trades', 'snapshot', 0, { trades: [], more: false }))
    expect(heard).toContain('lost trades null')
    expect(heard).toContain('changed trades')
    heard.length = 0
    send('trades', envelope('trades', 'delta', 5, TRADE))
    expect(heard).toEqual(['lost trades Changes were missed on the way.'])
    await stop?.()
    expect(sent.filter((r) => r.op === 'unsubscribe').map((r) => r.topics)).toContainEqual(['trades'])
  })
})

const TRADE = {
  trade_id: 'a', route: { manual_route: 'SIM' }, book: 'PAPER', origin: 'MANUAL', strategy: null, scanner: null, decision_id: null, continues: null,
  config_version: 1, vix_at_entry: null, reconciling: false, opened: null, closed: null, qty: '0', entry_px: null, exit_px: null, exit_reason: null,
  hold_s: null, signal_to_fill_ms: null, net: null, return_on_premium_pct: null, receipt: null, contract: null, other_contract: null, state: 'PLANNED',
}
