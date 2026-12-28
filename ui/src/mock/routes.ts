// UI REST endpoints answered from the V2 mock engine. Reads come from adapter.ts; actions call the
// V2 engine's own commands, so every rule (preflight, protection, ledger, wealth) is the V2 one.
import * as A from './adapter'
import { positionsWire } from './positions'
import { handlePositionCommand } from './positionCommands'
import { handleManual } from './manualCommands'
import { handleSpreads } from './spreadCommands'
import { handleSettings } from './settingsCommands'
import { handleStudio } from './studioCommands'
import { handleWealth } from './wealthCommands'

export interface MockResponse { status?: number; body: unknown }
type Body = Record<string, unknown> | undefined
const ok = (body: unknown): MockResponse => ({ body })

export function handle(method: string, path: string, q: URLSearchParams, raw: unknown): MockResponse | undefined {
  const b = (raw && typeof raw === 'object' ? raw : undefined) as Body
  const GET = method === 'GET', POST = method !== 'GET'
  // ── session ──
  if (GET && path === '/api/config/meta') return ok({ status: 'ok', data: { active_environment: 'paper', environment: 'paper' } })
  if (GET && path === '/api/auth/tws-status') return ok({ status: 'live', data: { paper: true, live: false, paper_port: 7497, live_port: 7496, neither: false } })
  if (POST && path === '/api/auth/login') return ok({ token: btoa(JSON.stringify({ sub: 'veera', role: 'owner' })), username: 'veera', display_name: 'Veera', environment: 'paper' })
  // ── system ──
  if (GET && path === '/api/system/app-version') return ok(A.envelope({ version: 'v2.0 · mock engine', git_sha: 'mock', boot_id: 'mock', in_docker: false, seed_date: 'unknown' }))
  // ── manual orders ──
  // ── spreads ──
  // ── portfolio, wealth, trades ──
  if (GET && path === '/api/positions') return ok(positionsWire())
  const command = handlePositionCommand(method, path, b) ?? handleWealth(method, path, q, b) ?? handleManual(method, path, q, b) ?? handleSpreads(method, path, q, b) ?? handleSettings(method, path, b) ?? handleStudio(method, path, q, b)
  if (command) return command
  // ── config (read-only on the mock; the manifest-generated Config replaces it, 28 A12) ──
  return undefined
}
