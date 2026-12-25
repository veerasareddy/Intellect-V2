import { describe, expect, it } from 'vitest'
import { MockEngine } from '../engine'
import { ruleOf } from '../studio/catalogue'
import type { PreviewResult } from '../studio/preview'

const fresh = (): MockEngine => new MockEngine({ scenario: 'DRY_RUN_PIPELINE' })
const cond = (type: string, over: Record<string, unknown> = {}, on = 'ES', frame = '5m') => ({ type, on, frame, params: { ...Object.fromEntries((ruleOf(type)?.params ?? []).map((p) => [p.key, p.default])), ...over } })
const scanner = (items: unknown[], over: Record<string, unknown> = {}) => ({ trade: 'ES', direction: 'CALL', cooldown_seconds: 60, root: { op: 'ALL', items }, ...over })
const move = scanner([cond('price_move', { direction: 'up', points: 5, bars: 1 })])
const previewOf = (e: MockEngine, id: string): PreviewResult => {
  const r = e.command('studio_preview', { id })
  if (!r.ok) throw new Error(`${r.reason_code}: ${r.message}`)
  return (r.data as { preview: PreviewResult }).preview
}
const count = (p: PreviewResult, key: string): number => p.counts.find((c) => c.key === key)?.count ?? Number.NaN
const newScanner = (e: MockEngine, body: Record<string, unknown>): string => {
  const made = e.command('studio_create', { kind: 'SCANNER', name: 'Preview test' })
  const id = String(made.ok ? made.data?.id : '')
  expect(e.command('studio_save_draft', { id, body }).ok).toBe(true)
  return id
}

describe('previewing a scanner (REQ-STU-006)', () => {
  it('replays the last five sessions on recorded bars, names the engine and says the bars are simulated', () => {
    const p = previewOf(fresh(), 'es_5pt_move_call')
    expect(p).toMatchObject({ engine: 'REPLAY', kind: 'SCANNER', sessions: 5 })
    expect(p.label).toContain('SIMULATED')
    expect(count(p, 'moments')).toBeGreaterThan(700)
    expect(count(p, 'fired')).toBe(p.samples_total)
    expect(count(p, 'passed')).toBe(count(p, 'fired') + count(p, 'cooled'))
    expect(p.samples.every((s) => s.outcome === 'SIGNAL' && s.gates[0]?.verdict === 'PASS')).toBe(true)
  })
  it('gives the same answer every time (golden) and changes nothing it replays', () => {
    const e = fresh()
    const before = JSON.stringify(e.studio.find('es_5pt_move_call'))
    expect(previewOf(e, 'es_5pt_move_call')).toEqual(previewOf(e, 'es_5pt_move_call'))
    expect(JSON.stringify(e.studio.find('es_5pt_move_call'))).toBe(before)
    expect(previewOf(fresh(), 'spx_oss_put_2m')).toEqual(previewOf(fresh(), 'spx_oss_put_2m'))
    // Four whole previews: 2 s alone, more than the usual 5 s on a computer that is busy.
  }, 30_000)
  it('fires an option strike scanner on a contract of its own side, inside its premium band, one at a time and no closer than its cooldown', () => {
    const p = previewOf(fresh(), 'spx_oss_put_2m')
    expect(p.samples.length).toBeGreaterThan(0)
    for (const s of p.samples) {
      expect(s.contract).toMatch(/:P$/)
      expect(s.premium).toBeGreaterThanOrEqual(2.5)
      expect(s.premium).toBeLessThanOrEqual(5)
    }
    const per = new Map<string, number>()
    for (const s of p.samples) { const last = per.get(s.contract ?? ''); if (last !== undefined) expect(s.ts - last).toBeGreaterThanOrEqual(60_000); per.set(s.contract ?? '', s.ts) }
    expect(new Set(p.samples.map((s) => s.ts)).size).toBe(p.samples.length)
  })
  it('records how each condition fared, by its place in the tree', () => {
    const p = previewOf(fresh(), 'es_5pt_move_call')
    expect(p.conditions).toHaveLength(1)
    const c = p.conditions[0]
    expect(c).toMatchObject({ gate: 'signal', path: [0], type: 'price_move' })
    expect((c?.pass ?? 0) + (c?.fail ?? 0) + (c?.skip ?? 0)).toBe(count(p, 'moments'))
  })
  it('never fires on a condition it cannot judge, and names why', () => {
    const e = fresh()
    const p = previewOf(e, newScanner(e, scanner([cond('trend_decision', { state: 'STRONG_UP' }, 'ES', '5m')])))
    expect(count(p, 'fired')).toBe(0)
    expect(p.skipped.find((s) => s.code === 'NOT_BUILT')?.count).toBeGreaterThan(700)
    const long = previewOf(e, newScanner(e, scanner([cond('price_move', {}, 'ES', '1h')])))
    expect(count(long, 'fired')).toBe(0)
    expect(long.skipped.some((s) => s.code === 'FRAME_NOT_BUILT')).toBe(true)
  })
  it('refuses a draft that does not pass its check, and a definition that does not exist', () => {
    const e = fresh()
    expect(e.command('studio_preview', { id: newScanner(e, scanner([])) })).toMatchObject({ ok: false, reason_code: 'CONFIG_VALIDATION_FAILED' })
    expect(e.command('studio_preview', { id: 'nope' })).toMatchObject({ ok: false, reason_code: 'DEFINITION_NOT_FOUND' })
  })
})

