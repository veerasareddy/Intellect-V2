// @vitest-environment jsdom
// LOAD and LEAVE that the engine asks to have confirmed (19 §4, M1-51). TEST MESSAGES.
import { act } from 'react'
import { createRoot } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { Accepted, StopList } from '@/contract/types'
import type { Answer } from '@/data/bridge'
import { LockedBanner } from './LockedBanner'
import { accepted, button, buttons, fake, LOADED, mount, press, say, type } from './testKit'

beforeEach(() => { vi.useFakeTimers() })
afterEach(() => { vi.useRealTimers() })

const PLAYED = 'This is a played day: everything here is simulated, and nothing at your broker is meant.'
const pass = (ms: number) => act(async () => { await vi.advanceTimersByTimeAsync(ms) })
/** The way on, pressed once the list has been on screen for a second. */
async function goOn(view: ParentNode, name = 'Close Intellect and leave the day'): Promise<void> {
  await pass(1_000)
  await press(view, name)
}

const list = (token: string): StopList => ({ token, in_session_window: true, state_known: true, positions: [], orders: [], venues_not_ready: [], halt: null, fees_not_final: 0 })
const asked = (token: string): Answer<Accepted> => ({ kind: 'refused', refusal: { reason_code: 'STOP_NEEDS_CONFIRMATION', message: `check the list ${token}`, evidence: { ...list(token) } } })
const CHANGED = 'Something has changed since you saw this list.'
const question = (view: ParentNode) => view.querySelector<HTMLDialogElement>('dialog[data-stop]')
const RESTART = 'Intellect is closing and starting again.'

async function loaded(engine: ReturnType<typeof fake>) {
  const view = await mount(engine, null)
  await say(engine, { loaded: LOADED })
  return view
}

describe('a LEAVE that the engine asks about', () => {
  it('shows the list, and sends nothing more until the owner goes on', async () => {
    const engine = fake()
    engine.leave.mockResolvedValueOnce(asked('st_1'))
    const view = await loaded(engine)
    expect(question(view)).toBeNull()
    await press(view, 'Leave')
    expect(question(view)?.textContent).toContain('Before you leave the day: check what is open')
    expect(question(view)?.textContent).toContain(PLAYED)
    expect(question(view)?.textContent).not.toContain('check the list st_1')
    expect(question(view)?.textContent).not.toContain(CHANGED)
    expect(view.textContent).not.toContain(RESTART)
    expect(engine.leave.mock.calls).toEqual([[null]])
    await goOn(view)
    expect(engine.leave.mock.calls).toEqual([[null], ['st_1']])
    expect(question(view)).toBeNull()
    expect(view.textContent).toContain(RESTART)
  })

  it('changes nothing on the other way, and a new press asks anew without the old token', async () => {
    const engine = fake()
    engine.leave.mockResolvedValueOnce(asked('st_1')).mockResolvedValueOnce(asked('st_2'))
    const view = await loaded(engine)
    await press(view, 'Leave')
    await press(view, 'Do not close')
    expect(question(view)).toBeNull()
    expect(document.activeElement).toBe(button(view, 'Leave'))
    expect(button(view, 'Leave').disabled).toBe(false)
    expect(engine.leave).toHaveBeenCalledTimes(1)
    await press(view, 'Leave')
    expect(engine.leave.mock.calls).toEqual([[null], [null]])
    expect(question(view)?.textContent).not.toContain(CHANGED)
  })

  it('shows a new list anew, says that something changed, and sends nothing by itself', async () => {
    const engine = fake()
    engine.leave.mockResolvedValueOnce(asked('st_1')).mockResolvedValueOnce(asked('st_2'))
    const view = await loaded(engine)
    await press(view, 'Leave')
    await goOn(view)
    expect(question(view)?.textContent).toContain(CHANGED)
    expect(engine.leave.mock.calls).toEqual([[null], ['st_1']])
    await goOn(view)
    expect(engine.leave.mock.calls).toEqual([[null], ['st_1'], ['st_2']])
  })

  it('sends once while the answer is on its way, and takes no other way meanwhile', async () => {
    const engine = fake()
    let answer: (value: Answer<Accepted>) => void = () => undefined
    engine.leave.mockResolvedValueOnce(asked('st_1')).mockImplementationOnce(() => new Promise((go) => { answer = go }))
    const view = await loaded(engine)
    await press(view, 'Leave')
    await pass(1_000)
    const go = button(view, 'Close Intellect and leave the day')
    await act(async () => { go.click(); go.click(); await Promise.resolve() })
    expect(engine.leave).toHaveBeenCalledTimes(2)
    expect([go.disabled, button(view, 'Do not close').disabled]).toEqual([true, true])
    await act(async () => { answer(accepted); await Promise.resolve() })
    expect(question(view)).toBeNull()
  })

  it('keeps the question under Escape while the answer is on its way', async () => {
    const engine = fake()
    engine.leave.mockResolvedValueOnce(asked('st_1')).mockImplementationOnce(() => new Promise(() => undefined))
    const view = await loaded(engine)
    await press(view, 'Leave')
    await goOn(view)
    await act(async () => { question(view)?.dispatchEvent(new Event('cancel', { cancelable: true })); await Promise.resolve() })
    expect(question(view)).not.toBeNull()
  })

  it('gives the screen back after half a minute without an answer, so that the words are seen', async () => {
    const engine = fake()
    engine.leave.mockResolvedValueOnce(asked('st_1')).mockImplementationOnce(() => new Promise(() => undefined))
    const view = await loaded(engine)
    await press(view, 'Leave')
    await goOn(view)
    await act(async () => { await vi.advanceTimersByTimeAsync(30_000) })
    expect(question(view)).toBeNull()
    expect(view.textContent).toContain('Nothing has happened for half a minute.')
  })

  it.each([100, 300, 700])('takes a second press %d ms after a new list as no answer', async (after) => {
    const engine = fake()
    engine.leave.mockResolvedValueOnce(asked('st_1')).mockResolvedValueOnce(asked('st_2')).mockResolvedValueOnce(asked('st_3'))
    const view = await loaded(engine)
    await press(view, 'Leave')
    await press(view, 'Close Intellect and leave the day') // at once: the first list too is read first
    expect(engine.leave.mock.calls).toEqual([[null]])
    await goOn(view)
    await pass(after)
    await press(view, 'Close Intellect and leave the day')
    expect(engine.leave.mock.calls).toEqual([[null], ['st_1']])
    expect(button(view, 'Close Intellect and leave the day').getAttribute('aria-disabled')).toBe('true')
    expect(document.activeElement).toBe(button(view, 'Do not close'))
    await pass(1_000 - after)
    expect(button(view, 'Close Intellect and leave the day').hasAttribute('aria-disabled')).toBe(false)
    await press(view, 'Close Intellect and leave the day')
    expect(engine.leave.mock.calls).toEqual([[null], ['st_1'], ['st_2']])
  })

  it('keeps the engine’s words where something on the list is not simulated', async () => {
    const engine = fake()
    const real = { position: 'p', side: 'LONG' as const, qty: '1', simulated: false, protection: 'NONE' as const }
    engine.leave.mockResolvedValueOnce({ kind: 'refused', refusal: { reason_code: 'STOP_NEEDS_CONFIRMATION', message: 'check the broker', evidence: { ...list('st_1'), positions: [real] } } })
    const view = await loaded(engine)
    await press(view, 'Leave')
    expect(question(view)?.textContent).toContain('check the broker')
    expect(question(view)?.textContent).not.toContain('played day')
  })

  it('closes on another refusal and shows the engine’s words', async () => {
    const engine = fake()
    engine.leave.mockResolvedValueOnce(asked('st_1')).mockResolvedValueOnce({ kind: 'refused', refusal: { reason_code: 'X', message: 'not now', evidence: {} } })
    const view = await loaded(engine)
    await press(view, 'Leave')
    await goOn(view)
    expect(question(view)).toBeNull()
    expect(view.textContent).toContain('not now')
    expect(button(view, 'Leave').disabled).toBe(false)
  })

  it('offers no way on where it cannot read the list', async () => {
    const engine = fake()
    engine.leave.mockResolvedValueOnce({ kind: 'refused', refusal: { reason_code: 'STOP_NEEDS_CONFIRMATION', message: 'check', evidence: {} } })
    const view = await loaded(engine)
    await press(view, 'Leave')
    expect(question(view)?.textContent).toContain('cannot read the list')
    expect(buttons(view, 'Close Intellect and leave the day')).toHaveLength(0)
  })

  it('counts no half minute while the owner reads the list, and counts it anew after they go on', async () => {
    const engine = fake()
    engine.leave.mockResolvedValueOnce(asked('st_1')).mockImplementationOnce(() => new Promise(() => undefined))
    const view = await loaded(engine)
    await press(view, 'Leave')
    await act(async () => { await vi.advanceTimersByTimeAsync(120_000) })
    expect(view.textContent).not.toContain('Nothing has happened')
    await goOn(view)
    await act(async () => { await vi.advanceTimersByTimeAsync(30_000) })
    expect(view.textContent).toContain('Nothing has happened for half a minute.')
  })
})

