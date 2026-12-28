import { beforeAll, describe, expect, it, vi } from 'vitest'
import type * as Commands from '../connectCommands'
import type * as Adapter from '../adapter'
let handle: typeof Commands.handleConnect
let engine: typeof Adapter.engine
beforeAll(async () => {
  vi.useFakeTimers()
  vi.stubGlobal('window', { location: { search: '' } })
  ;({ engine } = await import('../adapter'))
  ;({ handleConnect: handle } = await import('../connectCommands'))
})
type Obj = Record<string, unknown>
const call = (method: string, path: string, body?: Obj): { status?: number; body: Obj } => {
  const r = handle(method, path, body)
  if (!r) throw new Error(`no route for ${method} ${path}`)
  return { ...(r.status === undefined ? {} : { status: r.status }), body: r.body as Obj }
}
const need = <T>(v: T | undefined): T => { if (v === undefined) throw new Error('missing'); return v }
/** The owner's change of a setting that an alert follows, made on the mock engine itself: the page that saved it is the engine's now. */
const set = (changes: Record<string, string | boolean>): void => { engine.command('config_apply_changes', { changes, note: '' }) }
interface Panel { routing: { key: string; channels: { id: string; routed: boolean; on: boolean }[] }[]; events: { key: string }[] }
interface Channel { id: string; state: string; alerts_on: boolean; can_test: boolean; pairing: { code: string; link: string; seconds_left: number } | null }
describe('the Alerts panel (REQ-UI-041)', () => {
  const panel = (): Panel => call('GET', '/api/settings/alerts').body as unknown as Panel
  const channel = (id: string): Channel => need((call('GET', '/api/connections').body as unknown as { channels: Channel[] }).channels.find((c) => c.id === id))
  const preview = (key: string): { messages: { channel: string; subject: string | null; body: string }[] } => call('POST', '/api/settings/alerts/preview', { key }).body as never
  const pairTelegram = (): void => {
    const code = String(call('POST', '/api/connections/telegram/start').body.code)
    expect(call('POST', '/api/connections/telegram/bind', { code }).status).toBe(200)
  }
  const verifyEmail = (): void => {
    const code = String(call('POST', '/api/connections/email/start', { address: 'owner@example.com' }).body.code)
    expect(call('POST', '/api/connections/email/verify', { code }).status).toBe(200)
  }
  it('routes every kind of alert to the app, and says which other channels carry it and whether they are on', () => {
    const p = panel()
    expect(p.routing.length).toBeGreaterThan(10)
    for (const r of p.routing) expect(r.channels.find((c) => c.id === 'in-app')).toMatchObject({ routed: true, on: true })
    const gap = p.routing.find((r) => r.key === 'protection.gap')
    expect(gap?.channels.find((c) => c.id === 'telegram')).toMatchObject({ routed: true, on: false })
    expect(new Set(p.routing.map((r) => r.key)).size).toBe(p.routing.length)
  })
  it('knows every kind of alert the engine has raised', () => {
    const known = new Set(panel().events.map((e) => e.key))
    for (const a of engine.alerts.alerts.filter((x) => x.key !== 'test')) expect(known.has(a.key), a.key).toBe(true)
  })
  it('refuses Test Send to a channel that is not connected, saying where to connect it, and to one that cannot be tested', () => {
    const none = call('POST', '/api/settings/alerts/test', { channel: 'telegram' })
    expect(none.status).toBe(409)
    expect(none.body.reason_code).toBe('CHANNEL_NOT_CONNECTED')
    expect(String(none.body.message)).toContain('Connect it first')
    expect(call('POST', '/api/settings/alerts/test', { channel: 'sms' }).body.reason_code).toBe('CHANNEL_NOT_TESTABLE')
    expect(call('POST', '/api/settings/alerts/test', { channel: 'pigeon' }).body.reason_code).toBe('CHANNEL_NOT_TESTABLE')
  })
  it('turns the channel on by connecting it, and refuses a test once the owner switches it off under Alerts', () => {
    pairTelegram()
    expect(channel('telegram')).toMatchObject({ state: 'CONNECTED', alerts_on: true, can_test: true })
    set({ 'alerts.channel.telegram.enabled': false })
    const off = call('POST', '/api/settings/alerts/test', { channel: 'telegram' })
    expect(off.status).toBe(409)
    expect(off.body.reason_code).toBe('CHANNEL_OFF')
    expect(String(off.body.message)).toContain('Turn them on under Alerts')
  })
  it('sends a test once the channel is connected and on, and nothing leaves the computer', () => {
    set({ 'alerts.channel.telegram.enabled': true })
    const r = call('POST', '/api/settings/alerts/test', { channel: 'telegram' })
    expect(r.status).toBe(200)
    expect(String(r.body.note)).toContain('Nothing left this computer')
    expect(engine.alerts.alerts[0]?.key).toBe('test')
  })
  it('follows the privacy setting in a message that leaves the app, and never in the app', () => {
    verifyEmail()
    const body = (id: string): string => preview('trade.final').messages.find((m) => m.channel === id)?.body ?? ''
    expect(body('telegram')).toContain('net ••••')
    expect(body('in-app')).toContain('net $75.40')
    set({ 'alerts.privacy.external_pnl': 'amounts' })
    expect(body('telegram')).toContain('net $75.40')
    set({ 'alerts.privacy.external_pnl': 'hidden' })
    expect(body('telegram')).not.toContain('net')
    expect(body('email')).toContain('Account ••••4567')
  })
})
