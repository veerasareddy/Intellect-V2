// The Connections section of Config: each broker with its state and what it serves, and Telegram and email with where pairing and
// verification stand. Stand-in for the Rust projector; every state here is read from the engine, and every change is one engine command.
import { BROKER_KEYS, BROKER_SPECS } from '@engine/connectRules'
import { engine } from './adapter'
const cfg = engine.config
const mask = (account: string): string => `••••${account.slice(-4)}`
function openTrades(venue: string): number {
  return [...(engine.accounts.get(venue)?.trades.values() ?? [])].filter((t) => ['ENTRY_WORKING', 'OPEN', 'EXITING'].includes(t.state)).length
}
function brokerWire(venue: (typeof BROKER_KEYS)[number]) {
  const spec = BROKER_SPECS[venue]
  const state = engine.venueState[venue]
  const account = state === 'NOT_LINKED' ? undefined : engine.accounts.get(venue)
    return {
    id: venue, label: spec.label, tagline: spec.tagline, steps: spec.steps, fields: spec.fields, sign_in: spec.signIn,
    state: account === undefined ? 'NOT_CONNECTED' : state === 'READY' ? 'CONNECTED' : 'ATTENTION',
    state_text: account === undefined ? 'Not connected' : state === 'READY' ? 'Connected' : `Needs attention · ${state.toLowerCase().replace(/_/g, ' ')}`,
    environment: account?.environment ?? null, account: account === undefined ? null : mask(account.account), sends_orders: engine.executionVenue === venue, gives_prices: engine.dataVenue === venue, open_trades: account === undefined ? 0 : openTrades(venue),
  }
}
function telegramWire() {
  const t = engine.messaging.telegramNow(engine.market.now)
  const on = cfg.bool('alerts.channel.telegram.enabled')
  const base = { id: 'telegram', label: 'Telegram', alerts_on: on, can_test: t.state === 'PAIRED', bot: '@IntellectLabBot' }
  if (t.state === 'PAIRING') return { ...base, state: 'PAIRING', state_text: 'Waiting for you in Telegram', detail: null, pairing: { code: t.code, seconds_left: Math.max(0, Math.round((t.expiresAt - engine.market.now) / 1000)), link: `https://t.me/IntellectLabBot?start=${t.code}` } }
  if (t.state === 'PAIRED') return { ...base, state: 'CONNECTED', state_text: 'Connected', detail: `Paired to ${t.handle}`, pairing: null }
  return { ...base, state: 'NOT_CONNECTED', state_text: 'Not connected', detail: null, pairing: null }
}
function emailWire() {
  const e = engine.messaging.emailNow()
  const base = { id: 'email', label: 'Email', alerts_on: cfg.bool('alerts.channel.email.enabled'), can_test: e.state === 'VERIFIED', pairing: null }
  if (e.state === 'CODE_SENT') return { ...base, state: 'PAIRING', state_text: 'Waiting for the code', detail: `A code was sent to ${engine.messaging.maskedEmail() ?? ''}` }
  if (e.state === 'VERIFIED') return { ...base, state: 'CONNECTED', state_text: 'Connected', detail: `${engine.messaging.maskedEmail() ?? ''} is verified` }
  return { ...base, state: 'NOT_CONNECTED', state_text: 'Not connected', detail: null }
}
export const connectionsWire = () => ({ brokers: BROKER_KEYS.map(brokerWire), channels: [telegramWire(), emailWire()] })