describe('previewing a strategy (REQ-SIG-006)', () => {
  it('takes every signal through the gates and accounts for each one', () => {
    const p = previewOf(fresh(), 'es_5pt_scalper')
    const dropped = ['OUTSIDE_WINDOW', 'COOLING', 'ONLY_IF_FAILED', 'ONLY_IF_SKIPPED', 'NO_STRIKE', 'NO_GO_WAIT', 'NO_GO', 'INSUFFICIENT_DATA', 'BYPASSED', 'ENTRY'].reduce((n, k) => n + count(p, k), 0)
    expect(count(p, 'heard')).toBeGreaterThan(0)
    expect(dropped).toBe(count(p, 'heard'))
    expect(p.notes.join(' ')).toContain('open trades')
  })
  it('lets nothing through outside its trade windows', () => {
    const e = fresh()
    const body = JSON.parse(JSON.stringify(e.studio.find('es_5pt_scalper')?.versions[0]?.body)) as Record<string, unknown>
    e.command('studio_save_draft', { id: 'es_5pt_scalper', body: { ...body, windows: [{ from: '03:00', to: '03:30' }] }, base_version: 1 })
    const p = previewOf(e, 'es_5pt_scalper')
    expect(count(p, 'OUTSIDE_WINDOW')).toBe(count(p, 'heard'))
    expect(count(p, 'ENTRY')).toBe(0)
  })
  it('turns a signal away for a NO-GO and then waits before looking at the same strike again', () => {
    const p = previewOf(fresh(), 'es_5pt_scalper')
    expect(count(p, 'NO_GO')).toBeGreaterThan(0)
    expect(count(p, 'NO_GO_WAIT')).toBeGreaterThan(0)
    const insufficient = p.conditions.filter((c) => c.gate === 'confirm')
    expect(insufficient.length).toBeGreaterThan(0)
  })
  it('judges the VOG data rules: a strike with too few bars is INSUFFICIENT_DATA, never GO, unless the strategy bypasses', () => {
    const e = fresh()
    const body = JSON.parse(JSON.stringify(e.studio.find('es_5pt_scalper')?.versions[0]?.body)) as { confirm: Record<string, unknown> }
    const strict = previewOf(e, 'es_5pt_scalper')
    expect(count(strict, 'INSUFFICIENT_DATA')).toBeGreaterThan(0)
    expect(count(strict, 'BYPASSED')).toBe(0)
    e.command('studio_save_draft', { id: 'es_5pt_scalper', body: { ...body, confirm: { ...body.confirm, bypass_when_short: true } }, base_version: 1 })
    const loose = previewOf(e, 'es_5pt_scalper')
    expect(count(loose, 'INSUFFICIENT_DATA')).toBe(0)
    expect(count(loose, 'BYPASSED')).toBeGreaterThan(0)
  })
})

