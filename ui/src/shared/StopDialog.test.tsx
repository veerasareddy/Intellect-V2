// @vitest-environment jsdom
// The engine's list of what is open, word by word (19 §4). TEST MESSAGES: no recording holds a list
// with positions and orders yet.
import { act } from 'react'
import { createRoot } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { StopList, StopOrder, StopPosition } from '@/contract/types'
import { StopDialog } from './StopDialog'

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })
// jsdom has no modal dialog.
HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.setAttribute('open', '') }
HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.removeAttribute('open') }

const ends: (() => void)[] = []
beforeEach(() => { vi.useFakeTimers() })
afterEach(() => {
  ends.splice(0).forEach((end) => { end() })
  vi.useRealTimers()
})
const pass = (ms: number) => { act(() => { vi.advanceTimersByTime(ms) }) }

const EMPTY: StopList = { token: 'st_1', in_session_window: false, state_known: true, positions: [], orders: [], venues_not_ready: [], halt: null, fees_not_final: 0 }
const position = (name: string, protection: string, more: Partial<StopPosition> = {}): StopPosition =>
  ({ position: name, side: 'LONG', qty: '10', simulated: false, protection: protection as StopPosition['protection'], ...more })
const order = (at_stop: string, more: Partial<StopOrder> = {}): StopOrder =>
  ({ order_id: at_stop, account: 'ibkr:paper:DU***567', contract: 'SPXW:SPX:20270310:5950:C', side: 'BUY', open_qty: '5', simulated: false, state: 'ACKED', at_stop: at_stop as StopOrder['at_stop'], ...more })

function show(list: StopList | null, more: { changed?: boolean; busy?: boolean; played?: boolean } = {}) {
  const onGoOn = vi.fn()
  const onStay = vi.fn()
  const container = document.body.appendChild(document.createElement('div'))
  const root = createRoot(container)
  const draw = (next: StopList | null, then: typeof more) => {
    act(() => {
      root.render(<StopDialog title="Check what is open" message="the engine’s words" list={next} played={then.played ?? false} changed={then.changed ?? false} busy={then.busy ?? false} goOn="Go on" stay="Do not close" onGoOn={onGoOn} onStay={onStay} />)
    })
  }
  draw(list, more)
  ends.push(() => { act(() => { root.unmount() }); container.remove() })
  const named = (name: string) => [...container.querySelectorAll('button')].find((b) => b.textContent === name)
  const text = () => container.textContent
  const rows = (label: string) => [...container.querySelectorAll(`ul[aria-label="${label}"] li`)].map((li) => li.textContent)
  return { container, onGoOn, onStay, named, text, rows, draw }
}
const click = (button: HTMLButtonElement | undefined, detail = 1) => {
  act(() => { button?.dispatchEvent(new MouseEvent('click', { bubbles: true, detail })) })
}

