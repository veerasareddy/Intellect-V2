// The alert routing and the broker and message cards of the Config page: what the mock answers until the engine does (M1-84, M1-116).
import type { CommandResult } from '@engine/contract/live'
import { engine } from './adapter'
import { alertsPanelWire, previewWire, testSend } from './alertsPanel'
import { connectionsWire } from './connections'
type Body = Record<string, unknown> | undefined
interface Reply { status?: number; body: unknown }
const refused = (status: number, reason_code: string, message: string, evidence: Record<string, unknown> = {}): Reply => ({ status, body: { reason_code, message, evidence } })
const fail = (r: Extract<CommandResult, { ok: false }>): Reply => refused(r.status, r.reason_code, r.message, r.evidence)
const BROKER_PATH = /^\/api\/connections\/brokers\/(\w+)\/(connect|disconnect)$/
const CHANNEL_PATH = /^\/api\/connections\/(telegram|email)\/(start|bind|verify|unpair|remove)$/
const CHANNEL_COMMAND: Readonly<Record<string, string>> = { 'telegram/start': 'telegram_start', 'telegram/bind': 'telegram_bind', 'telegram/unpair': 'telegram_unpair', 'email/start': 'email_start', 'email/verify': 'email_verify', 'email/remove': 'email_remove' }
const answer = (r: ReturnType<typeof engine.command>): Reply => (r.ok ? { status: 200, body: r.data ?? {} } : fail(r))
/** Connect or disconnect a broker, answered with what the engine said. */
function brokerCommand(path: string, b: Body): Reply | undefined {
  const m = BROKER_PATH.exec(path)
  if (!m?.[1] || !m[2]) return undefined
  return answer(engine.command(m[2] === 'connect' ? 'venue_connect' : 'venue_disconnect', { venue: m[1], environment: b?.environment, fields: b?.fields, authorized: b?.authorized }))
}
/** Pair, verify or remove Telegram or email, answered with what the engine said. */
function channelCommand(path: string, b: Body): Reply | undefined {
  const m = CHANNEL_PATH.exec(path)
  const name = m?.[1] && m[2] ? CHANNEL_COMMAND[`${m[1]}/${m[2]}`] : undefined
  return name === undefined ? undefined : answer(engine.command(name, b ?? {}))
}
const connection = (path: string, b: Body): Reply | undefined => brokerCommand(path, b) ?? channelCommand(path, b)
function alertTest(b: Body): Reply {
  const r = testSend(typeof b?.channel === 'string' ? b.channel : '')
  return r.ok ? { status: 200, body: { note: r.note } } : refused(r.status, r.code, r.message, {})
}
/** Returns the reply for an Alerts or Connect read or command, or undefined when the path is not one. */
export function handleConnect(method: string, path: string, b: Body): Reply | undefined {
  if (method === 'GET') {
    if (path === '/api/settings/alerts') return { body: alertsPanelWire() }
    return path === '/api/connections' ? { body: connectionsWire() } : undefined
  }
  if (method !== 'POST') return undefined
  if (path === '/api/settings/alerts/test') return alertTest(b)
  if (path === '/api/settings/alerts/preview') return { body: previewWire(typeof b?.key === 'string' ? b.key : '') }
  return connection(path, b)
}
