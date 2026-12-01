import { describe, expect, it } from 'vitest'
import { MockEngine } from '../engine'
import { FRAMES, RULES, ruleOf, warmupOf } from '../studio/catalogue'
import { checkScanner, readsAs } from '../studio/scannerCheck'
const limits = { maxDepth: 3, maxConditions: 12, symbols: ['SPX', 'SPY', 'ES'] }
const cond = (type: string, over: Record<string, unknown> = {}, on = 'SPX', frame = '5m') => ({ type, on, frame, params: { ...Object.fromEntries((ruleOf(type)?.params ?? []).map((p) => [p.key, p.default])), ...over } })
const strike = { price_min: 2.5, price_max: 5, delta_min: 0.1, delta_max: 0.7 }
const scanner = (items: unknown[], over: Record<string, unknown> = {}) => ({ trade: 'SPX', direction: 'CALL', cooldown_seconds: 60, strike, root: { op: 'ALL', items }, ...over })
const codes = (body: Record<string, unknown>): string[] => checkScanner(body, limits).issues.map((i) => i.code)
describe('the condition catalogue (ADR-0022)', () => {
  it('has the indicators the owner asked for, each as its own condition, and no packaged placeholders', () => {
    const types = RULES.map((r) => r.type)
    expect(new Set(types).size).toBe(types.length)
    for (const t of ['ema_cross', 'sma_relation', 'hull_direction', 'vwap_relation', 'rsi_threshold', 'rsi_cross', 'macd_cross', 'macd_relation', 'stoch_cross', 'adx_threshold', 'atr_expansion', 'rvol', 'ha_candles', 'consecutive_candles', 'moxy_momentum', 'moxy_accel', 'moxy_zero', 'moxy_cross_zero', 'moxy_cross_signal', 'trend_decision', 'price_level', 'price_move', 'ema_distance']) expect(types, t).toContain(t)
    expect(types.some((t) => t.startsWith('veera_'))).toBe(false)
  })
  it('gives every setting a default inside its own bounds, every sentence only settings that exist, and every condition at least one source', () => {
    for (const r of RULES) {
      expect(r.sources.length, r.type).toBeGreaterThan(0)
      for (const p of r.params) {
        if (p.min !== undefined) expect(p.default, `${r.type}.${p.key}`).toBeGreaterThanOrEqual(p.min)
        if (p.max !== undefined) expect(p.default, `${r.type}.${p.key}`).toBeLessThanOrEqual(p.max)
        if (p.kind === 'enum') expect(p.options?.map((o) => o.value), `${r.type}.${p.key}`).toContain(p.default)
      }
      for (const [, key] of r.sentence.matchAll(/\{(\w+)\}/g)) expect(r.params.map((p) => p.key), `${r.type} sentence`).toContain(key)
      for (const k of r.warmup.add) expect(r.params.map((p) => p.key), `${r.type} warmup`).toContain(k)
    }
  })
  it('offers the bar sizes the engine builds: an instrument or the VIX 1m to 15m, an option strike 2m, 5m and 15m', () => {
    expect(FRAMES.instrument.map((f) => f.value)).toEqual(['1m', '2m', '5m', '10m', '15m', '30m', '1h', '1d'])
    expect(FRAMES.vix).toEqual(FRAMES.instrument)
    expect(FRAMES.strike.map((f) => f.value)).toEqual(['2m', '5m', '15m'])
  })
  it('says how many completed bars a condition needs, from its own settings', () => {
    expect(warmupOf('ema_cross', { slow: 21 })).toBe(22)
    expect(warmupOf('moxy_cross_zero', { bars: 3 })).toBe(63)
    expect(warmupOf('no_such_rule', {})).toBe(0)
  })
})
describe('checking a scanner draft (REQ-STU-003, 004, 014)', () => {
  it('accepts a scanner that mixes instruments, the VIX and the option strike on their own time frames, and says what data it needs', () => {
    const c = checkScanner(scanner([cond('ha_candles', {}, 'SPX', '15m'), cond('moxy_cross_zero', { direction: 'above' }, 'SPX', '5m'), cond('price_vs_ema', { relation: 'below', length: 21 }, 'VIX', '5m'), cond('ema_cross', {}, 'STRIKE', '2m')]), limits)
    expect(c.valid).toBe(true)
    expect(c).toMatchObject({ conditions: 4, depth: 1, looks_at_strike: true })
    expect(c.needs).toEqual([{ on: 'SPX', frame: '15m', bars: 3 }, { on: 'SPX', frame: '5m', bars: 61 }, { on: 'STRIKE', frame: '2m', bars: 22 }, { on: 'VIX', frame: '5m', bars: 21 }])
  })
  it('reads as plain words, saying what each condition looks at, and the strikes it scans', () => {
    const text = readsAs(scanner([cond('moxy_cross_zero'), cond('ema_cross', {}, 'STRIKE', '2m')]))
    expect(text.split('\n')).toEqual([
      'Buy a call on SPX when all of these are true:', '  • SPX · 5m · Moxy momentum crosses above the zero line within the last 1 bar', '  • The option strike · 2m · EMA 8 crosses above EMA 21',
      'Strikes scanned: premium 2.50 to 5.00, delta 0.10 to 0.70.',
    ])
  })
  it('is not strike-aware, and asks nothing about strikes, until a condition looks at the option strike', () => {
    const c = checkScanner(scanner([cond('vwap_relation')], { strike: {} }), limits)
    expect(c).toMatchObject({ valid: true, looks_at_strike: false })
    expect(c.reads_as).not.toContain('Strikes scanned')
  })
  it('refuses a strike filter with the band the wrong way round, once a condition looks at the strike', () => {
    expect(codes(scanner([cond('ema_cross', {}, 'STRIKE', '2m')], { strike: { price_min: 5, price_max: 2, delta_min: 0.5, delta_max: 0.2 } }))).toEqual(['STRIKE_PRICE_INVALID', 'STRIKE_DELTA_INVALID'])
  })
  it('refuses an empty scanner, an unknown instrument, a missing direction and a cooldown out of range, each in words', () => {
    expect(codes(scanner([]))).toEqual(['NO_CONDITIONS'])
    expect(codes(scanner([cond('vwap_relation')], { trade: 'TSLA', direction: 'BOTH', cooldown_seconds: 5 }))).toEqual(['UNKNOWN_SYMBOL', 'DIRECTION_REQUIRED', 'COOLDOWN_INVALID'])
  })
  it('refuses a condition that looks at something it cannot, or on a bar size that thing does not have', () => {
    expect(codes(scanner([cond('trend_decision', {}, 'STRIKE', '2m')]))).toEqual(['SOURCE_NOT_ALLOWED'])
    expect(codes(scanner([cond('vwap_relation', {}, 'VIX', '5m')]))).toEqual(['SOURCE_NOT_ALLOWED'])
    expect(codes(scanner([cond('ema_cross', {}, 'STRIKE', '1m')]))).toEqual(['FRAME_NOT_AVAILABLE'])
    expect(codes(scanner([cond('ema_cross', {}, 'TSLA', '5m')]))).toEqual(['SOURCE_UNKNOWN'])
    expect(codes(scanner([cond('ema_cross', {}, '', '')]))).toEqual(['SOURCE_UNKNOWN'])
  })
  it('refuses a value outside its bounds, a fast length not below the slow one, and more Heikin-Ashi candles than it looks at', () => {
    expect(checkScanner(scanner([cond('vwap_relation'), cond('rsi_threshold', { level: 140 })]), limits).issues).toEqual([{ path: [1], code: 'PARAM_INVALID', message: 'Level: Must be at most 100.' }])
    expect(codes(scanner([cond('ema_cross', { fast: 21, slow: 21 })]))).toEqual(['FAST_NOT_BELOW_SLOW'])
    expect(codes(scanner([cond('ha_candles', { n: 5, m: 3 })]))).toEqual(['COUNT_ABOVE_WINDOW'])
    expect(codes(scanner([{ type: 'magic_candle', on: 'SPX', frame: '5m', params: {} }]))).toEqual(['RULE_UNSUPPORTED'])
  })
  it('allows nested ANY and NOT groups to the depth in the configuration, and refuses deeper, an empty group and too many conditions', () => {
    expect(checkScanner(scanner([{ op: 'ANY', items: [cond('rsi_threshold'), { op: 'NOT', items: [cond('vwap_relation')] }] }]), limits)).toMatchObject({ valid: true, depth: 3, conditions: 2 })
    expect(codes(scanner([{ op: 'ANY', items: [{ op: 'ANY', items: [{ op: 'ANY', items: [cond('vwap_relation')] }] }] }]))).toEqual(['GROUP_TOO_DEEP'])
    expect(codes(scanner([cond('vwap_relation'), { op: 'ANY', items: [] }]))).toEqual(['EMPTY_GROUP'])
    expect(codes(scanner(Array.from({ length: 13 }, () => cond('vwap_relation'))))).toEqual(['TOO_MANY_CONDITIONS'])
  })
  it('gives the same hash for the same draft and a different one when anything changes', () => {
    const a = checkScanner(scanner([cond('ema_cross')]), limits).draft_hash
    expect(checkScanner(scanner([cond('ema_cross')]), limits).draft_hash).toBe(a)
    expect(checkScanner(scanner([cond('ema_cross', { slow: 34 })]), limits).draft_hash).not.toBe(a)
    expect(checkScanner(scanner([cond('ema_cross', {}, 'SPX', '10m')]), limits).draft_hash).not.toBe(a)
  })
})
describe('saving a draft (REQ-STU-006)', () => {
  const fresh = (): MockEngine => new MockEngine({ scenario: 'DRY_RUN_PIPELINE' })
  it('saves the text being edited and answers with its check, leaving what runs untouched', () => {
    const e = fresh()
    const made = e.command('studio_create', { kind: 'SCANNER', name: 'x' })
    const id = String(made.ok ? made.data?.id : '')
    expect(e.command('studio_save_draft', { id, body: scanner([cond('ema_cross')]) })).toMatchObject({ ok: true, data: { saved: true, check: { valid: true, conditions: 1 } } })
    expect(e.studio.find(id)).toMatchObject({ state: 'DRAFT' })
  })
  it('starts the engine\'s own option strike scanners as one-scanner definitions whose trigger looks at the option strike', () => {
    const e = fresh()
    const body = e.studio.find('spx_oss_call_2m')?.versions[0]?.body ?? {}
    expect(body).toMatchObject({ trade: 'SPX', direction: 'CALL', cooldown_seconds: 60, strike: { price_min: 2.5, price_max: 5 } })
    expect(e.command('studio_validate', { id: 'spx_oss_call_2m' })).toMatchObject({ ok: true, data: { check: { valid: true, looks_at_strike: true, needs: [{ on: 'STRIKE', frame: '2m', bars: 22 }] } } })
  })
  it('edits a running scanner as a draft beside it, so the running version does not change', () => {
    const e = fresh()
    const before = e.studio.find('spx_oss_call_2m')?.versions[0]
    expect(e.command('studio_save_draft', { id: 'spx_oss_call_2m', body: scanner([cond('vwap_relation')]), base_version: 1 }).ok).toBe(true)
    expect(e.studio.find('spx_oss_call_2m')?.versions[0]).toBe(before)
    expect(e.studio.find('spx_oss_call_2m')?.draft?.basedOn).toBe(1)
  })
  it('refuses a draft made on an old version, a body that is not an object, and an unknown definition', () => {
    const e = fresh()
    expect(e.command('studio_save_draft', { id: 'es_5pt_move_call', body: {}, base_version: 9 })).toMatchObject({ ok: false, reason_code: 'STALE_VERSION' })
    expect(e.command('studio_save_draft', { id: 'es_5pt_move_call', body: 'nope' })).toMatchObject({ ok: false, reason_code: 'BODY_REQUIRED' })
    expect(e.command('studio_save_draft', { id: 'nope', body: {} })).toMatchObject({ ok: false, reason_code: 'DEFINITION_NOT_FOUND' })
  })
})
describe('discarding changes (REQ-STU-006)', () => {
  const fresh = (): MockEngine => new MockEngine({ scenario: 'DRY_RUN_PIPELINE' })
  it('throws away the draft beside a running scanner and leaves what runs, its version and its state as they were', () => {
    const e = fresh()
    e.command('studio_save_draft', { id: 'es_5pt_move_call', body: scanner([cond('adx_threshold')]), base_version: 1 })
    expect(e.studio.find('es_5pt_move_call')?.draft).not.toBeNull()
    expect(e.command('studio_discard_draft', { id: 'es_5pt_move_call' })).toMatchObject({ ok: true, data: { discarded: true } })
    const d = e.studio.find('es_5pt_move_call')
    expect(d?.draft).toBeNull()
    expect(d?.versions).toHaveLength(1)
    expect(d?.state).toBe('PAUSED')
  })
  it('says there is nothing to discard when there are no changes, and refuses for one that was never applied, and for one that does not exist', () => {
    const e = fresh()
    expect(e.command('studio_discard_draft', { id: 'es_5pt_move_call' })).toMatchObject({ ok: false, reason_code: 'NO_DRAFT' })
    const made = e.command('studio_create', { kind: 'SCANNER', name: 'x' })
    const id = String(made.ok ? made.data?.id : '')
    expect(e.command('studio_discard_draft', { id })).toMatchObject({ ok: false, reason_code: 'NEVER_APPLIED' })
    expect(e.studio.find(id)?.draft).not.toBeNull()
    expect(e.command('studio_discard_draft', { id: 'nope' })).toMatchObject({ ok: false, reason_code: 'DEFINITION_NOT_FOUND' })
  })
})