describe('StopDialog', () => {
  it('shows the engine’s words and two ways, with the focus on the one that changes nothing', () => {
    const view = show(EMPTY)
    expect(view.container.querySelector('dialog')?.hasAttribute('open')).toBe(true)
    expect(view.text()).toContain('the engine’s words')
    expect(document.activeElement).toBe(view.named('Do not close'))
    click(view.named('Do not close'))
    expect([view.onStay.mock.calls.length, view.onGoOn.mock.calls.length]).toEqual([1, 0])
    pass(1_000)
    click(view.named('Go on'))
    expect(view.onGoOn).toHaveBeenCalledOnce()
  })

  it('keeps the way on off for one second after each list, seen as off and with the focus on the other', () => {
    const view = show(EMPTY)
    const off = () => view.named('Go on')?.getAttribute('aria-disabled')
    pass(999)
    click(view.named('Go on'), 0)
    expect([off(), view.onGoOn.mock.calls.length]).toEqual(['true', 0])
    pass(1)
    expect(off()).toBeNull()
    view.draw({ ...EMPTY, token: 'st_2' }, { changed: true })
    expect([off(), document.activeElement]).toEqual(['true', view.named('Do not close')])
    pass(999)
    click(view.named('Go on'))
    expect(view.onGoOn).not.toHaveBeenCalled()
    pass(1)
    click(view.named('Go on'))
    expect(view.onGoOn).toHaveBeenCalledOnce()
  })

  it('lets the list be reached and scrolled from the keyboard, under its name', () => {
    const list = show(EMPTY).container.querySelector('[role="group"]')
    expect([list?.getAttribute('tabindex'), list?.getAttribute('aria-label'), list?.textContent.includes('Open positions')]).toEqual(['0', 'What is open', true])
  })

  it('says at the top of a played day that nothing real is meant, in place of the engine’s words', () => {
    const view = show({ ...EMPTY, state_known: false }, { played: true })
    expect(view.container.querySelector('h2 + p')?.textContent).toBe('This is a played day: everything here is simulated, and nothing at your broker is meant.')
    expect(view.text()).not.toContain('the engine’s words')
    expect(view.text()).not.toContain('Check at your broker')
    expect(view.text()).toContain('Intellect does not know everything that is open.')
  })

  it('takes the second click of a double click as no answer', () => {
    const view = show(EMPTY)
    pass(1_000)
    click(view.named('Go on'), 2)
    expect(view.onGoOn).not.toHaveBeenCalled()
    click(view.named('Go on'), 0) // a press of Enter or Space
    expect(view.onGoOn).toHaveBeenCalledOnce()
  })

  it('puts the focus back when another list arrives, and says that something changed', () => {
    const view = show(EMPTY)
    view.named('Go on')?.focus()
    view.draw({ ...EMPTY, token: 'st_2' }, { changed: true })
    expect(document.activeElement).toBe(view.named('Do not close'))
    expect(view.text()).toContain('Something has changed since you saw this list. Check it again.')
  })

  it('says nothing has changed about the first list', () => {
    expect(show(EMPTY).text()).not.toContain('Something has changed')
  })

  it('takes no press while the answer is on its way', () => {
    const view = show(EMPTY, { busy: true })
    expect([view.named('Go on')?.disabled, view.named('Do not close')?.disabled]).toEqual([true, true])
  })

  it('offers no way on for a list it cannot read, and says the way out', () => {
    const view = show(null)
    expect(view.text()).toContain('This page cannot read the list of what is open, so it offers no way on.')
    expect(view.text()).toContain('end it with your computer’s own means (on a Mac: Apple menu, Force Quit)')
    expect(view.text()).toContain('Then check at your broker what is open.')
    const played = show(null, { played: true }).text()
    expect(played).toContain('Apple menu, Force Quit')
    expect(played).toContain('Nothing real is touched by that: this is a played day.')
    expect(played).not.toContain('confirm')
    expect(view.named('Go on')).toBeUndefined()
    click(view.named('Do not close'))
    expect(view.onStay).toHaveBeenCalledOnce()
  })

  it('keeps every key but Escape to itself', () => {
    const view = show(EMPTY)
    const heard: string[] = []
    const listen = (event: KeyboardEvent) => { heard.push(event.key) }
    document.addEventListener('keydown', listen)
    for (const key of ['b', 'Enter', 'Escape']) view.named('Do not close')?.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true }))
    document.removeEventListener('keydown', listen)
    expect(heard).toEqual(['Escape'])
  })

  it('takes no press from a key that is held down', () => {
    const view = show(EMPTY)
    const prevented = (key: string, repeat: boolean) => {
      const event = new KeyboardEvent('keydown', { key, repeat, bubbles: true, cancelable: true })
      view.named('Do not close')?.dispatchEvent(event)
      return event.defaultPrevented
    }
    expect([prevented('Enter', true), prevented(' ', true), prevented('Enter', false), prevented('Tab', true)]).toEqual([true, true, false, false])
  })

  it('takes a close by the browser itself as that way too, and not a stray event of an open one', () => {
    const view = show(EMPTY)
    const dialog = view.container.querySelector('dialog')
    act(() => { dialog?.dispatchEvent(new Event('close')) })
    expect(view.onStay).not.toHaveBeenCalled()
    dialog?.removeAttribute('open')
    act(() => { dialog?.dispatchEvent(new Event('close')) })
    expect(view.onStay).toHaveBeenCalledOnce()
  })

  it('opens again for another list, if the browser closed it meanwhile', () => {
    const view = show(EMPTY, { busy: true })
    view.container.querySelector('dialog')?.removeAttribute('open')
    view.draw({ ...EMPTY, token: 'st_2' }, { changed: true })
    expect(view.container.querySelector('dialog')?.hasAttribute('open')).toBe(true)
  })

  it('takes Escape as the way that changes nothing', () => {
    const view = show(EMPTY)
    act(() => { view.container.querySelector('dialog')?.dispatchEvent(new Event('cancel', { cancelable: true })) })
    expect([view.onStay.mock.calls.length, view.onGoOn.mock.calls.length]).toEqual([1, 0])
  })
})

