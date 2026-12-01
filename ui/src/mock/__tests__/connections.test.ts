import { beforeAll, describe, expect, it, vi } from 'vitest'
import type * as Commands from '../settingsCommands'
import type * as Adapter from '../adapter'
let handle: typeof Commands.handleSettings
let engine: typeof Adapter.engine
beforeAll(async () => {
  vi.useFakeTimers()
  vi.stubGlobal('window', { location: { search: '' } })
  ;({ engine } = await import('../adapter'))
  ;({ handleSettings: handle } = await import('../settingsCommands'))
})
type Obj = Record<string, unknown>
const call = (method: string, path: string, body?: Obj): { status?: number; body: Obj } => {
  const r = handle(method, path, body)
  if (!r) throw new Error(`no route for ${method} ${path}`)
  return { ...(r.status === undefined ? {} : { status: r.status }), body: r.body as Obj }
}
interface Broker { id: string; state: string; environment: string | null; account: string | null; orders_for: string[]; open_trades: number }
interface Channel { id: string; state: string; detail: string | null; alerts_on: boolean; pairing: { code: string; link: string; seconds_left: number } | null }
interface Wire { brokers: Broker[]; channels: Channel[] }
const wire = (): Wire => call('GET', '/api/connections').body as unknown as Wire
const need = <T>(v: T | undefined): T => { if (v === undefined) throw new Error('missing'); return v }
const broker = (id: string): Broker => need(wire().brokers.find((b) => b.id === id))
const channel = (id: string): Channel => need(wire().channels.find((c) => c.id === id))
const connect = (id: string, body: Obj = {}): { status?: number; body: Obj } => call('POST', `/api/connections/brokers/${id}/connect`, body)
describe('the Connect section: brokers', () => {
  it('lists the four brokers, each with its state, and masks the account number', () => {
    expect(wire().brokers.map((b) => b.id)).toEqual(['ibkr', 'tastytrade', 'tradier', 'schwab'])
    expect(broker('ibkr')).toMatchObject({ state: 'CONNECTED', environment: 'paper' })
    expect(broker('ibkr').account).toMatch(/^••••\d{4}$/)
    expect(broker('schwab')).toMatchObject({ state: 'NOT_CONNECTED', account: null, environment: null })
    expect(broker('tradier').state).toBe('NOT_CONNECTED')
  })
  it('refuses a wrong sign-in in words and names the field, and connects nothing', () => {
    const r = connect('tradier', { environment: 'paper', fields: { token: 'short' } })
    expect(r.status).toBe(422)
    expect(r.body.reason_code).toBe('AUTH_FAILED')
    expect((r.body.evidence as Obj).field).toBe('token')
    expect(broker('tradier').state).toBe('NOT_CONNECTED')
    expect(connect('schwab', {}).body.reason_code).toBe('NOT_AUTHORIZED')
    expect(connect('schwab', {}).status).toBe(422)
    expect(broker('schwab').state).toBe('NOT_CONNECTED')
    const t = connect('tastytrade', { environment: 'paper', fields: { username: 'veera', password: 'wrong' } })
    expect((t.body.evidence as Obj).field).toBe('password')
  })
  it('connects a broker, shows the masked account, and records it as one configuration version', () => {
    const before = engine.config.history().length
    expect(connect('tradier', { environment: 'paper', fields: { token: 'a-long-enough-token' } }).status).toBe(200)
    expect(broker('tradier')).toMatchObject({ state: 'CONNECTED', environment: 'paper' })
    expect(broker('tradier').account).toMatch(/^••••\d{4}$/)
    expect(engine.config.history().length).toBe(before + 1)
    expect(engine.accounts.get('tradier')).toBeDefined()
  })
  it('connects Schwab once its approval comes back', () => {
    expect(connect('schwab', { environment: 'paper', authorized: true }).status).toBe(200)
    expect(wire().brokers.every((b) => b.state === 'CONNECTED')).toBe(true)
  })
  it('stops a port that does not match the account type chosen', () => {
    const r = connect('ibkr', { environment: 'live', fields: { port: '7497' } })
    expect(r.status).toBe(422)
    expect(r.body.reason_code).toBe('PORT_MISMATCH')
  })
  it('disconnects a broker with no open trades, keeps the others, and refuses one that is not connected', () => {
    expect(call('POST', '/api/connections/brokers/tradier/disconnect').status).toBe(200)
    expect(broker('tradier').state).toBe('NOT_CONNECTED')
    expect(broker('ibkr').state).toBe('CONNECTED')
    expect(call('POST', '/api/connections/brokers/tradier/disconnect').body.reason_code).toBe('VENUE_NOT_LINKED')
    expect(call('POST', '/api/connections/brokers/nope/disconnect').body.reason_code).toBe('VENUE_NOT_LINKED')
  })
  it('refuses to disconnect the broker that receives your orders, and says so in words', () => {
    engine.creditSpread('SPX', 'P', 1)
    expect(broker('ibkr').open_trades).toBeGreaterThan(0)
    const r = call('POST', '/api/connections/brokers/ibkr/disconnect')
    expect(r.status).toBe(409)
    expect(r.body.reason_code).toBe('VENUE_IN_USE')
    expect(String(r.body.message)).toContain('Choose another broker')
    expect(broker('ibkr').state).toBe('CONNECTED')
  })
})
describe('the Connect section: where orders and prices go', () => {
  const field = (id: string): { value: string; options: { value: string }[] } => {
    const page = call('GET', '/api/settings').body as unknown as { fields: { id: string; value: string; options: { value: string }[] }[] }
    return need(page.fields.find((f) => f.id === id))
  }
  it('is two choices for every instrument, with the brokers marked on their cards', () => {
    expect(field('routing.execution_venue').value).toBe('ibkr')
    expect(field('routing.data_venue').value).toBe('tastytrade')
    expect(broker('ibkr')).toMatchObject({ sends_orders: true, gives_prices: false })
    expect(broker('tastytrade')).toMatchObject({ sends_orders: false, gives_prices: true })
  })
  it('offers only the brokers that are connected', () => {
    expect(field('routing.execution_venue').options.map((o) => o.value)).not.toContain('tradier')
    expect(connect('tradier', { environment: 'paper', fields: { token: 'a-long-enough-token' } }).status).toBe(200)
    expect(field('routing.execution_venue').options.map((o) => o.value)).toContain('tradier')
    expect(call('POST', '/api/connections/brokers/tradier/disconnect').status).toBe(200)
    expect(field('routing.data_venue').options.map((o) => o.value)).not.toContain('tradier')
  })
  it('refuses a broker that is not connected, in words, for orders and for prices', () => {
    for (const id of ['routing.execution_venue', 'routing.data_venue']) {
      const r = call('POST', '/api/settings/validate', { changes: { [id]: 'tradier' } })
      expect(JSON.stringify(r.body)).toMatch(/not connected/i)
    }
  })
  it('moves the brokers on the cards when the choice is saved, and the Manual route follows', () => {
    expect(connect('tradier', { environment: 'paper', fields: { token: 'a-long-enough-token' } }).status).toBe(200)
    expect(call('POST', '/api/settings/apply', { changes: { 'routing.execution_venue': 'tradier' } }).status).toBe(200)
    expect(broker('tradier')).toMatchObject({ sends_orders: true })
    expect(broker('ibkr')).toMatchObject({ sends_orders: false })
    expect(engine.executionVenue).toBe('tradier')
    expect(call('POST', '/api/settings/apply', { changes: { 'routing.execution_venue': 'ibkr' } }).status).toBe(200)
    expect(call('POST', '/api/connections/brokers/tradier/disconnect').status).toBe(200)
  })
})
describe('the Connect section: Telegram', () => {
  it('starts as not connected, with no code', () => {
    expect(channel('telegram')).toMatchObject({ state: 'NOT_CONNECTED', pairing: null, alerts_on: false })
  })
  it('gives a one-time XXX-XXX code, a deep link carrying it, and a countdown of the configured time', () => {
    call('POST', '/api/connections/telegram/start')
    const p = channel('telegram').pairing
    expect(p?.code).toMatch(/^[A-Z2-9]{3}-[A-Z2-9]{3}$/)
    expect(p?.link).toBe(`https://t.me/IntellectLabBot?start=${p?.code ?? ''}`)
    expect(p?.seconds_left).toBe(600)
    expect(channel('telegram').state).toBe('PAIRING')
  })
  it('refuses a wrong code and keeps waiting, then pairs on the right one and switches alerts on', () => {
    const wrong = call('POST', '/api/connections/telegram/bind', { code: 'AAA-AAA' })
    expect(wrong.status).toBe(422)
    expect(wrong.body.reason_code).toBe('CODE_NOT_ACCEPTED')
    expect(channel('telegram').state).toBe('PAIRING')
    expect(call('POST', '/api/connections/telegram/bind', { code: String(channel('telegram').pairing?.code) }).status).toBe(200)
    expect(channel('telegram')).toMatchObject({ state: 'CONNECTED', alerts_on: true, pairing: null })
    expect(channel('telegram').detail).toContain('Paired to')
  })
  it('does not accept the same code twice', () => {
    const code = String(call('POST', '/api/connections/telegram/start').body.code)
    expect(call('POST', '/api/connections/telegram/bind', { code }).status).toBe(200)
    expect(call('POST', '/api/connections/telegram/bind', { code }).status).toBe(422)
  })
  it('lets an old code expire after the configured time', () => {
    call('POST', '/api/connections/telegram/start')
    const code = String(channel('telegram').pairing?.code)
    engine.market.now += 601_000
    expect(call('POST', '/api/connections/telegram/bind', { code }).body.reason_code).toBe('CODE_NOT_ACCEPTED')
    expect(channel('telegram').state).toBe('NOT_CONNECTED')
  })
  it('unpairs and switches its alerts off', () => {
    const code = String(call('POST', '/api/connections/telegram/start').body.code)
    call('POST', '/api/connections/telegram/bind', { code })
    expect(call('POST', '/api/connections/telegram/unpair').status).toBe(200)
    expect(channel('telegram')).toMatchObject({ state: 'NOT_CONNECTED', alerts_on: false })
  })
})
describe('the Connect section: email', () => {
  it('refuses an address that is not one', () => {
    const r = call('POST', '/api/connections/email/start', { address: 'not-an-address' })
    expect(r.status).toBe(400)
    expect(r.body.reason_code).toBe('INVALID_ADDRESS')
  })
  it('waits for the code, shows the address masked, and refuses a wrong code', () => {
    expect(call('POST', '/api/connections/email/start', { address: 'owner@example.com' }).status).toBe(200)
    expect(channel('email')).toMatchObject({ state: 'PAIRING', detail: 'A code was sent to o•••@example.com' })
    expect(call('POST', '/api/connections/email/verify', { code: '000000' }).body.reason_code).toBe('CODE_NOT_ACCEPTED')
    expect(channel('email').state).toBe('PAIRING')
  })
  it('verifies on the right code and switches email alerts on, then removes it and switches them off', () => {
    const code = String(call('POST', '/api/connections/email/start', { address: 'owner@example.com' }).body.code)
    expect(call('POST', '/api/connections/email/verify', { code }).status).toBe(200)
    expect(channel('email')).toMatchObject({ state: 'CONNECTED', alerts_on: true })
    expect(call('POST', '/api/connections/email/remove').status).toBe(200)
    expect(channel('email')).toMatchObject({ state: 'NOT_CONNECTED', alerts_on: false })
  })
})
