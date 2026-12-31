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

interface Asked { readonly command?: string | null; readonly side?: 'LONG' | 'SHORT'; readonly waiting?: readonly string[] }

/** The questions the three keys ask: exit the selected row, cancel all, close all. */
function pressed({ command = null, side = 'LONG', waiting = [] }: Asked = {}): string[] {
  const asked: string[] = []
  const deps = {
    selectedRow: { trade_id: 'tr_1', side }, legend: false, onLegend: vi.fn(), onInstrument: vi.fn(),
    session: { flow: {} }, symbol: 'SPX', pending: (subject: string) => waiting.includes(subject), onAsk: (a: { kind: string }) => { asked.push(a.kind) },
  } as unknown as Parameters<typeof useManualKeys>[0]
  function Keys() {
    useManualKeys(deps)
    return null
  }
  const root = createRoot(document.body.appendChild(document.createElement('div')))
  ends.push(() => { act(() => { root.unmount() }) })
  act(() => { root.render(<LocksContext.Provider value={{ reducing: command, opening: () => command }}><Keys /></LocksContext.Provider>) })
  for (const [key, shiftKey] of [['x', false], ['X', true], ['F', true]] as const) {
    act(() => { window.dispatchEvent(new KeyboardEvent('keydown', { key, shiftKey, bubbles: true })) })
  }
  return asked
}

describe('the keys of Manual that sell or cancel', () => {
  it('ask where the buttons may be pressed', () => {
    expect(pressed()).toEqual(['sell', 'cancel-all', 'sell-all'])
  })

  it('ask nothing where the buttons are off', () => {
    expect(pressed({ command: 'The engine link is lost.' })).toEqual([])
  })

  it('ask nothing about a subject whose answer is waited for', () => {
    expect(pressed({ waiting: ['tr_1', 'sell-all'] })).toEqual(['cancel-all'])
  })

  it('never offer to sell a short position', () => {
    expect(pressed({ side: 'SHORT' })).toEqual(['cancel-all', 'sell-all'])
  })
})
