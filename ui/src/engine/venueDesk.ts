// Connecting and disconnecting brokers, pairing Telegram and verifying email: the commands behind the Connections section of Config. Each is one
// command that either does what was asked and records it in the configuration and the journal, or refuses in words. A broker that is
// disconnected keeps its history; it just stops taking orders. Nothing secret is stored here: the checks stand in for the OS keychain.
import { AccountAuthority } from './authority'
import { BROKER_KEYS, tryConnect, type BrokerKey, type Environment } from './connectRules'
import type { MockEngine } from './engine'
interface Fail extends Record<string, unknown> { readonly ok: false; readonly status: number; readonly reason_code: string; readonly message: string; readonly evidence: Record<string, unknown> }
type Done = { ok: true } & Record<string, unknown>
type Outcome = Done | Fail
const fail = (status: number, reason_code: string, message: string, evidence: Record<string, unknown> = {}): Fail => ({ ok: false, status, reason_code, message, evidence })
const text = (v: unknown): string => (typeof v === 'string' ? v : '')
const brokerOf = (v: unknown): BrokerKey | null => BROKER_KEYS.find((k) => k === v) ?? null
const stringsOf = (v: unknown): Record<string, string> => (typeof v === 'object' && v !== null ? Object.fromEntries(Object.entries(v).filter((e): e is [string, string] => typeof e[1] === 'string')) : {})
/** Trades of one broker account that are not finished: they would be left without a broker if it were disconnected. */
function openCount(e: MockEngine, venue: string): number {
  return [...(e.accounts.get(venue)?.trades.values() ?? [])].filter((t) => ['ENTRY_WORKING', 'OPEN', 'EXITING'].includes(t.state)).length
}
/** The settings a connection changes are saved as one configuration version, so the History shows who was connected when. */
function save(e: MockEngine, changes: Record<string, string | number | boolean>, note: string): void {
  e.config.applyChanges(changes, e.market.now, note, Object.keys(e.wealth.ladders))
}
export const linkedVenues = (e: MockEngine): string[] => BROKER_KEYS.filter((k) => e.venueState[k] !== 'NOT_LINKED')
/** Connect a broker with what it needs, test the connection, and make it ready for orders and prices. */
export function connectBroker(e: MockEngine, b: Record<string, unknown>): Outcome {
  const venue = brokerOf(b.venue)
  if (!venue) return fail(404, 'UNKNOWN_BROKER', 'That is not a broker Intellect can connect to', { venue: b.venue })
  const environment: Environment = b.environment === 'live' ? 'live' : 'paper'
  const r = tryConnect(venue, environment, stringsOf(b.fields), b.authorized === true)
  if (!r.ok) return fail(422, r.code, r.message, r.field === undefined ? {} : { field: r.field })
  const existing = e.accounts.get(venue)
  if (existing && existing.environment !== environment) {
    if (existing.trades.size > 0) return fail(409, 'ACCOUNT_HAS_HISTORY', `This ${existing.environment} account has trades on record, so it cannot become a ${environment} account. Keep it as ${existing.environment}.`, { environment: existing.environment })
    e.accounts.delete(venue)
  }
  if (!e.accounts.has(venue)) e.accounts.set(venue, new AccountAuthority(venue, environment, r.account, environment === 'paper' ? 'PAPER' : 'LIVE', e.deps))
  e.venueState[venue] = 'READY'
  save(e, { [`venue.${venue}.enabled`]: true, [`venue.${venue}.environment`]: environment, ...(r.port === null ? {} : { [`venue.ibkr.port_${environment}`]: r.port }) }, `connected ${venue}`)
  e.journal.append('venue', 'VenueLinked', e.market.now, { venue, environment, account: r.account })
  return { ok: true, venue, environment, account: r.account }
}
/** Disconnect a broker. Refused while it holds an open position or a working order, because they would have no broker to manage them. */
export function disconnectBroker(e: MockEngine, b: Record<string, unknown>): Outcome {
  const venue = brokerOf(b.venue)
  if (!venue || e.venueState[venue] === 'NOT_LINKED') return fail(404, 'VENUE_NOT_LINKED', 'That broker is not connected', { venue: b.venue })
  const used = [...(e.executionVenue === venue ? ['orders go there'] : []), ...(e.dataVenue === venue ? ['prices come from it'] : [])]
  if (used.length > 0) return fail(409, 'VENUE_IN_USE', `Your ${used.join(' and ')}. Choose another broker for that first, under Where orders and prices go.`, { roles: used })
  const open = openCount(e, venue)
  if (open > 0) return fail(409, 'VENUE_HAS_EXPOSURE', `${String(open)} ${open === 1 ? 'trade is' : 'trades are'} still open or working there. Close ${open === 1 ? 'it' : 'them'} first, so nothing is left without a broker.`, { open })
  e.venueState[venue] = 'NOT_LINKED'
  save(e, { [`venue.${venue}.enabled`]: false }, `disconnected ${venue}`)
  e.journal.append('venue', 'VenueUnlinked', e.market.now, { venue })
  return { ok: true, venue }
}
/** Start pairing: a one-time code, valid for the configured time, that the owner sends to the bot. */
export function startTelegram(e: MockEngine): Outcome {
  const ttl = e.config.num('alerts.telegram.pairing_ttl_seconds')
  const t = e.messaging.startTelegram(e.market.now, ttl)
  return t.state === 'PAIRING' ? { ok: true, code: t.code, expires_in_s: ttl } : fail(500, 'PAIRING_FAILED', 'Pairing could not start')
}
/** The bot receiving `/start <code>`. In the real engine this arrives from Telegram; the mock lets the screen play the bot. */
export function bindTelegram(e: MockEngine, b: Record<string, unknown>): Outcome {
  if (!e.messaging.bindTelegram(text(b.code), e.market.now, '@veera_trader')) return fail(422, 'CODE_NOT_ACCEPTED', 'That code is wrong, or it has expired. Start again for a new one.')
  save(e, { 'alerts.channel.telegram.enabled': true }, 'paired telegram')
  e.journal.append('alerts', 'ChannelPaired', e.market.now, { channel: 'telegram' })
  return { ok: true, handle: '@veera_trader' }
}
export function unpairTelegram(e: MockEngine): Outcome {
  e.messaging.unpairTelegram()
  save(e, { 'alerts.channel.telegram.enabled': false }, 'removed telegram')
  return { ok: true }
}
const EMAIL = /^[^\s@]+@[^\s@]+\.[^\s@]+$/
export function startEmail(e: MockEngine, b: Record<string, unknown>): Outcome {
  const address = text(b.address).trim()
  if (!EMAIL.test(address)) return fail(400, 'INVALID_ADDRESS', 'Type the address as name@example.com.')
  return { ok: true, code: e.messaging.startEmail(address, e.market.now) }
}
export function verifyEmail(e: MockEngine, b: Record<string, unknown>): Outcome {
  if (!e.messaging.verifyEmail(text(b.code))) return fail(422, 'CODE_NOT_ACCEPTED', 'That code does not match. Check the email and try again.')
  save(e, { 'alerts.channel.email.enabled': true }, 'verified email')
  return { ok: true }
}
export function removeEmail(e: MockEngine): Outcome {
  e.messaging.removeEmail()
  save(e, { 'alerts.channel.email.enabled': false }, 'removed email')
  return { ok: true }
}
