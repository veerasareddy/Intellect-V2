import { describe, expect, it } from 'vitest'
import type { StrategyBody, StrategyPart } from '@/data/studio'
import { addWindow, choosePreset, editConditions, removeWindow, setDirection, setWindow, sidesOf, stripSpan, toggleScanner } from './strategy'
const group = (n: number) => ({ op: 'ALL' as const, items: Array.from({ length: n }, () => ({ type: 'price_level', on: 'SPY', frame: '5m', params: { relation: 'above', level: 1 } })) })
const presets = { only_if: { CALL: { STANDARD: group(2), STRICT: group(4) }, PUT: { STANDARD: group(2), STRICT: group(4) } }, confirm: { STANDARD: group(5), STRICT: group(7) } } as unknown as StrategyPart['presets']
const base: StrategyBody = {
  scanner_ids: [], windows: [{ from: '09:35', to: '11:30' }], time_zone: 'America/New_York', cooldown_minutes: 15, max_concurrent: 1, only_if: {},
  confirm: { preset: 'STANDARD', root: group(5), min_bars: 200, max_last_bar_age_min: 10, fresh_bars: 8, no_go_cooldown_s: 300, bypass_when_short: false },
  buy: { target_delta: 0.3, price_basis: 'BID', discount_pct: 0, timeout_s: 300 }, protect: { shield: 'DAY', target_pct: 0.25 }, size: { wealth_plan: 'WM235K' },
}
describe('choosing the sides a strategy trades', () => {
  it('knows the sides of each choice, and none before one is made', () => {
    expect(sidesOf('CALL')).toEqual(['CALL']); expect(sidesOf('PUT')).toEqual(['PUT']); expect(sidesOf('BOTH')).toEqual(['CALL', 'PUT']); expect(sidesOf(undefined)).toEqual([])
  })
  it('gives each new side a market gate that is off, and keeps a side that was already set up', () => {
    const calls = setDirection(base, 'CALL')
    expect(calls.only_if).toEqual({ CALL: { preset: 'OFF', root: { op: 'ALL', items: [] } } })
    const set = choosePreset(calls, 'CALL', 'STRICT', presets)
    const both = setDirection(set, 'BOTH')
    expect(both.only_if.CALL?.preset).toBe('STRICT')
    expect(both.only_if.PUT?.preset).toBe('OFF')
    expect(setDirection(both, 'PUT').only_if).toEqual({ PUT: both.only_if.PUT })
  })
})
describe('listening to scanners', () => {
  it('adds and removes one, keeping the order they were chosen in', () => {
    const a = toggleScanner(toggleScanner(toggleScanner(base, 'b'), 'a'), 'c')
    expect(a.scanner_ids).toEqual(['b', 'a', 'c'])
    expect(toggleScanner(a, 'a').scanner_ids).toEqual(['b', 'c'])
  })
})
describe('the gates', () => {
  it('fills a gate with the conditions of the preset, and empties it for Off', () => {
    const calls = setDirection(base, 'CALL')
    expect(choosePreset(calls, 'CALL', 'STANDARD', presets).only_if.CALL).toEqual({ preset: 'STANDARD', root: group(2) })
    expect(choosePreset(choosePreset(calls, 'CALL', 'STRICT', presets), 'CALL', 'OFF', presets).only_if.CALL).toEqual({ preset: 'OFF', root: { op: 'ALL', items: [] } })
    expect(choosePreset(base, 'CONFIRM', 'STRICT', presets).confirm).toMatchObject({ preset: 'STRICT', min_bars: 200 })
  })
  it('keeps the conditions when it becomes Custom, and becomes Custom when a condition is edited', () => {
    const strict = choosePreset(setDirection(base, 'CALL'), 'CALL', 'STRICT', presets)
    expect(choosePreset(strict, 'CALL', 'CUSTOM', presets).only_if.CALL).toEqual({ preset: 'CUSTOM', root: group(4) })
    const edited = editConditions(strict, 'CALL', group(3))
    expect(edited.only_if.CALL?.preset).toBe('CUSTOM')
    expect(editConditions(base, 'CONFIRM', group(1)).confirm).toMatchObject({ preset: 'CUSTOM', no_go_cooldown_s: 300 })
  })
})
describe('the trade windows', () => {
  it('starts a new window where the last ends, an hour long, and never runs past the end of the day', () => {
    expect(addWindow(base).windows).toEqual([{ from: '09:35', to: '11:30' }, { from: '11:30', to: '12:30' }])
    expect(addWindow({ ...base, windows: [{ from: '20:00', to: '23:30' }] }).windows[1]).toEqual({ from: '23:30', to: '23:59' })
    expect(addWindow({ ...base, windows: [] }).windows).toEqual([{ from: '00:00', to: '01:00' }])
  })
  it('changes and removes one window by its place', () => {
    const two = addWindow(base)
    expect(setWindow(two, 1, { from: '13:30', to: '15:30' }).windows[1]).toEqual({ from: '13:30', to: '15:30' })
    expect(removeWindow(two, 0).windows).toEqual([{ from: '11:30', to: '12:30' }])
  })
  it('places a window on the strip from 09:00 to 16:30, clipped, and nothing for a window that is not a span or is off it', () => {
    expect(stripSpan({ from: '09:00', to: '16:30' })).toEqual({ left: 0, width: 100 })
    expect(stripSpan({ from: '09:35', to: '15:30' })?.left).toBeCloseTo(7.78, 1)
    expect(stripSpan({ from: '08:00', to: '09:30' })).toEqual({ left: 0, width: (30 / 450) * 100 })
    expect(stripSpan({ from: '11:00', to: '10:00' })).toBeNull()
    expect(stripSpan({ from: '17:00', to: '18:00' })).toBeNull()
    expect(stripSpan({ from: 'nine', to: '10:00' })).toBeNull()
  })
})
