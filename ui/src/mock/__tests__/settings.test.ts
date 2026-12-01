import { beforeAll, describe, expect, it, vi } from 'vitest'
import type * as Commands from '../settingsCommands'
import type * as Adapter from '../adapter'
import type * as Settings from '../settings'
let handle: typeof Commands.handleSettings
let engine: typeof Adapter.engine
let checksumOf: typeof Settings.checksumOf
beforeAll(async () => {
  vi.useFakeTimers()
  vi.stubGlobal('window', { location: { search: '' } })
  ;({ engine } = await import('../adapter'))
  ;({ handleSettings: handle } = await import('../settingsCommands'))
  ;({ checksumOf } = await import('../settings'))
})
type Obj = Record<string, unknown>
const call = (method: string, path: string, body?: Obj): { status?: number; body: Obj } => {
  const r = handle(method, path, body)
  if (!r) throw new Error(`no route for ${method} ${path}`)
  return { ...(r.status === undefined ? {} : { status: r.status }), body: r.body as Obj }
}
interface Field { id: string; item: string | null; template: string; section: string; kind: string; row_label: string; label: string; help: string; value: string | boolean; default: string | boolean; unit: string; range: string; basic: boolean; options: { value: string }[] | null; activation_text: string; item_label: string | null; item_kind: string | null }
interface Page { groups: { key: string; sections: { key: string; total: number }[] }[]; fields: Field[]; versions: { saved: number; open_trades: number[] }; restart_pending: { id: string }[] }
const need = <T>(v: T | undefined): T => { if (v === undefined) throw new Error('missing'); return v }
const page = (): Page => call('GET', '/api/settings').body as unknown as Page
const field = (id: string): Field => { const f = page().fields.find((x) => x.id === id); if (!f) throw new Error(`no field ${id}`); return f }
describe('the settings page (REQ-UI-040)', () => {
  it('groups the sections under Connect, Trading and System, and leaves the scanner and strategy settings to the Studio', () => {
    const p = page()
    expect(p.groups.map((g) => g.key)).toEqual(['connections', 'trading', 'system'])
    expect(p.groups.flatMap((g) => g.sections.map((s) => s.key))).toEqual(['connections', 'instruments', 'shields', 'spreads', 'sizing', 'risk', 'manual', 'alerts', 'system'])
    expect(p.fields.some((f) => /^(lane|scanner|oss|studio)\./.test(f.template))).toBe(false)
    for (const g of p.groups) for (const s of g.sections) expect(s.total).toBe(p.fields.filter((f) => f.section === s.key).length)
  })
  it('gives every setting a name, an explanation, its activation in words, and at most eight important settings a section, the rest Advanced (REQ-CFG-008)', () => {
    const p = page()
    for (const f of p.fields) { expect(f.label.length).toBeGreaterThan(1); expect(f.help.length).toBeGreaterThan(5); expect(['At once', 'Next new trade', 'When no position is open', 'After a restart']).toContain(f.activation_text) }
    for (const g of p.groups) for (const s of g.sections) expect(new Set(p.fields.filter((f) => f.section === s.key && f.basic).map((f) => f.template)).size).toBeLessThanOrEqual(8)
    expect(p.fields.filter((f) => f.basic).length).toBeGreaterThan(40)
    expect(p.fields.filter((f) => !f.basic).every((f) => f.label !== '' && !f.help.startsWith('Setting '))).toBe(true)
  })
  it('shows a share in percent, a whole percent as it is, and the unit and limits in the same terms', () => {
    expect(field('risk.fat_finger_pct')).toMatchObject({ value: '20', unit: '%', range: '1–100 %' })
    expect(field('spread.take_profit_pct').value).toBe('50')
    expect(field('md.history.entry_gate_coverage_pct')).toMatchObject({ value: '100', range: '90–100 %' })
    expect(field('risk.max_open_positions')).toMatchObject({ value: '5', range: '1–100 positions' })
    expect(field('manual.quick_mode').value).toBe(false)
  })
  it('reads money with thousands separators and its currency, and keeps typed values plain', () => {
    const f = page().fields.find((x) => x.id === 'risk.max_daily_loss_owner') as Field & { default_text: string }
    expect(f).toMatchObject({ value: '1000', unit: 'USD', range: '0–1,000,000 USD', default_text: '1,000 USD' })
    expect((page().fields.find((x) => x.id === 'risk.max_open_positions') as Field & { default_text: string }).default_text).toBe('5 positions')
  })
  it('offers the choices of a setting that has choices', () => {
    expect(field('spread.price_mode').kind).toBe('select')
    expect(field('spread.price_mode').options?.map((o) => o.value)).toEqual(['natural', 'mid', 'aggressive'])
  })
  it('shows each setting once, in one place: nothing that is set elsewhere, and nothing that cannot be edited, is listed here', () => {
    const ids = new Set(page().fields.map((f) => f.id))
    for (const id of ['mode.environment', 'mode.dry_run.live', 'mode.dry_run.paper', 'instrument.SPX.multiplier', 'instrument.SPX.tick_grid', 'alerts.quiet_hours', 'alerts.sms.opt_in_state', 'alerts.channel.sms.enabled']) expect(ids.has(id), id).toBe(false)
    for (const id of ['venue.ibkr.enabled', 'venue.ibkr.environment', 'venue.ibkr.host', 'venue.ibkr.port_paper', 'wealth.active_plan']) expect(ids.has(id), id).toBe(false)
    expect(ids.has('risk.max_open_positions')).toBe(true)
    expect(new Set(page().fields.map((f) => f.id)).size).toBe(page().fields.length)
  })
  it('lists the Telegram and email switches once, under Alerts, and the one order broker and one price broker once, under Connect', () => {
    expect(page().fields.filter((f) => f.id.startsWith('alerts.channel.')).map((f) => f.section)).toEqual(['alerts', 'alerts'])
    expect(page().fields.filter((f) => f.id.startsWith('routing.')).map((f) => [f.id, f.section, f.item])).toEqual([['routing.data_venue', 'connections', null], ['routing.execution_venue', 'connections', null]])
  })
  it('names the instrument, broker or shield a setting belongs to, and a row name without it for a table', () => {
    expect(field('shield.rapid.hard_stop_pct')).toMatchObject({ item_label: 'RAPID', item_kind: 'Shield', label: 'RAPID hard stop', row_label: 'Hard stop loss' })
    expect(field('routing.execution_venue')).toMatchObject({ label: 'Send all orders to', item: null, item_kind: null })
    expect(field('instrument.SPX.tradeable')).toMatchObject({ label: 'Allow orders on SPX', row_label: 'Allow orders', item_kind: 'Instrument', value: true })
    expect(field('spread.structure.credit_spread.enabled').item_label).toBe('Credit spread')
    expect(field('venue.ibkr.ack_timeout_ms').item_label).toBe('IBKR')
  })
})
describe('checking and applying a change', () => {
  it('reads a typed percent as a share, and lists what would change with when it takes effect', () => {
    const r = call('POST', '/api/settings/validate', { changes: { 'risk.fat_finger_pct': '25', 'risk.max_open_positions': '7', 'venue.ibkr.port_paper': '7498' } })
    const body = r.body as { can_apply: boolean; rows: { id: string; from: string | boolean; to: string | boolean; activation_text: string; error: string | null }[]; effects: Record<string, number> }
    expect(body.can_apply).toBe(true)
    expect(body.rows.find((x) => x.id === 'risk.fat_finger_pct')).toMatchObject({ from: '20', to: '25', activation_text: 'At once', error: null })
    expect(body.effects).toEqual({ HOT: 2, NEXT_TRADE: 0, NEXT_FLAT: 0, RESTART: 1 })
  })
  it('says in words why a change is refused, and stores nothing', () => {
    const before = engine.config.version
    const r = call('POST', '/api/settings/apply', { changes: { 'risk.fat_finger_pct': '150', 'risk.max_open_positions': '7' } })
    expect(r.status).toBe(422)
    expect(r.body.reason_code).toBe('CONFIG_VALIDATION_FAILED')
    expect((r.body.evidence as { errors: Obj }).errors['risk.fat_finger_pct']).toBe('Must be at most 100 %.')
    expect(engine.config.version).toBe(before)
    expect(engine.config.effective.values['risk.max_open_positions']).toBe(5)
  })
  it('checks the typed text too: a name, a time zone, a clock time, and a choice', () => {
    const errors = (changes: Obj): Obj => ((call('POST', '/api/settings/apply', { changes }).body.evidence as { errors: Obj }).errors)
    expect(errors({ 'owner.display_name': '' })['owner.display_name']).toBe('Use 1 to 40 characters.')
    expect(errors({ 'owner.timezone': 'Mars/Olympus' })['owner.timezone']).toContain('time zone name')
    expect(errors({ 'backups.daily_time_et': '25:99' })['backups.daily_time_et']).toContain('HH:MM')
    expect(errors({ 'spread.price_mode': 'sideways' })['spread.price_mode']).toBe('Choose one of the offered values.')
    expect(errors({ 'mode.dry_run.live': false })['mode.dry_run.live']).toBe('This setting is not edited here.')
    expect(errors({ 'no.such': 1 })['no.such']).toBe('There is no such setting.')
  })
  it('refuses a feed-down time not longer than the feed-stale time, naming the other setting', () => {
    const r = call('POST', '/api/settings/apply', { changes: { 'market.feed_stale_s': '30', 'market.feed_down_s': '20' } })
    expect((r.body.evidence as { errors: Obj }).errors['market.feed_down_s']).toBe('Must be longer than Call a feed stale after.')
  })
  it('applies every change as one new version, and the page then shows it', () => {
    const before = engine.config.version
    const r = call('POST', '/api/settings/apply', { changes: { 'risk.fat_finger_pct': '25', 'risk.max_open_positions': '7', 'spread.price_mode': 'natural', 'manual.quick_mode': true }, note: 'tighter' })
    expect(r.status).toBe(200)
    expect(r.body).toMatchObject({ version: before + 1, changed: 4 })
    expect(engine.config.effective.values['risk.fat_finger_pct']).toBe(0.25)
    expect(field('risk.fat_finger_pct').value).toBe('25')
    expect(field('manual.quick_mode').value).toBe(true)
    expect(page().versions.saved).toBe(before + 1)
  })
  it('refuses a change that changes nothing', () => {
    const r = call('POST', '/api/settings/apply', { changes: { 'risk.max_open_positions': '7' } })
    expect(r.body.reason_code).toBe('NO_CHANGE')
  })
  it('keeps a restart-class setting listed as saved but not yet in force', () => {
    call('POST', '/api/settings/apply', { changes: { 'venue.ibkr.port_paper': '7498' } })
    expect(page().restart_pending.map((x) => x.id)).toContain('venue.ibkr.port_paper')
  })
})
describe('history, restore, export and import', () => {
  it('lists each version newest first with what it changed, from and to, in the units shown', () => {
    const v = (call('GET', '/api/settings/history').body as { versions: { version: number; note: string; current: boolean; changed: { id: string; from: string; to: string }[] }[] }).versions
    expect(v[0]?.current).toBe(true)
    expect(v.filter((x) => x.current)).toHaveLength(1)
    const tighter = v.find((x) => x.note === 'tighter')
    expect(tighter?.changed.find((c) => c.id === 'risk.fat_finger_pct')).toMatchObject({ from: '20', to: '25' })
  })
  it('puts an earlier version back as a new version', () => {
    const v = (call('GET', '/api/settings/history').body as { versions: { version: number; note: string }[] }).versions
    const tighter = v.find((x) => x.note === 'tighter')
    const before = engine.config.version
    const r = call('POST', '/api/settings/restore', { version: (tighter?.version ?? 0) - 1 })
    expect(r.status).toBe(200)
    expect(engine.config.version).toBe(before + 1)
    expect(field('risk.fat_finger_pct').value).toBe('20')
    expect(call('POST', '/api/settings/restore', { version: 9999 }).body.reason_code).toBe('VERSION_NOT_FOUND')
  })
  it('exports a bundle with a checksum, and reads it back as changes to review', () => {
    call('POST', '/api/settings/apply', { changes: { 'risk.max_open_positions': '6' } })
    const bundle = call('GET', '/api/settings/export').body
    call('POST', '/api/settings/apply', { changes: { 'risk.max_open_positions': '9' } })
    const r = call('POST', '/api/settings/import', { bundle })
    expect((r.body as { changes: Obj }).changes['risk.max_open_positions']).toBe('6')
    expect(Object.keys((r.body as { changes: Obj }).changes)).not.toContain('mode.dry_run.live')
  })
  it('does not read a bundle that was changed, or that is not one', () => {
    const bundle = call('GET', '/api/settings/export').body as { values: Obj }
    const tampered = { ...bundle, values: { ...bundle.values, 'risk.max_open_positions': 99 } }
    expect(call('POST', '/api/settings/import', { bundle: tampered }).body.reason_code).toBe('CHECKSUM_MISMATCH')
    expect(call('POST', '/api/settings/import', { bundle: { hello: 1 } }).body.reason_code).toBe('BUNDLE_INVALID')
  })
  it('skips a setting in a bundle that does not exist or is not edited here, and says so', () => {
    const bundle = call('GET', '/api/settings/export').body as { values: Record<string, string | number | boolean>; format: string }
    const values = { ...bundle.values, 'old.removed.setting': 1, 'mode.dry_run.live': false }
    const r = call('POST', '/api/settings/import', { bundle: { format: bundle.format, values, checksum: checksumOf(values) } })
    const skipped = (r.body as { skipped: { id: string; why: string }[] }).skipped
    expect(skipped).toContainEqual({ id: 'old.removed.setting', why: 'There is no such setting.' })
    expect(skipped).toContainEqual({ id: 'mode.dry_run.live', why: 'This setting is not edited here.' })
  })
})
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
    call('POST', '/api/settings/apply', { changes: { 'alerts.channel.telegram.enabled': false } })
    const off = call('POST', '/api/settings/alerts/test', { channel: 'telegram' })
    expect(off.status).toBe(409)
    expect(off.body.reason_code).toBe('CHANNEL_OFF')
    expect(String(off.body.message)).toContain('Turn them on under Alerts')
  })
  it('sends a test once the channel is connected and on, and nothing leaves the computer', () => {
    call('POST', '/api/settings/apply', { changes: { 'alerts.channel.telegram.enabled': true } })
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
    call('POST', '/api/settings/apply', { changes: { 'alerts.privacy.external_pnl': 'amounts' } })
    expect(body('telegram')).toContain('net $75.40')
    call('POST', '/api/settings/apply', { changes: { 'alerts.privacy.external_pnl': 'hidden' } })
    expect(body('telegram')).not.toContain('net')
    expect(body('email')).toContain('Account ••••4567')
  })
})
