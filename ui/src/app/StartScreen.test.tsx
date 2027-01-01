// @vitest-environment jsdom
// What the start screen adds for a Quit that waits, and for Quit where no engine runs (ADR-0044 R12, ADR-0056).
import { act, type ReactNode } from 'react'
import { createRoot } from 'react-dom/client'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { StartScreen } from './StartScreen'
Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })
const ends: (() => void)[] = []
afterEach(() => { ends.splice(0).forEach((end) => { end() }) })
function mount(node: ReactNode) {
  const container = document.body.appendChild(document.createElement('div'))
  const root = createRoot(container)
  ends.push(() => { act(() => { root.unmount() }); container.remove() })
  act(() => { root.render(node) })
  return container
}
const QUIT_WAITS = 'You asked Intellect to quit. It quits as soon as it has finished with your data.'
describe('a Quit that waits for the check of the data', () => {
  it.each([
    ['CHECKING', 'Checking your data'],
    ['UPDATING', 'Updating your data. Do not close Intellect.'],
  ] as const)('is said under the line of %s, in the same status element', (step, line) => {
    const container = mount(<StartScreen check={{ kind: 'waiting', step, quitWaits: true }} />)
    const status = container.querySelectorAll('[role="status"]')
    expect(status).toHaveLength(1)
    expect(status[0]?.innerHTML).toBe(`${line}<br>${QUIT_WAITS}`)
  })
  it('is not said when no Quit was asked', () => {
    const container = mount(<StartScreen check={{ kind: 'waiting', step: 'CHECKING' }} />)
    expect(container.textContent).toBe('Checking your data')
  })
})
describe('Quit where no engine runs', () => {
  const reason = 'The data folder cannot be written.\nFree disk space, then open the app again.'
  it('is a button under the reason of a start that failed, and ends nothing by itself', () => {
    const onQuit = vi.fn()
    const container = mount(<StartScreen check={{ kind: 'failed', reason }} onQuit={onQuit} />)
    const buttons = container.querySelectorAll('button')
    expect(Array.from(buttons, (button) => button.textContent)).toEqual(['Quit Intellect'])
    expect(onQuit).not.toHaveBeenCalled()
    act(() => { buttons[0]?.click() })
    expect(onQuit).toHaveBeenCalledTimes(1)
  })
  it('is not offered where the engine may run, because the page’s own advice names the tray', () => {
    const container = mount(<StartScreen check={{ kind: 'failed', reason, advise: true }} onQuit={vi.fn()} />)
    expect(container.querySelectorAll('button')).toHaveLength(0)
    expect(container.textContent).toContain('Quit Intellect with its icon in the menu bar or system tray')
  })
})
