// What the bell and the inbox read from the engine, and what the acknowledgement sends (T-UI-061).
import { describe, expect, it } from 'vitest'
import type { Alert, Alerts } from '@/contract/types'
import { alertsEngine, changed } from './alerts'
import type { Transport } from './bridge'
// TEST MESSAGES: no recording holds an alert yet.
const alert = (id: string, more: Partial<Alert> = {}): Alert => ({
  alert_id: id, key: 'risk.protection.coverage_gap.v1', severity: 'CRITICAL', text: 'A position has no cover.', scope: { kind: 'trade', id: 't1' },
  first: '2027-03-10T10:31:05-05:00', last: '2027-03-10T10:34:05-05:00', times: 4, closed: null, acknowledged: null, waits_for_owner: true, ...more,
})
interface Sent { readonly command: string; readonly args: Record<string, unknown> }
function transport(answers: Record<string, unknown> = {}) {
  const sent: Sent[] = []
  const channels: ((message: unknown) => void)[] = []
  const at: Transport = {
    invoke: (command, args) => {
      sent.push({ command, args })
      if (command in answers) return Promise.resolve(answers[command])
      const request = args.request as { command_id?: string } | undefined
      return Promise.resolve(command.includes('subscribe') || command === 'heartbeat' ? null : { command_id: request?.command_id })
    },
    channel: (onMessage) => channels.push(onMessage),
    now: () => 1_800_000_000_000,
    randomBytes: (length) => new Uint8Array(length).fill(7),
    after: () => () => undefined,
  }
  return { at, sent, channels }
}
const message = (data: object, kind: 'snapshot' | 'delta', seq: number) => ({ v: 1, topic: 'alerts', kind, seq, ts_ns: 1, data })
describe('changed', () => {
  const held: Alerts = { alerts: [alert('a'), alert('b')] }
  it('replaces an alert that waits where it stands and puts a new one last', () => {
    const next = changed(held, alert('a', { times: 5 }))
    expect(next.alerts.map((one) => [one.alert_id, one.times])).toEqual([['a', 5], ['b', 4]])
    expect(changed(held, alert('c')).alerts.map((one) => one.alert_id)).toEqual(['a', 'b', 'c'])
  })
  it('takes an alert out that does not wait for the owner any more', () => {
    expect(changed(held, alert('a', { waits_for_owner: false, acknowledged: '2027-03-10T10:40:00-05:00' })).alerts.map((one) => one.alert_id)).toEqual(['b'])
  })
})
describe('alertsEngine', () => {
  it('has no engine in a browser', () => {
    expect(alertsEngine(() => false)).toBeNull()
  })
  it('counts the alerts that the topic holds, and none that left it', () => {
    const { at, channels } = transport()
    const engine = alertsEngine(() => true, at)
    engine?.waiting.subscribe(() => undefined)
    channels[0]?.(message({ alerts: [alert('a')] }, 'snapshot', 0))
    expect(engine?.waiting.get().data?.alerts).toHaveLength(1)
    channels[0]?.(message(alert('b', { severity: 'WARNING' }), 'delta', 1))
    expect(engine?.waiting.get().data?.alerts).toHaveLength(2)
    channels[0]?.(message(alert('a', { waits_for_owner: false }), 'delta', 2))
    expect(engine?.waiting.get().data?.alerts.map((one) => one.alert_id)).toEqual(['b'])
  })
  it('takes no alert that has a field it would leave out', () => {
    const { at, channels } = transport()
    const engine = alertsEngine(() => true, at)
    engine?.waiting.subscribe(() => undefined)
    channels[0]?.(message({ alerts: [{ ...alert('a'), account: '4567' }] }, 'snapshot', 0))
    expect(engine?.waiting.get().data).toBeNull()
  })
  it('asks for a page after the alert it names, and acknowledges one alert by its id', async () => {
    const { at, sent } = transport({ alerts_inbox: { alerts: [alert('a')] } })
    const engine = alertsEngine(() => true, at)
    if (engine === null) throw new Error('no engine')
    const first = await engine.inbox(null)
    expect(first).toEqual({ kind: 'answer', data: { alerts: [alert('a')] } })
    await engine.inbox('a')
    await engine.acknowledge('a')
    const bodies = sent.map((one) => [one.command, one.args.request])
    expect(bodies).toContainEqual(['alerts_inbox', { before: null }])
    expect(bodies).toContainEqual(['alerts_inbox', { before: 'a' }])
    expect(sent.find((one) => one.command === 'alerts_ack')?.args.request).toMatchObject({ body: { alert_id: 'a' } })
  })
})