describe('the list', () => {
  it.each([
    ['AT_BROKER', 'A sell order for all of it rests at the broker and goes on working. Intellect no longer watches your stop once it is closed.'],
    ['WITH_ENGINE', 'Simulated. It ends with Intellect.'],
    ['EXIT_RUNS', 'Intellect is selling this now. It closes only when the sale is done.'],
    ['AWAITS_SETTLEMENT', 'It only waits for settlement and needs no order.'],
    ['LEG_EXPOSED', 'NOT PROTECTED A short leg is uncovered. It waits for you.'],
    ['NONE', 'NOT PROTECTED Nothing covers the whole quantity.'],
    ['NEW_WORD', 'NOT PROTECTED Unknown protection (NEW_WORD). Take it as not protected.'],
  ])('says what is left of the protection %s', (word, sentence) => {
    const view = show({ ...EMPTY, positions: [position('p1', word)] })
    expect(view.rows('Open positions')).toEqual([`LONG 10p1${sentence}`])
  })

  it('puts what is not protected first, the unprotected before the rest, and marks it', () => {
    const view = show({
      ...EMPTY,
      positions: [position('a', 'AT_BROKER'), position('b', 'NEW_WORD'), position('c', 'NONE', { simulated: true, side: 'SHORT' }), position('d', 'LEG_EXPOSED'), position('e', 'EXIT_RUNS')],
    })
    expect([...view.container.querySelectorAll('li > span:nth-child(2)')].map((id) => id.textContent)).toEqual(['c', 'd', 'b', 'a', 'e'])
    expect(view.rows('Open positions')[0]).toContain('SHORT 10 · Simulatedc')
    const marked = [...view.container.querySelectorAll('li')].map((li) => li.hasAttribute('data-unprotected'))
    expect(marked).toEqual([true, true, true, false, false])
  })

  it.each([
    ['CANCELLED', 'It will be cancelled.'],
    ['STAYS', 'It stays at the broker.'],
    ['ENDS', 'Simulated: it ends when Intellect closes.'],
    ['MAY_FILL', 'It may still fill.'],
    ['NEW_WORD', 'Unknown what becomes of it (NEW_WORD). It may still fill.'],
  ])('says what becomes of an order that is %s', (word, sentence) => {
    const view = show({ ...EMPTY, orders: [order(word, { state: 'CANCEL_PENDING' })] })
    expect(view.rows('Orders that can still fill')).toEqual([`BUY 5SPXW:SPX:20270310:5950:C · ibkr:paper:DU***567CANCELLING. ${sentence}`])
  })

  it('says of a simulated order that it is one', () => {
    expect(show({ ...EMPTY, orders: [order('ENDS', { simulated: true })] }).rows('Orders that can still fill')[0]).toContain('BUY 5 · Simulated')
  })

  it.each([
    ['CREATED', 'SENT'], ['SUBMITTING', 'SENT'], ['ACKED', 'WORKING'], ['PARTIAL', 'PARTIAL'], ['REPLACE_PENDING', 'CHANGING'],
    ['UNKNOWN', 'UNKNOWN'], ['NOT_SENT', 'NOT SENT'], ['NEW_STATE', 'Unknown state (NEW_STATE)'],
  ])('says the state %s in the screens’ word', (state, words) => {
    const view = show({ ...EMPTY, orders: [order('STAYS', { state: state as StopOrder['state'] })] })
    expect(view.container.querySelector('li > span:last-child')?.textContent).toBe(`${words}. It stays at the broker.`)
  })

  it('says that nothing is open only where the engine knows', () => {
    const known = show(EMPTY)
    expect(known.text()).toContain('No position is open.')
    expect(known.text()).toContain('No order can still fill.')
    expect(known.text()).not.toContain('does not know')
    const unknown = show({ ...EMPTY, state_known: false })
    expect(unknown.text()).toContain('Intellect does not know everything that is open. Check at your broker.')
    expect(unknown.text()).toContain('No position is listed.')
    expect(unknown.text()).toContain('No order is listed.')
    expect(unknown.text()).not.toContain('No position is open.')
    expect(unknown.text()).not.toContain('No order can still fill.')
  })

  it('says the session, the venues, the halt and the fees only where the list has them', () => {
    const quiet = show(EMPTY).text()
    for (const words of ['session is running', 'Not ready', 'halted', 'Fees']) expect(quiet).not.toContain(words)
    const loud = show({
      ...EMPTY, in_session_window: true, venues_not_ready: ['ibkr', 'tastytrade', 'sim', 'other' as 'sim'], fees_not_final: 3,
      halt: { cause: 'journal_append_failures', since_ts_ns: 1, since: '2027-03-10T09:00:00-05:00', conditions: [] },
    }).text()
    expect(loud).toContain('The trading session is running now.')
    expect(loud).toContain('Not ready, so what is open there may be missing: Interactive Brokers, tastytrade, the simulator, unknown (other).')
    expect(loud).toContain('Trading is halted since Mar 10, 09:00 ET: the journal cannot be written.')
    expect(loud).toContain('Fees that are not final yet: 3.')
  })

  it.each([
    ['database_integrity', 'the database failed its check'],
    ['engine_heartbeat_age', 'the engine stood still'],
    ['ledger_unbalanced_entries', 'the books do not balance'],
    ['a_new_cause', 'unknown (a_new_cause)'],
  ])('names the halt %s', (cause, words) => {
    const halt = { cause: cause as 'database_integrity', since_ts_ns: 1, since: 'no time', conditions: [] }
    expect(show({ ...EMPTY, halt }).text()).toContain(`Trading is halted since —: ${words}.`)
  })
})
