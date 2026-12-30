// @vitest-environment jsdom
// A Quit that the shell asks for, the password that comes first on a locked app, and the owner's answer to a
// stop that goes on too long (T-API-008, T-FSM-319, scenario 99 from the page's side). TEST MESSAGES.
import { act } from 'react'
import { createRoot } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { Accepted, StopList } from '@/contract/types'
import type { Answer } from '@/data/bridge'
import type { ControlEngine, Planned } from '@/data/controls'
import { LockedQuit } from './LockedQuit'
import { useShellQuit } from './shellQuit'
import { StopAnswer } from './StopAnswer'
Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })
HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.setAttribute('open', '') }
HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.removeAttribute('open') }
const ends: (() => void)[] = []
beforeEach(() => { vi.useFakeTimers() })
afterEach(() => {
  ends.splice(0).forEach((end) => { end() })
  Reflect.deleteProperty(window, '__intellectQuit')
  vi.useRealTimers()
})
const accepted: Answer<Accepted> = { kind: 'answer', data: { command_id: 'c' } }
const refused = (reason_code: string, message = 'No.'): Answer<Accepted> => ({ kind: 'refused', refusal: { reason_code, message, evidence: {} } })
const LIST: StopList = {
  token: 'st_1', in_session_window: true, state_known: true, venues_not_ready: [], halt: null, fees_not_final: 0,
  positions: [{ position: 'ibkr:paper:DU***567:SPXW:SPX:20270310:5900:C', side: 'LONG', qty: '10', simulated: false, protection: 'AT_BROKER' }],
  orders: [],
}
function mount(draw: () => React.ReactNode) {
  const view = document.body.appendChild(document.createElement('div'))
  const root = createRoot(view)
  ends.push(() => { act(() => { root.unmount() }); view.remove() })
  act(() => { root.render(draw()) })
  return { view, draw: (next: React.ReactNode) => { act(() => { root.render(next) }) } }
}
/** The shell's side: the flag in the window, and the event. */
const shellAsks = () => {
  act(() => {
    Object.assign(window, { __intellectQuit: true })
    window.dispatchEvent(new Event('intellect-quit'))
  })
}
function Shown({ engine }: { engine: Pick<ControlEngine, 'shutdown'> | null }) {
  const quit = useShellQuit()
  return (
    <>
      <output data-asked={String(quit.asked)} />
      <LockedQuit quit={quit} engine={engine} />
    </>
  )
}
const asked = (view: ParentNode) => view.querySelector('output')?.getAttribute('data-asked')
describe('a Quit that the shell asks for', () => {
  it('is known to a page that is already there and to one that loads after it', () => {
    const early = mount(() => <Shown engine={null} />)
    expect(asked(early.view)).toBe('false')
    shellAsks()
    expect(asked(early.view)).toBe('true')
    // The flag stays in the window until the question is taken up.
    const late = mount(() => <Shown engine={null} />)
    expect(asked(late.view)).toBe('true')
  })
  it('asks the engine on a locked app, which wants the password first, and goes on waiting for the sign-in', async () => {
    const shutdown = vi.fn<ControlEngine['shutdown']>(() => Promise.resolve(refused('NOT_LOGGED_IN')))
    const { view } = mount(() => <Shown engine={{ shutdown }} />)
    shellAsks()
    await act(async () => { await Promise.resolve() })
    expect(shutdown).toHaveBeenCalledWith(null)
    expect(asked(view)).toBe('true')
    expect(view.textContent).toContain('closes after you have signed in')
  })
  it('is done where the engine has taken it, as it does while nobody owns the app', async () => {
    const shutdown = vi.fn<ControlEngine['shutdown']>(() => Promise.resolve(accepted))
    const { view } = mount(() => <Shown engine={{ shutdown }} />)
    shellAsks()
    await act(async () => { await Promise.resolve() })
    expect(asked(view)).toBe('false')
    expect(view.textContent).toBe('')
  })
})
function fake(planned: Planned | null, current = true) {
  let held = { data: planned, current, problem: null }
  const readers = new Set<() => void>()
  return {
    system: {
      get: () => held,
      subscribe: (told: () => void) => { readers.add(told); return () => { readers.delete(told) } },
      retry: vi.fn(),
    },
    set: (next: Partial<typeof held>) => { held = { ...held, ...next }; readers.forEach((told) => { told() }) },
    quitAnyway: vi.fn<ControlEngine['quitAnyway']>(() => Promise.resolve(accepted)),
    keepRunning: vi.fn<ControlEngine['keepRunning']>(() => Promise.resolve(accepted)),
  }
}
const stop = (asked: StopList | null): Planned => ({ platform_mode: 'SHUTTING_DOWN', stop: { restarts: false, asked } })
const click = async (button: Element | undefined) => {
  await act(async () => { button?.dispatchEvent(new MouseEvent('click', { bubbles: true, detail: 1 })); await Promise.resolve() })
}
const named = (name: string) => [...document.querySelectorAll('button')].find((one) => one.textContent === name)
const pass = async (ms: number) => { await act(async () => { await vi.advanceTimersByTimeAsync(ms) }) }
describe('the answer to a stop that has not finished', () => {
  it('asks nothing while the stop goes on by itself, and nothing from a copy that is not current', () => {
    for (const engine of [fake(null), fake(stop(null)), fake(stop(LIST), false)]) {
      const { view } = mount(() => <StopAnswer engine={engine} />)
      expect(view.querySelector('dialog')).toBeNull()
    }
  })
  it('shows the list with "Quit anyway" for its token and "Keep running", each after the list has been read', async () => {
    const engine = fake(stop(LIST))
    mount(() => <StopAnswer engine={engine} />)
    expect(document.body.textContent).toContain('ibkr:paper:DU***567:SPXW:SPX:20270310:5900:C')
    expect(document.body.textContent).toContain('Intellect waits for your word.')
    // A press before the list has been on screen long enough does nothing.
    await click(named('Quit anyway'))
    expect(engine.quitAnyway).not.toHaveBeenCalled()
    await pass(1_000)
    await click(named('Quit anyway'))
    expect(engine.quitAnyway).toHaveBeenCalledWith('st_1')
    await click(named('Keep running'))
    expect(engine.keepRunning).toHaveBeenCalledTimes(1)
  })
  it('says that everything has finished when the list is empty, and still waits for the answer', () => {
    mount(() => <StopAnswer engine={fake(stop({ ...LIST, positions: [] }))} />)
    expect(document.body.textContent).toContain('Everything has finished.')
    expect(named('Quit anyway')).toBeDefined()
  })
  it('shows a refusal with the new list and says that something has changed', async () => {
    const engine = fake(stop(LIST))
    engine.quitAnyway.mockResolvedValue(refused('STOP_NEEDS_CONFIRMATION', 'The list has changed.'))
    mount(() => <StopAnswer engine={engine} />)
    await pass(1_000)
    await click(named('Quit anyway'))
    expect(document.body.textContent).toContain('The list has changed. (STOP_NEEDS_CONFIRMATION)')
    expect(document.body.textContent).toContain('Something has changed since you saw this list.')
    // The topic brings the new list, with a token of its own.
    await act(async () => { engine.set({ data: stop({ ...LIST, token: 'st_2' }) }); await Promise.resolve() })
    await pass(1_000)
    await click(named('Quit anyway'))
    expect(engine.quitAnyway).toHaveBeenLastCalledWith('st_2')
  })
  it('says so when the engine does not answer', async () => {
    const engine = fake(stop(LIST))
    engine.keepRunning.mockResolvedValue({ kind: 'bridge_error', message: 'x' })
    mount(() => <StopAnswer engine={engine} />)
    await click(named('Keep running'))
    expect(document.body.textContent).toContain('did not answer')
  })
})
