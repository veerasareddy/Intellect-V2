import { describe, expect, it } from 'vitest'
import { MockEngine } from '../engine'
import { CONFIRM, ONLY_IF } from '../studio/presets'
import { checkScanner } from '../studio/scannerCheck'
import { checkStrategy, type StrategyContext } from '../studio/strategyCheck'
import { strategyStarting } from '../studio/strategyContext'
const limits = { maxDepth: 3, maxConditions: 12, symbols: ['SPX', 'SPY', 'ES', 'NQ', 'QQQ', 'IWM'] }
const ctx: StrategyContext = {
  limits, plans: ['WM235K', 'WM2310K'], zones: ['America/New_York', 'America/Chicago'], shields: { RAPID: 'hard stop 20%', DAY: 'hard stop 60%' }, amount: 5000,
  scanners: [
    { id: 'calls', name: 'Calls scanner', direction: 'CALL', state: 'ACTIVE' }, { id: 'puts', name: 'Puts scanner', direction: 'PUT', state: 'PAUSED' },
    { id: 'old', name: 'Old scanner', direction: 'CALL', state: 'ARCHIVED' }, { id: 'going', name: 'Going scanner', direction: 'CALL', state: 'RETIRING' },
  ],
}
const strategy = (over: Record<string, unknown> = {}): Record<string, unknown> => ({ ...strategyStarting(), scanner_ids: ['calls'], direction: 'CALL', only_if: { CALL: { preset: 'OFF', root: { op: 'ALL', items: [] } } }, ...over })
const codes = (b: Record<string, unknown>): string[] => checkStrategy(b, ctx).issues.map((i) => i.code)
describe('the gate presets (ADR-0022)', () => {
  it('are made only of conditions the catalogue accepts, each looking where its gate may look', () => {
    for (const side of ['CALL', 'PUT'] as const) for (const p of ['STANDARD', 'STRICT'] as const) expect(checkScanner({ trade: 'SPX', direction: side, cooldown_seconds: 60, root: ONLY_IF[side][p] }, { ...limits, allow: ['instrument', 'vix'] }).issues, `${side} ${p}`).toEqual([])
    for (const p of ['STANDARD', 'STRICT'] as const) expect(checkScanner({ trade: 'SPX', direction: 'CALL', cooldown_seconds: 60, strike: { price_min: 2.5, price_max: 5, delta_min: 0.1, delta_max: 0.7 }, root: CONFIRM[p] }, { ...limits, allow: ['strike'] }).issues, p).toEqual([])
  })
  it('mirror each other for calls and puts, the VIX on the side that fits the trade', () => {
    expect(JSON.stringify(ONLY_IF.CALL.STANDARD)).toContain('"relation":"below"')
    expect(JSON.stringify(ONLY_IF.PUT.STANDARD)).toContain('"relation":"above"')
    expect(ONLY_IF.CALL.STANDARD.items).toHaveLength(ONLY_IF.PUT.STANDARD.items.length)
  })
})
describe('checking a strategy draft (REQ-SIG-004, REQ-STU-005)', () => {
  it('accepts a complete strategy and reads it back in plain words, in the order it acts', () => {
    const c = checkStrategy(strategy(), ctx)
    expect(c.issues).toEqual([])
    expect(c.valid).toBe(true)
    const lines = c.reads_as.split('\n')
    expect(lines[0]).toBe('Listens to Calls scanner. Trades calls.')
    expect(lines[1]).toBe('Only during 09:35–15:30 (America/New_York). Waits 15 minutes between entries; at most 1 open at once.')
    expect(c.reads_as).toContain("Confirm on the strike's chart (standard): all of these are true:")
    expect(c.reads_as).toContain('Limit at the bid; cancelled if not filled in 300 seconds.')
    expect(c.reads_as).toContain('Protected by the DAY shield (hard stop 60%); profit target 25%.')
    expect(c.reads_as).toContain('Sized by the configured amount, $5,000 (Config → Manual ticket capital).')
  })
  it('needs at least one scanner, and refuses one that does not exist, is retired, or buys the other side', () => {
    expect(codes(strategy({ scanner_ids: [] }))).toContain('NO_SCANNERS')
    expect(codes(strategy({ scanner_ids: ['nope'] }))).toContain('SCANNER_UNKNOWN')
    expect(codes(strategy({ scanner_ids: ['old'] }))).toContain('SCANNER_RETIRED')
    expect(codes(strategy({ scanner_ids: ['going'] }))).toContain('SCANNER_RETIRED')
    expect(codes(strategy({ scanner_ids: ['puts'] }))).toContain('SCANNER_OTHER_SIDE')
    expect(codes(strategy({ scanner_ids: ['calls', 'puts'], direction: 'BOTH', only_if: { CALL: { preset: 'OFF', root: { op: 'ALL', items: [] } }, PUT: { preset: 'OFF', root: { op: 'ALL', items: [] } } } }))).toEqual([])
  })
  it('sizes by the configured amount when no wealth plan is named, and by the plan when one is, and refuses a plan that does not exist', () => {
    expect(codes(strategy({ size: { wealth_plan: null } }))).toEqual([])
    expect(codes(strategy({ size: {} }))).toEqual([])
    expect(codes(strategy({ size: { wealth_plan: 'WM2310K' } }))).toEqual([])
    expect(codes(strategy({ size: { wealth_plan: 'WM1' } }))).toEqual(['WEALTH_PLAN_UNKNOWN'])
    expect(checkStrategy(strategy({ size: { wealth_plan: 'WM2310K' } }), ctx).reads_as).toContain('Sized by the wealth plan WM2310K.')
  })
  it('asks for calls, puts or both', () => { expect(codes(strategy({ direction: undefined }))).toContain('DIRECTION_REQUIRED') })
  it('checks the trade windows: each a time to a later time, none overlapping, in a zone the engine knows', () => {
    expect(codes(strategy({ windows: [] }))).toContain('WINDOWS_COUNT')
    expect(codes(strategy({ windows: [{ from: '11:30', to: '09:35' }] }))).toContain('WINDOW_INVALID')
    expect(codes(strategy({ windows: [{ from: '9:35', to: '11:30' }] }))).toContain('WINDOW_INVALID')
    expect(codes(strategy({ windows: [{ from: '09:35', to: '11:30' }, { from: '11:00', to: '15:30' }] }))).toContain('WINDOWS_OVERLAP')
    expect(codes(strategy({ windows: [{ from: '09:35', to: '11:30' }, { from: '13:30', to: '15:30' }] }))).toEqual([])
    expect(codes(strategy({ time_zone: 'ET' }))).toContain('TIME_ZONE_UNKNOWN')
  })
  it('bounds the cooldown, the open trades, how it buys, the shield, the target and the plan', () => {
    expect(codes(strategy({ cooldown_minutes: 300, max_concurrent: 0 }))).toEqual(['COOLDOWN_INVALID', 'MAX_CONCURRENT_INVALID'])
    expect(codes(strategy({ buy: { target_delta: 0.9, price_basis: 'MARKET', discount_pct: 0.5, timeout_s: 5 } }))).toEqual(['DELTA_INVALID', 'PRICE_BASIS_INVALID', 'DISCOUNT_INVALID', 'TIMEOUT_INVALID'])
    expect(codes(strategy({ protect: { shield: 'NIGHT', target_pct: 0 }, size: { wealth_plan: 'WM1' } }))).toEqual(['SHIELD_INVALID', 'TARGET_INVALID', 'WEALTH_PLAN_UNKNOWN'])
  })
  it('lets the market gate look at instruments and the VIX only, and the confirm gate at the strike only', () => {
    const strikeCond = { type: 'moxy_zero', on: 'STRIKE', frame: '2m', params: { relation: 'above' } }
    const spyCond = { type: 'price_vs_ema', on: 'SPY', frame: '5m', params: { length: 21, relation: 'above' } }
    const only = (items: unknown[]) => ({ CALL: { preset: 'CUSTOM', root: { op: 'ALL', items } } })
    expect(codes(strategy({ only_if: only([strikeCond]) }))).toEqual(['SOURCE_NOT_ALLOWED'])
    expect(codes(strategy({ only_if: only([spyCond]) }))).toEqual([])
    expect(codes(strategy({ confirm: { ...(strategy().confirm as object), preset: 'CUSTOM', root: { op: 'ALL', items: [spyCond] } } }))).toEqual(['SOURCE_NOT_ALLOWED'])
  })
  it('tells a gate that is on but empty, and refuses a preset name that its conditions no longer match', () => {
    const only = (preset: string, items: unknown[]) => ({ CALL: { preset, root: { op: 'ALL', items } } })
    expect(codes(strategy({ only_if: only('CUSTOM', []) }))).toEqual(['GATE_EMPTY'])
    expect(codes(strategy({ only_if: only('STANDARD', ONLY_IF.CALL.STANDARD.items.slice(1)) }))).toEqual(['PRESET_EDITED'])
    expect(codes(strategy({ only_if: { CALL: { preset: 'STANDARD', root: ONLY_IF.CALL.STANDARD } } }))).toEqual([])
    expect(codes(strategy({ confirm: { ...(strategy().confirm as object), preset: 'OFF' } }))).toEqual([])
  })
  it('only checks the gates of the sides it trades', () => {
    expect(codes(strategy({ only_if: {} }))).toContain('GATE_PRESET_INVALID')
    expect(codes(strategy({ direction: 'CALL', only_if: { CALL: { preset: 'OFF', root: { op: 'ALL', items: [] } }, PUT: { preset: 'STANDARD', root: { op: 'ALL', items: [] } } } }))).toEqual([])
  })
  it('bounds the data VOG must have before it speaks', () => {
    const base = strategy().confirm as object
    expect(codes(strategy({ confirm: { ...base, min_bars: 10, max_last_bar_age_min: 0, fresh_bars: 99, no_go_cooldown_s: 1, bypass_when_short: 'yes' } }))).toEqual(['CONFIRM_MIN_BARS', 'CONFIRM_BAR_AGE', 'CONFIRM_FRESH_BARS', 'CONFIRM_NO_GO_WAIT', 'CONFIRM_BYPASS'])
  })
  it('names the section each problem belongs to, so the screen can put it beside the field', () => {
    const bad = checkStrategy(strategy({ scanner_ids: [], buy: { target_delta: 0.9, price_basis: 'BID', discount_pct: 0, timeout_s: 300 } }), ctx).issues
    expect(bad.map((i) => i.section)).toEqual(['scanners', 'buy'])
  })
})
describe('the engine\'s own strategies (REQ-STU-017)', () => {
  const e = new MockEngine({ scenario: 'DRY_RUN_PIPELINE' })
  it('start as valid definitions built from the lane settings they stand for', () => {
    for (const id of ['spx_oss_2m', 'es_5pt_scalper']) expect(e.command('studio_validate', { id }), id).toMatchObject({ ok: true, data: { check: { valid: true, issues: [] } } })
    expect(e.studio.find('spx_oss_2m')?.versions[0]?.body).toMatchObject({ scanner_ids: ['spx_oss_call_2m', 'spx_oss_put_2m'], direction: 'BOTH', protect: { shield: 'DAY', target_pct: 0.25 }, confirm: { preset: 'STANDARD', min_bars: 200 }, buy: { price_basis: 'BID', timeout_s: 300 } })
  })
  it('save as a draft and answer with the strategy check', () => {
    const made = e.command('studio_create', { kind: 'STRATEGY', name: 'Mine' })
    const id = String(made.ok ? made.data?.id : '')
    expect(e.command('studio_save_draft', { id, body: strategy() })).toMatchObject({ ok: true, data: { saved: true, check: { valid: false } } })
  })
})
