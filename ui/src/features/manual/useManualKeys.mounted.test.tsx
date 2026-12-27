// @vitest-environment jsdom
// A key does what its button may, and no more (T-UI-058): the keys that ask, under a command lock.
import { act } from 'react'
import { createRoot } from 'react-dom/client'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { LocksContext } from '@/shared/locks'
import { useManualKeys } from './useManualKeys'

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })

const ends: (() => void)[] = []
afterEach(() => { ends.splice(0).forEach((end) => { end() }) })

/** The questions the three keys ask: exit the selected row, cancel all, close all. */
function pressed(command: string | null): string[] {
  const asked: string[] = []
  const deps = {
    selectedRow: { trade_id: 'tr_1' }, legend: false, onLegend: vi.fn(), onInstrument: vi.fn(),
    session: { flow: {} }, data: { instruments: [] }, onAsk: (a: { kind: string }) => { asked.push(a.kind) },
  } as unknown as Parameters<typeof useManualKeys>[0]
  function Keys() {
    useManualKeys(deps)
    return null
  }
  const root = createRoot(document.body.appendChild(document.createElement('div')))
  ends.push(() => { act(() => { root.unmount() }) })
  act(() => { root.render(<LocksContext.Provider value={{ reducing: command, opening: () => command, holds: [] }}><Keys /></LocksContext.Provider>) })
  for (const [key, shiftKey] of [['x', false], ['X', true], ['F', true]] as const) {
    act(() => { window.dispatchEvent(new KeyboardEvent('keydown', { key, shiftKey, bubbles: true })) })
  }
  return asked
}

describe('the keys of Manual under a lock', () => {
  it('ask where the buttons may be pressed', () => {
    expect(pressed(null)).toEqual(['exit', 'cancel-all', 'flatten-all'])
  })

  it('ask nothing where the buttons are off', () => {
    expect(pressed('The engine link is lost.')).toEqual([])
  })
})
