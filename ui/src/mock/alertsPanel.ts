// The Alerts section's panel (REQ-UI-041): which channels exist and what state each is in, which alert goes where, a preview of the message
// each channel would carry (with the privacy settings applied), and Test Send. Whether Telegram is paired and email verified comes from
// the engine's messaging state, the same one the Connect section changes. Stand-in for the Rust projector.
import { ALERT_CATALOGUE } from '@engine/alerts'
import { engine } from './adapter'
type ChannelId = 'in-app' | 'telegram' | 'email' | 'sms'
const CHANNELS: readonly { readonly id: ChannelId; readonly label: string; readonly setting: string | null }[] = [
  { id: 'in-app', label: 'In the app', setting: null }, { id: 'telegram', label: 'Telegram', setting: 'alerts.channel.telegram.enabled' },
  { id: 'email', label: 'Email', setting: 'alerts.channel.email.enabled' }, { id: 'sms', label: 'Text message', setting: 'alerts.channel.sms.enabled' },
]
const cfg = engine.config
/** Whether a channel is connected: the app always, Telegram once paired, email once verified, and text never in this version. */
const connected = (id: ChannelId): boolean => (id === 'in-app' ? true : id === 'telegram' ? engine.messaging.telegramNow(engine.market.now).state === 'PAIRED' : id === 'email' ? engine.messaging.emailNow().state === 'VERIFIED' : false)
export function channelsWire() {
  const all = cfg.bool('alerts.global.enabled')
  return CHANNELS.map((c) => {
    const on = c.setting === null ? true : all && connected(c.id) && cfg.bool(c.setting)
    return { id: c.id, label: c.label, connected: connected(c.id), enabled: on, can_test: c.id === 'telegram' || c.id === 'email' }
  })
}
const SEVERITY: Readonly<Record<string, string>> = { CRITICAL: 'Critical', WARNING: 'Warning', INFO: 'Information' }
const LANE: Readonly<Record<string, string>> = { critical: 'Critical lane', trade: 'Trade lane', info: 'Information lane' }
/** Which alert goes where: a ✓ for each channel it is routed to, and whether that channel is on. */
export function routingWire() {
  const on = new Map(channelsWire().map((c) => [c.id, c.enabled]))
  return ALERT_CATALOGUE.map((e) => ({ key: e.key, label: e.label, severity: SEVERITY[e.sev] ?? e.sev, lane: LANE[e.lane] ?? e.lane, channels: CHANNELS.map((c) => ({ id: c.id, routed: e.channels.includes(c.id), on: on.get(c.id) ?? false })) }))
}
/** The amount in a sample message, as the privacy setting allows it to leave the app (REQ-ALR privacy): hidden, masked or shown. */
function privacy(text: string, channel: ChannelId): string {
  if (channel === 'in-app') return text
  const mode = String(cfg.get('alerts.privacy.external_pnl'))
  const hidden = text.replace(/ · net \$[\d.,-]+/, '')
  return mode === 'hidden' ? hidden : mode === 'masked' ? text.replace(/net \$[\d.,-]+/, 'net ••••') : text
}
export function previewWire(key: string) {
  const e = ALERT_CATALOGUE.find((x) => x.key === key) ?? ALERT_CATALOGUE[0]
  if (!e) return null
  const account = cfg.bool('alerts.mask_account') ? '••••4567' : 'DU1234567'
  const env = engine.modeView().environment.toUpperCase()
  return {
    key: e.key, label: e.label,
    messages: CHANNELS.filter((c) => c.id !== 'sms').map((c) => {
      const text = privacy(e.sample, c.id)
      if (c.id === 'email') return { channel: c.id, subject: `[${e.sev}] ${e.label}`, body: `${text}\n\nAccount ${account} · ${env}\nIntellect Finance Lab` }
      return { channel: c.id, subject: null, body: c.id === 'telegram' ? `${e.sev === 'CRITICAL' ? '🔴' : e.sev === 'WARNING' ? '🟠' : '🔵'} ${e.sev} · ${text}\n${env} · ${account}` : text }
    }),
  }
}
export function alertsPanelWire() {
  return { routing: routingWire(), events: ALERT_CATALOGUE.map((e) => ({ key: e.key, label: e.label })) }
}
type Sent = { ok: true; note: string } | { ok: false; status: number; code: string; message: string }
/** Test Send: one message to one channel, only when that channel is on and can carry it. The mock sends nothing outside this computer. */
export function testSend(channel: string): Sent {
  const c = channelsWire().find((x) => x.id === channel)
  if (!c?.can_test) return { ok: false, status: 422, code: 'CHANNEL_NOT_TESTABLE', message: channel === 'sms' ? 'Text messages are not sent in this version.' : 'That channel cannot be tested.' }
  if (!c.connected) return { ok: false, status: 409, code: 'CHANNEL_NOT_CONNECTED', message: `${c.label} is not connected yet. Connect it first, under Connect.` }
  if (!c.enabled) return { ok: false, status: 409, code: 'CHANNEL_OFF', message: `Alerts to ${c.label} are switched off. Turn them on under Alerts and save before testing.` }
  const r = engine.command('alert_test', { channel })
  return r.ok ? { ok: true, note: `A test message went to the ${c.label} mock. Nothing left this computer.` } : { ok: false, status: r.status, code: r.reason_code, message: r.message }
}
