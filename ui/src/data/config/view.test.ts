import { describe, expect, it } from 'vitest'
import type { ConfigField, ConfigSchema } from '@/contract/types'
import { fieldsOf, groupsOf, waitingOf } from './view'
const field = (id: string, section: string, extra: Partial<ConfigField> = {}): ConfigField => ({
  id, entry: id, items: [], section, label: id, help: 'h', level: 'basic', unit: null, factor: '1', type: 'int', min: 1, max: 9, default: 1, choices: [], zone: null, scope: 'global', activation: 'HOT', ui_widget: 'number', ...extra,
})
const schema: ConfigSchema = {
  labels: {},
  fields: [field('md.exec_quote_max_age_ms', 'Instruments'), field('scanner.{scanner}.cooldown_seconds', 'Scanners', { scope: 'scanner' }), field('risk.max_open_positions', 'Risk Rails'), field('backups.keep', 'Updates & Backups'), field('a.b', 'A New Heading')],
}
const values = { 'md.exec_quote_max_age_ms': 500, 'risk.max_open_positions': 5, 'backups.keep': 20, 'a.b': 3 }
describe('the settings the page lists', () => {
  it('lists the fields that the engine holds a value of and no other: a setting of every scanner stands in no section', () => {
    expect(fieldsOf(schema, values, []).map((f) => f.id)).toEqual(['md.exec_quote_max_age_ms', 'risk.max_open_positions', 'backups.keep', 'a.b'])
  })
  it('groups them under Connect, Trading and System, with a heading no one has listed under System', () => {
    const groups = groupsOf(fieldsOf(schema, values, []))
    expect(groups.map((g) => [g.key, g.sections.map((s) => s.key)])).toEqual([
      ['connect', ['connections']],
      ['trading', ['Instruments', 'Risk Rails']],
      ['system', ['alerts', 'Updates & Backups', 'A New Heading', 'sign-in']],
    ])
    expect(groups[1]?.sections.map((s) => s.total)).toEqual([1, 1])
    expect(groups[0]?.sections[0]?.total).toBeNull()
  })
  it('has no manifest section before any value is read, and still the sections that the engine does not hold', () => {
    expect(groupsOf([]).flatMap((g) => g.sections.map((s) => s.key))).toEqual(['connections', 'alerts', 'sign-in'])
  })
})
describe('what waits', () => {
  it('names the setting, the value in force, the value that waits and for what', () => {
    const waiting = [{ field: 'backups.keep', in_force: 20, value: 30, version: 7, waits_for: 'RESTART' as const }, { field: 'risk.max_open_positions', in_force: 5, value: 6, version: 8, waits_for: 'NEXT_FLAT' as const }]
    expect(waitingOf(schema, waiting)).toEqual([
      { id: 'backups.keep', label: 'backups.keep', item_label: null, in_force: '20', value: '30', for: 'a restart', version: 7 },
      { id: 'risk.max_open_positions', label: 'risk.max_open_positions', item_label: null, in_force: '5', value: '6', for: 'no open position', version: 8 },
    ])
  })
})
