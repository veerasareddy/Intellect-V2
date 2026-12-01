import { describe, expect, it } from 'vitest'
import { MockEngine } from '../engine'
const fresh = (): MockEngine => new MockEngine({ scenario: 'DRY_RUN_PIPELINE' })
const run = (e: MockEngine, name: string, body: Record<string, unknown>) => e.command(name, body)
const stateOf = (e: MockEngine, id: string): string | undefined => e.studio.find(id)?.state
describe('the Studio starts with the definitions the engine already runs (REQ-STU-017)', () => {
  it('lists the option strike scanners, the underlying scanners and the strategies, as ordinary definitions with their state from the configuration', () => {
    const e = fresh()
    const ids = e.studio.all().map((d) => d.id)
    expect(ids).toEqual(['spx_oss_call_2m', 'spx_oss_put_2m', 'es_5pt_move_call', 'spy_5pt_move_put', 'spx_oss_2m', 'es_5pt_scalper'])
    expect(['spx_oss_call_2m', 'spx_oss_2m', 'es_5pt_scalper'].map((id) => stateOf(e, id))).toEqual(['ACTIVE', 'ACTIVE', 'PAUSED'])
    expect(e.studio.find('spx_oss_2m')?.versions).toHaveLength(1)
    expect(e.studio.find('spx_oss_2m')?.origin).toBe('TEMPLATE')
  })
})
describe('pausing and resuming (REQ-STU-002, 12 §9.4)', () => {
  it('pausing stops what the engine runs, by switching the setting it reads, and moves the plan epoch', () => {
    const e = fresh()
    const before = e.studio.epoch
    const r = run(e, 'studio_pause', { id: 'spx_oss_call_2m' })
    expect(r).toMatchObject({ ok: true, data: { state: 'PAUSED', plan_epoch: before + 1, accepted: true, cleanup_complete: true } })
    expect(e.config.bool('oss.spx_oss_call_2m.enabled')).toBe(false)
    expect(e.scannersView().find((s) => s.id === 'spx_oss_call_2m')?.enabled).toBe(false)
    expect(stateOf(e, 'spx_oss_call_2m')).toBe('PAUSED')
  })
  it('resuming starts it again, and a strategy follows the same way', () => {
    const e = fresh()
    expect(run(e, 'studio_resume', { id: 'es_5pt_scalper' }).ok).toBe(true)
    expect(e.config.bool('lane.es_5pt_scalper.enabled')).toBe(true)
    expect(stateOf(e, 'es_5pt_scalper')).toBe('ACTIVE')
  })
  it('refuses to pause what is not running, and to resume what is not paused, saying which', () => {
    const e = fresh()
    expect(run(e, 'studio_resume', { id: 'spx_oss_2m' })).toMatchObject({ ok: false, reason_code: 'DEFINITION_NOT_PAUSED' })
    expect(run(e, 'studio_pause', { id: 'es_5pt_scalper' })).toMatchObject({ ok: false, reason_code: 'DEFINITION_NOT_ACTIVE' })
    expect(run(e, 'studio_pause', { id: 'nope' })).toMatchObject({ ok: false, reason_code: 'DEFINITION_NOT_FOUND' })
  })
  it('refuses a command made on an old version, so two edits cannot cross', () => {
    const e = fresh()
    expect(run(e, 'studio_pause', { id: 'spx_oss_2m', version: 7 })).toMatchObject({ ok: false, reason_code: 'STALE_VERSION' })
    expect(run(e, 'studio_pause', { id: 'spx_oss_2m', version: 1 }).ok).toBe(true)
  })
  it('records each lifecycle command in the journal', () => {
    const e = fresh()
    run(e, 'studio_pause', { id: 'spx_oss_2m' })
    expect(e.journal.records.filter((r) => r.stream === 'studio').map((r) => r.type)).toEqual(['DefinitionPaused'])
  })
})
describe('creating, duplicating and renaming (REQ-STU-015)', () => {
  it('creates a blank DRAFT with a new id that has never been used, and a DRAFT runs nothing', () => {
    const e = fresh()
    const r = run(e, 'studio_create', { kind: 'SCANNER', name: 'Morning breakout' })
    const id = String(r.ok ? r.data?.id : '')
    expect(id).toMatch(/^scn_[0-9a-z]{6}$/)
    expect(e.studio.find(id)).toMatchObject({ state: 'DRAFT', origin: 'USER', name: 'Morning breakout', versions: [] })
    const second = run(e, 'studio_create', { kind: 'STRATEGY', name: '' })
    expect(String(second.ok ? second.data?.id : '')).toMatch(/^str_/)
    expect(e.studio.find(String(second.ok ? second.data?.id : ''))?.name).toBe('New strategy')
  })
  it('refuses an unknown kind and creation past the limit, in words', () => {
    const e = fresh()
    expect(run(e, 'studio_create', { kind: 'WIZARD' })).toMatchObject({ ok: false, reason_code: 'UNKNOWN_KIND' })
    e.config.applyChanges({ 'studio.max_strategies': 3 }, e.market.now, 'small limit', Object.keys(e.wealth.ladders))
    expect(run(e, 'studio_create', { kind: 'STRATEGY' }).ok).toBe(true)
    expect(run(e, 'studio_create', { kind: 'STRATEGY' })).toMatchObject({ ok: false, reason_code: 'QUOTA_EXCEEDED' })
  })
  it('duplicates into a new DRAFT with the same body, leaving the source as it was', () => {
    const e = fresh()
    const r = run(e, 'studio_duplicate', { id: 'spx_oss_2m' })
    const copy = e.studio.find(String(r.ok ? r.data?.id : ''))
    expect(copy).toMatchObject({ kind: 'STRATEGY', state: 'DRAFT', name: 'SPX strikes · DAY shield (copy)' })
    expect(copy?.draft?.body).toEqual(e.studio.find('spx_oss_2m')?.versions[0]?.body)
    expect(stateOf(e, 'spx_oss_2m')).toBe('ACTIVE')
  })
  it('renames without a new version or a new plan epoch, and refuses an empty or a long name', () => {
    const e = fresh()
    const epoch = e.studio.epoch
    expect(run(e, 'studio_rename', { id: 'spx_oss_2m', name: '  Morning strikes ' }).ok).toBe(true)
    expect(e.studio.find('spx_oss_2m')).toMatchObject({ name: 'Morning strikes' })
    expect(e.studio.find('spx_oss_2m')?.versions).toHaveLength(1)
    expect(e.studio.epoch).toBe(epoch)
    expect(run(e, 'studio_rename', { id: 'spx_oss_2m', name: '   ' })).toMatchObject({ ok: false, reason_code: 'NAME_LENGTH' })
    expect(run(e, 'studio_rename', { id: 'spx_oss_2m', name: 'x'.repeat(61) })).toMatchObject({ ok: false, reason_code: 'NAME_LENGTH' })
  })
  it('counts only definitions that still live against the limits', () => {
    const e = fresh()
    expect(e.studio.use()).toEqual({ scanners: 4, strategies: 2, active_scanners: 2 })
    run(e, 'studio_create', { kind: 'SCANNER' })
    expect(e.studio.use().scanners).toBe(5)
  })
})
