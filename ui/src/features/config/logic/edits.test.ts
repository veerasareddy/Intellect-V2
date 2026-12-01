import { describe, expect, it } from 'vitest'
import { atDefault, countBySection, currentOf, isEdited, sameValue, setEdit } from './edits'
const f = { id: 'risk.max_open_positions', section: 'risk_rails', value: '5', default: '5' }
describe('unsaved edits', () => {
  it('keeps what was typed, shows it in place of the saved value, and drops it when it is the saved value again', () => {
    const typed = setEdit({}, f, '8')
    expect(typed).toEqual({ 'risk.max_open_positions': '8' })
    expect(currentOf(f, typed)).toBe('8')
    expect(isEdited(typed, f.id)).toBe(true)
    expect(setEdit(typed, f, '5')).toEqual({})
    expect(currentOf(f, {})).toBe('5')
  })
  it('does not mix up a typed 5 with a saved 5, or a yes with the word', () => {
    expect(sameValue('5', 5 as unknown as string)).toBe(true)
    expect(sameValue(true, 'true')).toBe(true)
    expect(sameValue(false, true)).toBe(false)
  })
  it('counts the edits of each section', () => {
    const fields = [f, { id: 'a', section: 'alerts' }, { id: 'b', section: 'alerts' }]
    expect(countBySection({ a: '1', b: '2', 'risk.max_open_positions': '9' }, fields)).toEqual({ alerts: 2, risk_rails: 1 })
    expect(countBySection({}, fields)).toEqual({})
  })
  it('says whether a setting stands at its default, counting what was typed', () => {
    expect(atDefault(f, {})).toBe(true)
    expect(atDefault(f, { [f.id]: '9' })).toBe(false)
    expect(atDefault({ ...f, value: '9' }, { [f.id]: '5' })).toBe(true)
  })
})
