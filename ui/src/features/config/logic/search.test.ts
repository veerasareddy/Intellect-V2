import { describe, expect, it } from 'vitest'
import { search } from './search'
import { field } from './testField'
const mk = (id: string, label: string, help: string, section = 'risk_rails', item: string | null = null) => field({ id, section, item, item_label: item, label, help })
const fields = [mk('risk.max_open_positions', 'Most positions open at once', 'New entries are refused when this many are open.'), mk('shield.rapid.hard_stop_pct', 'RAPID hard stop', 'Sell at once if the position loses this much.', 'shields', 'RAPID'), mk('alerts.global.enabled', 'Send alerts', 'Turn outside alerts on or off.', 'alerts')]
const label = (k: string): string => ({ risk_rails: 'Risk rails', shields: 'Shields & exits', alerts: 'Alerts' }[k] ?? k)
describe('searching the settings', () => {
  it('matches every word typed against the name, the explanation, the id, the item and the section', () => {
    expect(search(fields, 'positions open', label).map((f) => f.id)).toEqual(['risk.max_open_positions'])
    expect(search(fields, 'rapid stop', label).map((f) => f.id)).toEqual(['shield.rapid.hard_stop_pct'])
    expect(search(fields, 'SHIELDS', label).map((f) => f.id)).toEqual(['shield.rapid.hard_stop_pct'])
    expect(search(fields, 'max_open', label)).toHaveLength(1)
  })
  it('finds nothing for an empty search or a word that is nowhere', () => {
    expect(search(fields, '', label)).toEqual([])
    expect(search(fields, '   ', label)).toEqual([])
    expect(search(fields, 'zebra', label)).toEqual([])
  })
})
