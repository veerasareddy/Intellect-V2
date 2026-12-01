// The Config page's endpoints: the page, its history and export, and the commands that check, apply, restore and import settings. A change is
// checked as a whole and applied as one new version, or refused with the reason for each setting in plain words (REQ-CFG-003, REQ-UI-040).
import type { CommandResult } from '@engine/contract/live'
import { engine } from './adapter'
import { alertsPanelWire, previewWire, testSend } from './alertsPanel'
import { connectionsWire } from './connections'
import { changeWire, checksumOf, exportWire, historyWire, markRestart, planNames, settingsWire } from './settings'
import { NOT_READ_YET } from './settingsReach'
import { activationText, fieldById, fieldWire, isIncluded, itemLabel, plainError, shown, stored } from './settingsFields'
type Val = string | number | boolean
type Body = Record<string, unknown> | undefined
interface Reply { status?: number; body: unknown }
const refused = (status: number, reason_code: string, message: string, evidence: Record<string, unknown> = {}): Reply => ({ status, body: { reason_code, message, evidence } })
const fail = (r: Extract<CommandResult, { ok: false }>): Reply => refused(r.status, r.reason_code, r.message, r.evidence)
const typedOf = (v: unknown): string | boolean | null => (typeof v === 'boolean' || typeof v === 'string' ? v : typeof v === 'number' ? String(v) : null)
interface Checked { readonly proposed: Record<string, Val>; readonly errors: Record<string, string> }
/** What the typed changes are as the configuration stores them, with the settings that would not change anything left out, and why any is refused. */
function check(typed: unknown): Checked {
  const proposed: Record<string, Val> = {}
  const errors: Record<string, string> = {}
  const values = engine.config.effective.values
  for (const [id, raw] of Object.entries(typeof typed === 'object' && typed !== null ? typed : {})) {
    const f = fieldById(id), t = typedOf(raw)
    if (!f || t === null) { errors[id] = plainError('UNKNOWN_FIELD', f); continue }
    const next = stored(f, t)
    if (String(values[id]) !== String(next)) proposed[id] = next
  }
  const checked = engine.command('config_check', { changes: proposed })
  const codes = (checked.ok ? (checked.data?.errors as Record<string, string> | undefined) : undefined) ?? {}
  for (const [id, code] of Object.entries(codes)) errors[id] = plainError(code, fieldById(id))
  return { proposed, errors }
}
function validate(b: Body): Reply {
  const { proposed, errors } = check(b?.changes)
  const values = engine.config.effective.values
  const rows = Object.keys({ ...proposed, ...errors }).flatMap((id) => { const f = fieldById(id); return f ? [{ ...changeWire(f, values[id], proposed[id]), error: errors[id] ?? null }] : [] })
  const effects: Record<string, number> = { HOT: 0, NEXT_TRADE: 0, NEXT_FLAT: 0, RESTART: 0 }
  for (const id of Object.keys(proposed)) { const a = fieldById(id)?.activation; if (a !== undefined) effects[a] = (effects[a] ?? 0) + 1 }
  return { body: { can_apply: rows.length > 0 && Object.keys(errors).length === 0, rows, effects } }
}
function apply(b: Body): Reply {
  const { proposed, errors } = check(b?.changes)
  if (Object.keys(errors).length > 0) return refused(422, 'CONFIG_VALIDATION_FAILED', 'The change was refused and nothing was saved', { errors })
  if (Object.keys(proposed).length === 0) return refused(422, 'NO_CHANGE', 'Nothing has changed', {})
  const r = engine.command('config_apply_changes', { changes: proposed, note: typeof b?.note === 'string' ? b.note.slice(0, 120) : '' })
  if (!r.ok) return fail(r)
  markRestart(Object.keys(proposed))
  return { status: 200, body: { version: r.data?.version, changed: Object.keys(proposed).length, at: new Date().toISOString(), applied: Object.keys(proposed).flatMap((id) => { const f = fieldById(id); return f ? [appliedWire(f)] : [] }) } }
}
const WHEN: Readonly<Record<string, string>> = { HOT: 'IN_FORCE', NEXT_TRADE: 'NEXT_TRADE', NEXT_FLAT: 'WHEN_FLAT', RESTART: 'AFTER_RESTART' }
/** Where a saved change stands: in force now (the engine reads it the next time it uses it), or waiting for the next trade, for no position, or for a restart. */
function appliedWire(f: NonNullable<ReturnType<typeof fieldById>>) {
  return { id: f.id, label: fieldWire(f, undefined, planNames()).label, item_label: itemLabel(f.item), state: NOT_READ_YET.has(f.template) ? 'SAVED_ONLY' : (WHEN[f.activation] ?? 'IN_FORCE'), text: activationText(f.activation) }
}
function restore(b: Body): Reply {
  const version = Number(b?.version)
  const r = engine.command('config_restore', { version })
  return r.ok ? { status: 200, body: { version: r.data?.version } } : fail(r)
}
const isValues = (v: unknown): v is Record<string, Val> => typeof v === 'object' && v !== null && Object.values(v).every((x) => ['string', 'number', 'boolean'].includes(typeof x))
/** A bundle read back as typed changes to review. Its checksum must match its content; nothing is applied. */
function importBundle(b: Body): Reply {
  const bundle = b?.bundle as { format?: unknown; checksum?: unknown; values?: unknown } | undefined
  if (bundle?.format !== 'intellect-config' || !isValues(bundle.values)) return refused(400, 'BUNDLE_INVALID', 'This is not an Intellect configuration bundle', {})
  if (bundle.checksum !== checksumOf(bundle.values)) return refused(422, 'CHECKSUM_MISMATCH', 'The bundle was changed after it was exported, so it was not read', {})
  const current = engine.config.effective.values
  const changes: Record<string, string | boolean> = {}
  const skipped: { id: string; why: string }[] = []
  for (const [id, v] of Object.entries(bundle.values)) {
    const f = fieldById(id)
    if (!f) { skipped.push({ id, why: plainError('UNKNOWN_FIELD', f) }); continue }
    if (!isIncluded(f)) { skipped.push({ id, why: plainError('READ_ONLY', f) }); continue }
    if (String(current[id]) !== String(v)) changes[id] = shown(f, v)
  }
  return { body: { changes, skipped, count: Object.keys(changes).length } }
}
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
/** Returns the reply for a Config read or command, or undefined when the path is not one. */
export function handleSettings(method: string, path: string, b: Body): Reply | undefined {
  if (method === 'GET') {
    if (path === '/api/settings') return { body: settingsWire() }
    if (path === '/api/settings/history') return { body: { versions: historyWire() } }
    if (path === '/api/settings/alerts') return { body: alertsPanelWire() }
    if (path === '/api/connections') return { body: connectionsWire() }
    return path === '/api/settings/export' ? { body: exportWire() } : undefined
  }
  const ROUTES: Readonly<Record<string, (body: Body) => Reply>> = { '/api/settings/validate': validate, '/api/settings/apply': apply, '/api/settings/restore': restore, '/api/settings/import': importBundle, '/api/settings/alerts/test': alertTest, '/api/settings/alerts/preview': (body) => ({ body: previewWire(typeof body?.key === 'string' ? body.key : '') }) }
  if (method !== 'POST') return undefined
  return ROUTES[path]?.(b) ?? connection(path, b)
}