describe('applying a draft (REQ-STU-006, REQ-STU-007)', () => {
  it('refuses a draft that was not previewed, and one that changed after it was', () => {
    const e = fresh()
    const id = newScanner(e, move)
    expect(e.command('studio_apply', { id })).toMatchObject({ ok: false, reason_code: 'PREVIEW_REQUIRED' })
    previewOf(e, id)
    e.command('studio_save_draft', { id, body: scanner([cond('price_move', { points: 6 })]) })
    expect(e.command('studio_apply', { id })).toMatchObject({ ok: false, reason_code: 'PREVIEW_REQUIRED' })
    expect(e.studio.find(id)?.versions).toHaveLength(0)
  })
  it('makes a previewed new scanner version 1, running, in a new plan epoch', () => {
    const e = fresh()
    const id = newScanner(e, move)
    previewOf(e, id)
    const epoch = e.studio.epoch
    expect(e.command('studio_apply', { id })).toMatchObject({ ok: true, data: { version: 1, state: 'ACTIVE', plan_epoch: epoch + 1, phase: 'ACCEPTED' } })
    const d = e.studio.find(id)
    expect(d).toMatchObject({ state: 'ACTIVE', draft: null })
    expect(d?.versions[0]).toMatchObject({ version: 1, cause: 'OWNER_EDIT', epoch: epoch + 1 })
    expect(e.command('studio_apply', { id })).toMatchObject({ ok: false, reason_code: 'NO_DRAFT' })
  })
  it('adds a version to a running definition and leaves every earlier version as it was, and keeps a paused one paused', () => {
    const e = fresh()
    const first = JSON.stringify(e.studio.find('es_5pt_move_call')?.versions[0])
    expect(e.studio.find('es_5pt_move_call')?.state).toBe('PAUSED')
    e.command('studio_save_draft', { id: 'es_5pt_move_call', body: scanner([cond('price_move', { points: 7 })]), base_version: 1 })
    previewOf(e, 'es_5pt_move_call')
    expect(e.command('studio_apply', { id: 'es_5pt_move_call' })).toMatchObject({ ok: true, data: { version: 2, state: 'PAUSED' } })
    const d = e.studio.find('es_5pt_move_call')
    expect(JSON.stringify(d?.versions[0])).toBe(first)
    expect(d?.versions).toHaveLength(2)
    expect(d?.state).toBe('PAUSED')
  })
  it('refuses a draft based on a version that is no longer the one in force, and an invalid one', () => {
    const e = fresh()
    e.command('studio_save_draft', { id: 'es_5pt_move_call', body: move, base_version: 1 })
    previewOf(e, 'es_5pt_move_call')
    expect(e.command('studio_apply', { id: 'es_5pt_move_call', base_version: 9 })).toMatchObject({ ok: false, reason_code: 'STALE_VERSION' })
    const id = newScanner(e, scanner([cond('price_move', { points: 0 })]))
    expect(e.command('studio_apply', { id })).toMatchObject({ ok: false, reason_code: 'CONFIG_VALIDATION_FAILED' })
  })
  it('refuses to start another scanner when the limit on running scanners is reached', () => {
    const e = fresh()
    const max = e.config.num('studio.max_active_scanners')
    const have = e.studio.use().active_scanners
    for (let i = have; i < max; i++) {
      const id = newScanner(e, move)
      previewOf(e, id)
      expect(e.command('studio_apply', { id }).ok).toBe(true)
    }
    const id = newScanner(e, move)
    previewOf(e, id)
    expect(e.command('studio_apply', { id })).toMatchObject({ ok: false, reason_code: 'QUOTA_EXCEEDED' })
  })
})
describe('the sample list of a strategy preview', () => {
  it('lists the entries before the signals it turned away', () => {
    const p = previewOf(fresh(), 'es_5pt_scalper')
    const acted = p.samples.map((s) => s.outcome === 'ENTRY' || s.outcome === 'BYPASSED')
    expect(acted.some(Boolean)).toBe(true)
    expect(acted.indexOf(false)).toBeGreaterThanOrEqual(acted.lastIndexOf(true))
  })
})
