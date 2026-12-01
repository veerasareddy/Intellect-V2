import { beforeAll, describe, expect, it, vi } from 'vitest'
import type * as Commands from '../studioCommands'
import type * as Adapter from '../adapter'
let handle: typeof Commands.handleStudio
let engine: typeof Adapter.engine
beforeAll(async () => {
  vi.useFakeTimers()
  vi.stubGlobal('window', { location: { search: '' } })
  ;({ engine } = await import('../adapter'))
  ;({ handleStudio: handle } = await import('../studioCommands'))
})
type Obj = Record<string, unknown>
const call = (method: string, path: string, body?: Obj, query = ''): { status?: number; body: Obj } => {
  const r = handle(method, path, new URLSearchParams(query), body)
  if (!r) throw new Error(`no route for ${method} ${path}`)
  return { ...(r.status === undefined ? {} : { status: r.status }), body: r.body as Obj }
}
interface Row { id: string; kind: string; name: string; state: string; version: number | null; sentence: string; origin: string }
interface List { definitions: Row[]; plan_epoch: number; catalogue_version: string; quota: Record<string, { used: number; max: number }> }
const list = (query = ''): List => call('GET', '/api/studio/definitions', undefined, query).body as unknown as List
describe('the Studio list (REQ-STU-002)', () => {
  it('lists every definition with its state and a sentence saying what it does, and the limits in use', () => {
    const l = list()
    expect(l.definitions.map((d) => d.id)).toEqual(['spx_oss_call_2m', 'spx_oss_put_2m', 'es_5pt_move_call', 'spy_5pt_move_put', 'spx_oss_2m', 'es_5pt_scalper'])
    expect(l.definitions.find((d) => d.id === 'spx_oss_call_2m')?.sentence).toBe('calls on SPX · 1 condition · looks at option strikes')
    expect(l.definitions.find((d) => d.id === 'es_5pt_move_call')?.sentence).toBe('calls on ES · 1 condition')
    expect(l.definitions.find((d) => d.id === 'spx_oss_2m')?.sentence).toBe('listens to 2 scanners · calls and puts · DAY shield · target 25%')
    expect(l.quota.scanners).toEqual({ used: 4, max: 200 })
    expect(l.quota.strategies).toEqual({ used: 2, max: 50 })
    expect(l.catalogue_version).toMatch(/^\d{4}\.\d+\.\d+$/)
  })
  it('filters by kind, with SCANNER meaning both kinds of scanner, and by state', () => {
    expect(list('kind=SCANNER').definitions.map((d) => d.kind)).toEqual(['SCANNER', 'SCANNER', 'SCANNER', 'SCANNER'])
    expect(list('kind=STRATEGY').definitions).toHaveLength(2)
    expect(list('state=PAUSED').definitions.every((d) => d.state === 'PAUSED')).toBe(true)
  })
  it('shows one definition with its versions, newest first, and refuses one that does not exist', () => {
    const d = call('GET', '/api/studio/definitions/spx_oss_2m').body as unknown as { versions: { version: number; cause: string }[] }
    expect(d.versions).toEqual([expect.objectContaining({ version: 1, cause: 'TEMPLATE' })])
    expect(call('GET', '/api/studio/definitions/nope')).toMatchObject({ status: 404, body: { reason_code: 'DEFINITION_NOT_FOUND' } })
  })
})
describe('the Studio commands', () => {
  it('creates a draft, renames it, duplicates it, and the list shows them', () => {
    const made = call('POST', '/api/studio/definitions', { kind: 'SCANNER', name: 'Morning breakout' })
    const id = String(made.body.id)
    expect(made.status).toBe(200)
    expect(call('PATCH', `/api/studio/definitions/${id}/name`, { name: 'Breakout' }).status).toBe(200)
    const copy = String(call('POST', `/api/studio/definitions/${id}/duplicate`).body.id)
    const rows = list().definitions
    expect(rows.find((r) => r.id === id)).toMatchObject({ name: 'Breakout', state: 'DRAFT', version: null, sentence: 'Empty draft: nothing to run yet.' })
    expect(rows.find((r) => r.id === copy)?.name).toBe('Breakout (copy)')
  })
  it('pauses and resumes, moving the plan epoch, and refuses in words what cannot be done', () => {
    const epoch = list().plan_epoch
    const paused = call('POST', '/api/studio/definitions/spx_oss_put_2m/pause', {})
    expect(paused.body).toMatchObject({ state: 'PAUSED', plan_epoch: epoch + 1, accepted: true })
    expect(engine.config.bool('oss.spx_oss_put_2m.enabled')).toBe(false)
    const again = call('POST', '/api/studio/definitions/spx_oss_put_2m/pause', {})
    expect(again).toMatchObject({ status: 409, body: { reason_code: 'DEFINITION_NOT_ACTIVE' } })
    expect(call('POST', '/api/studio/definitions/spx_oss_put_2m/resume', {}).status).toBe(200)
  })
  it('refuses a name that is not 1 to 60 characters and a kind that does not exist', () => {
    expect(call('PATCH', '/api/studio/definitions/spx_oss_2m/name', { name: '' })).toMatchObject({ status: 400, body: { reason_code: 'NAME_LENGTH' } })
    expect(call('POST', '/api/studio/definitions', { kind: 'WIZARD' })).toMatchObject({ status: 400, body: { reason_code: 'UNKNOWN_KIND' } })
  })
})
describe('the strategy editor\'s catalogue and detail (ADR-0022 addendum)', () => {
  it('offers the presets of both gates, the ways to price an entry, the zones, the plans and what each shield does, with a starting body that has no side chosen', () => {
    const part = (call('GET', '/api/studio/catalogue').body as { strategy: Obj }).strategy as { default_amount: number; starting: Obj; presets: Obj; price_bases: { value: string }[]; zones: { value: string }[]; plans: string[]; shields: { DAY: Obj; RAPID: Obj } }
    expect(part.price_bases.map((b) => b.value)).toEqual(['BID', 'MID', 'ASK'])
    expect(part.zones.map((z) => z.value)).toEqual(['America/New_York', 'America/Chicago'])
    expect(part.plans).toContain('WM235K')
    expect(part.shields.DAY).toEqual({ hard_stop_pct: 0.6, soft_stop_pct: 0.3, time_stop_minutes: 15, max_hold_minutes: 60 })
    expect(part.shields.RAPID).toMatchObject({ hard_stop_pct: 0.2 })
    expect(Object.keys(part.presets)).toEqual(['only_if', 'confirm'])
    expect(part.starting).toMatchObject({ scanner_ids: [], windows: [{ from: '09:35', to: '15:30' }], only_if: {}, buy: { price_basis: 'BID' } })
    expect(part.starting.direction).toBeUndefined()
    expect(part.starting.size).toEqual({ wealth_plan: null })
    expect(part.default_amount).toBe(5000)
  })
  it('sends a strategy with the body it holds and the engine\'s check of it, valid for the engine\'s own', () => {
    const detail = call('GET', '/api/studio/definitions/spx_oss_2m').body as { body: Obj; check: Obj }
    expect(detail.body).toMatchObject({ direction: 'BOTH', scanner_ids: ['spx_oss_call_2m', 'spx_oss_put_2m'], protect: { shield: 'DAY' } })
    expect(detail.check).toMatchObject({ valid: true, issues: [] })
  })
})
