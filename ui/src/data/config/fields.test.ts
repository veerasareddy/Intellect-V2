import { describe, expect, it } from 'vitest'
import type { ConfigField } from '@/contract/types'
import { fieldOf, itemLabel, problemOf, shown, stored } from './fields'
const base: ConfigField = {
  id: 'risk.max_open_positions', entry: 'risk.max_open_positions', items: [], section: 'Risk Rails', label: 'Most positions open at once', help: 'Help.', level: 'basic',
  unit: 'trades', factor: '1', type: 'int', min: 1, max: 20, default: 5, choices: [], zone: null, scope: 'global', activation: 'HOT', ui_widget: 'number',
}
const pct: ConfigField = { ...base, id: 'shield.rapid.hard_stop_pct', entry: 'shield.{shield}.hard_stop_pct', items: ['rapid'], unit: '%', factor: '100', type: 'pct', min: '0.010000', max: '0.990000', default: '0.200000', ui_widget: 'percent', activation: 'NEXT_TRADE' }
const ms: ConfigField = { ...base, id: 'ladder.rung_interval_ms', unit: 'seconds', factor: '0.001', type: 'ms', min: 100, max: 60000, default: 2000 }
describe('a value as it is read, and as it is sent', () => {
  it('writes a share in percent and sends it back as the share the engine stores', () => {
    expect(shown(pct, '0.200000')).toBe('20')
    expect(stored(pct, '25')).toBe('0.25')
    expect(stored(pct, '12.5')).toBe('0.125')
  })
  it('writes milliseconds as seconds and sends them back whole', () => {
    expect(shown(ms, 2500)).toBe('2.5')
    expect(stored(ms, '2.5')).toBe(2500)
  })
  it('leaves a switch, a choice and a time as they are, and an empty number is no value', () => {
    expect(shown({ ...base, type: 'bool', ui_widget: 'toggle' }, true)).toBe(true)
    expect(shown({ ...base, type: 'time', ui_widget: 'time' }, '17:30')).toBe('17:30')
    expect(shown({ ...base, type: 'money' }, null)).toBe('')
    expect(stored({ ...base, type: 'money' }, ' ')).toBeNull()
    expect(stored({ ...base, type: 'bool', ui_widget: 'toggle' }, false)).toBe(false)
  })
})
describe('what is wrong with a typed value, in words', () => {
  it.each([
    [base, '5', null], [base, '', null], [base, 'x', 'Type a number.'], [base, '2.5', 'Type a whole number.'], [base, '0', 'Must be at least 1 trades.'], [base, '21', 'Must be at most 20 trades.'],
    [pct, '25', null], [pct, '0.5', 'Must be at least 1 %.'], [pct, '100', 'Must be at most 99 %.'], [ms, '2.0005', 'This setting keeps fewer decimal places.'], [ms, '0.05', 'Must be at least 0.1 seconds.'],
  ])('%#', (field, typed, expected) => { expect(problemOf(field, typed)).toBe(expected) })
  it('judges nothing of a switch', () => { expect(problemOf({ ...base, type: 'bool' }, true)).toBeNull() })
})
describe('a setting of the page', () => {
  it('carries the engine’s words, the limits in the unit shown, the default and when a change takes effect', () => {
    const f = fieldOf(pct, '0.600000', undefined)
    expect(f).toMatchObject({ id: 'shield.rapid.hard_stop_pct', template: 'shield.{shield}.hard_stop_pct', item: 'rapid', item_label: 'Rapid', item_kind: 'Shield', kind: 'number', unit: '%', basic: true })
    expect(f).toMatchObject({ value: '60', default: '20', default_text: '20 %', range: '1–99 %', activation_text: 'Next new trade', options: null, waiting: null })
  })
  it('says what waits, and for what', () => {
    const f = fieldOf(base, 5, { field: base.id, in_force: 5, value: 7, version: 44, waits_for: 'RESTART' })
    expect(f.waiting).toEqual({ value: '7', for: 'after a restart' })
  })
  it('turns a choice into a select with the engine’s words, and a switch into a toggle', () => {
    const pick: ConfigField = { ...base, type: 'enum', ui_widget: 'select', choices: [{ value: 'market_sell', label: 'Sell now' }], factor: null, unit: null }
    expect(fieldOf(pick, 'market_sell', undefined)).toMatchObject({ kind: 'select', options: [{ value: 'market_sell', label: 'Sell now' }], unit: '' })
    expect(fieldOf({ ...base, type: 'bool', ui_widget: 'toggle' }, true, undefined).kind).toBe('toggle')
  })
  it('names a broker and an item in words', () => {
    expect([itemLabel('ibkr'), itemLabel('tastytrade'), itemLabel('SPX'), itemLabel('credit_spread')]).toEqual(['IBKR', 'tastytrade', 'SPX', 'Credit spread'])
  })
})
