import { describe, expect, it } from 'vitest'
import type { SettingField } from '@/data/settings'
import { layout, split } from './sections'
const mk = (template: string, item: string | null, basic: boolean, kind: string | null = item === null ? null : 'Instrument'): SettingField => ({ id: item === null ? template : template.replace(/\{\w+\}/, item), template, section: 's', item, item_label: item === null ? null : item.toUpperCase(), item_kind: kind, label: template, row_label: `row ${template}`, help: 'help', kind: 'number', unit: '', basic, value: '1', default: '1', default_text: '1', min: null, max: null, range: '', options: null, activation: 'HOT', activation_text: 'At once', req: '' })
describe('a section laid out for reading', () => {
  it('keeps the settings that stand alone as cards, and puts those that repeat in one table per kind', () => {
    const l = layout([mk('a', null, true), mk('x.{i}.on', 'spx', true), mk('x.{i}.on', 'spy', true), mk('x.{i}.step', 'spx', false), mk('x.{i}.step', 'spy', false), mk('s.{v}.t', 'ibkr', true, 'Broker')])
    expect(l.plain.map((f) => f.template)).toEqual(['a'])
    expect(l.tables.map((t) => t.kind)).toEqual(['Instrument', 'Broker'])
    expect(l.tables[0]?.columns).toEqual([{ item: 'spx', label: 'SPX' }, { item: 'spy', label: 'SPY' }])
    expect(l.tables[0]?.rows.map((r) => r.template)).toEqual(['x.{i}.on', 'x.{i}.step'])
    expect(l.tables[0]?.rows[0]?.cells.get('spy')?.id).toBe('x.spy.on')
  })
  it('names a row without the item, and says it is basic when the setting is', () => {
    const t = layout([mk('x.{i}.on', 'spx', true)]).tables[0]
    expect(t?.rows[0]).toMatchObject({ label: 'row x.{i}.on', basic: true })
  })
  it('leaves a cell empty where an item has no such setting', () => {
    const t = layout([mk('x.{i}.on', 'spx', true), mk('x.{i}.on', 'spy', true), mk('x.{i}.only', 'spx', true)]).tables[0]
    expect(t?.rows.find((r) => r.template === 'x.{i}.only')?.cells.has('spy')).toBe(false)
  })
  it('puts the important rows first and every other row under Advanced, even when none is important', () => {
    const r = split([{ basic: false, id: 'a' }, { basic: true, id: 'b' }])
    expect(r.basic.map((x) => x.id)).toEqual(['b'])
    expect(r.advanced.map((x) => x.id)).toEqual(['a'])
    expect(split([{ basic: false, id: 'a' }])).toEqual({ basic: [], advanced: [{ basic: false, id: 'a' }] })
  })
})
