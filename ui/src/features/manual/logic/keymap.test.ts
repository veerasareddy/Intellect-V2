import { describe, expect, it } from 'vitest'
import { hotActionFor, LEGEND, type KeyPress } from './keymap'
const press = (key: string, over: Partial<KeyPress> = {}): KeyPress => ({ key, shiftKey: false, ctrlKey: false, metaKey: false, altKey: false, ...over })
describe('manual keys (REQ-UI-021)', () => {
  it('maps 1 to 5 to the five delta presets', () => {
    expect(['1', '2', '3', '4', '5'].map((k) => hotActionFor(press(k)))).toEqual([0, 1, 2, 3, 4].map((index) => ({ kind: 'delta', index })))
    expect(hotActionFor(press('6'))).toBeNull()
    expect(hotActionFor(press('0'))).toBeNull()
  })
  it('maps C and P to the right, in either case', () => {
    expect(hotActionFor(press('c'))).toEqual({ kind: 'right', right: 'C' })
    expect(hotActionFor(press('P'))).toEqual({ kind: 'right', right: 'P' })
  })
  it('maps the arrows to strike and instrument steps', () => {
    expect(hotActionFor(press('ArrowUp'))).toEqual({ kind: 'strike', step: -1 })
    expect(hotActionFor(press('ArrowDown'))).toEqual({ kind: 'strike', step: 1 })
    expect(hotActionFor(press('ArrowLeft'))).toEqual({ kind: 'instrument', step: -1 })
    expect(hotActionFor(press('ArrowRight'))).toEqual({ kind: 'instrument', step: 1 })
  })
  it('maps B, Enter and Esc to arm, send and disarm', () => {
    expect([hotActionFor(press('b')), hotActionFor(press('Enter')), hotActionFor(press('Escape'))].map((a) => a?.kind)).toEqual(['arm', 'send', 'escape'])
  })
  it('tells X from Shift+X and F only with Shift: a plain F does nothing', () => {
    expect(hotActionFor(press('x'))).toEqual({ kind: 'exit' })
    expect(hotActionFor(press('X', { shiftKey: true }))).toEqual({ kind: 'cancelAll' })
    expect(hotActionFor(press('F', { shiftKey: true }))).toEqual({ kind: 'flattenAll' })
    expect(hotActionFor(press('f'))).toBeNull()
  })
  it('opens the legend with ? (which needs Shift on most keyboards)', () => {
    expect(hotActionFor(press('?'))).toEqual({ kind: 'legend' })
    expect(hotActionFor(press('?', { shiftKey: true }))).toEqual({ kind: 'legend' })
  })
  it('lets browser and system shortcuts through: nothing happens with Ctrl, Alt or Cmd held', () => {
    for (const mod of ['ctrlKey', 'metaKey', 'altKey'] as const) for (const key of ['c', 'p', 'b', 'x', '1', 'Enter']) expect(hotActionFor(press(key, { [mod]: true }))).toBeNull()
  })
  it('does nothing for a key it does not know, and the legend lists every action', () => {
    expect(hotActionFor(press('q'))).toBeNull()
    expect(LEGEND.length).toBe(11)
  })
})