describe('a LOAD that the engine asks about', () => {
  it('sends the same command again with the token', async () => {
    const engine = fake()
    engine.load.mockResolvedValueOnce(asked('st_1'))
    const view = await mount(engine)
    await say(engine, { loaded: null })
    await type(view, 'start-capital', '25000')
    await press(view, 'Load the day')
    expect(question(view)?.textContent).toContain('Before the day is loaded: check what is open')
    expect(question(view)?.textContent).toContain('check the list st_1')
    expect(question(view)?.textContent).not.toContain('played day')
    await goOn(view, 'Close Intellect and load the day')
    expect(engine.load.mock.calls).toEqual([['sample-day', '25000', 'SHIPPED', null], ['sample-day', '25000', 'SHIPPED', 'st_1']])
    expect(view.textContent).toContain(RESTART)
  })

  it('gives the focus back to the button that asked', async () => {
    const engine = fake()
    engine.load.mockResolvedValueOnce(asked('st_1'))
    const view = await mount(engine)
    await say(engine, { loaded: null })
    await type(view, 'start-capital', '25000')
    await press(view, 'Load the day')
    expect(document.activeElement).not.toBe(button(view, 'Load the day'))
    await press(view, 'Do not close')
    expect(document.activeElement).toBe(button(view, 'Load the day'))
  })
})

describe('at the sign-in card', () => {
  it('asks in the same way, without a password', async () => {
    const owner = { status: () => Promise.resolve({ kind: 'answer' as const, data: { data_state: 'READY' as const, session: { session: 'sample-day', kind: 'SYNTHETIC' as const } } }) }
    const leave = vi.fn(() => Promise.resolve(accepted)).mockResolvedValueOnce(asked('st_1'))
    HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.setAttribute('open', '') }
    HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.removeAttribute('open') }
    const view = document.body.appendChild(document.createElement('div'))
    const root = createRoot(view)
    await act(async () => { root.render(<LockedBanner owner={owner} player={{ leave }} />); await Promise.resolve() })
    await press(view, 'Leave')
    expect(question(view)?.textContent).toContain(PLAYED)
    await goOn(view)
    expect(leave.mock.calls).toEqual([[null], ['st_1']])
    expect(view.textContent).toContain(RESTART)
    act(() => { root.unmount() })
    view.remove()
  })
})
