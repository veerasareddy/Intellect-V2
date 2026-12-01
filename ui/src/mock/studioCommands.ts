// The Studio's endpoints (19-api.md /v1/studio): the list, one definition, and the lifecycle commands. A command is answered with what the engine said:
// accepted, or refused with { reason_code, message, evidence } (REQ-API-001).
import type { CommandResult } from '@engine/contract/live'
import { engine } from './adapter'
import { catalogueWire, previewWire, studioDetailWire, studioListWire } from './studio'
interface Reply { status?: number; body: unknown }
type Body = Record<string, unknown> | undefined
const fail = (r: Extract<CommandResult, { ok: false }>): Reply => ({ status: r.status, body: { reason_code: r.reason_code, message: r.message, evidence: r.evidence } })
const answer = (r: CommandResult): Reply => (r.ok ? { status: 200, body: r.data ?? {} } : fail(r))
const answerPreview = (r: CommandResult): Reply => (r.ok ? { status: 200, body: previewWire(r.data ?? {}) } : fail(r))
const ONE = /^\/api\/studio\/definitions\/([\w-]+)(?:\/(duplicate|pause|resume|name|draft|validate|preview|apply))?$/
/** Each command of one definition by the verb and the last word of its path. */
const COMMANDS: Readonly<Record<string, string>> = { 'POST duplicate': 'studio_duplicate', 'POST pause': 'studio_pause', 'POST resume': 'studio_resume', 'POST validate': 'studio_validate', 'POST preview': 'studio_preview', 'POST apply': 'studio_apply', 'PUT draft': 'studio_save_draft', 'DELETE draft': 'studio_discard_draft', 'PATCH name': 'studio_rename' }
function one(method: string, id: string, action: string | undefined, b: Body): Reply | undefined {
  if (method === 'GET' && action === undefined) {
    const found = studioDetailWire(id)
    return found ? { body: found } : { status: 404, body: { reason_code: 'DEFINITION_NOT_FOUND', message: 'That scanner or strategy does not exist.', evidence: { id } } }
  }
  const name = COMMANDS[`${method} ${action ?? ''}`]
  if (name === undefined) return undefined
  const result = engine.command(name, { ...b, id })
  return name === 'studio_preview' ? answerPreview(result) : answer(result)
}
/** Returns the reply for a Studio read or command, or undefined when the path is not one. */
export function handleStudio(method: string, path: string, query: URLSearchParams, b: Body): Reply | undefined {
  if (method === 'GET' && path === '/api/studio/catalogue') return { body: catalogueWire() }
  if (path === '/api/studio/definitions') {
    if (method === 'GET') return { body: studioListWire(query.get('kind'), query.get('state')) }
    return method === 'POST' ? answer(engine.command('studio_create', b ?? {})) : undefined
  }
  const m = ONE.exec(path)
  return m?.[1] === undefined ? undefined : one(method, m[1], m[2], b)
}
