// A setting of the Config page for the unit tests of this folder; any key can be given anew.
import type { SettingField } from '@/data/config/fields'
export const field = (given: Partial<SettingField> & Pick<SettingField, 'id'>): SettingField => ({
  template: given.id, section: 'Risk Rails', item: null, item_label: null, item_kind: null, label: given.id, help: 'help', kind: 'number', unit: '', basic: true,
  value: '1', default: '1', default_text: '1', range: '', options: null, activation: 'HOT', activation_text: 'At once', waiting: null, ...given,
})
