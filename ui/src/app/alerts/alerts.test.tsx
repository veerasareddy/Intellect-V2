// @vitest-environment jsdom
// The bell, the standing CRITICAL alert, the inbox and the count of the locked page, on an engine whose
// messages and answers the test sends itself (T-UI-061, scenario 112). TEST MESSAGES: no recording holds an alert yet.
import { act } from 'react'
import { createRoot } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { Accepted, Alert, Alerts } from '@/contract/types'
import type { Answer } from '@/data/bridge'
import type { AlertsEngine } from '@/data/alerts'
import type { OwnerEngine } from '@/data/owner'
import { AlertBell } from './AlertBell'
import { AlertsProvider } from './AlertsProvider'
import { ASK_EVERY_MS, LockedAlerts } from './LockedAlerts'
import { StandingAlerts } from './StandingAlerts'
Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })
HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.setAttribute('open', '') }
HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.removeAttribute('open') }
const alert = (id: string, more: Partial<Alert> = {}): Alert => ({
  alert_id: id, key: 'risk.protection.coverage_gap.v1', severity: 'CRITICAL', text: `Text of ${id}.`, scope: { kind: 'trade', id: 't1' },
  first: '2027-03-10T10:31:05-05:00', last: '2027-03-10T10:34:05-05:00', times: 1, closed: null, acknowledged: null, waits_for_owner: true, ...more,
})
interface Held { data: Alerts | null; current: boolean; problem: string | null }
function engine(inbox: Alerts[] = [{ alerts: [] }]) {
  let held: Held = { data: null, current: false, problem: null }
  const readers = new Set<() => void>()
  const accepted: Answer<Accepted> = { kind: 'answer', data: { command_id: 'c' } }
  const pages = [...inbox]
  return {
    waiting: {
      get: () => held,
      subscribe: (told: () => void) => { readers.add(told); return () => { readers.delete(told) } },
      retry: vi.fn(),
    },
    set: (next: Partial<Held>) => { held = { ...held, ...next }; readers.forEach((told) => { told() }) },
    inbox: vi.fn<AlertsEngine['inbox']>(() => Promise.resolve({ kind: 'answer', data: pages.shift() ?? { alerts: [] } })),
    acknowledge: vi.fn<AlertsEngine['acknowledge']>(() => Promise.resolve(accepted)),
  }
}
const ends: (() => void)[] = []
beforeEach(() => { vi.useRealTimers() })
afterEach(() => {
  ends.splice(0).forEach((end) => { end() })
  vi.useRealTimers()
})
async function mount(fake: ReturnType<typeof engine>) {
  const view = document.body.appendChild(document.createElement('div'))
  const root = createRoot(view)
  ends.push(() => { act(() => { root.unmount() }); view.remove() })
  await act(async () => {
    root.render(<AlertsProvider engine={fake}><AlertBell /><StandingAlerts /></AlertsProvider>)
    await Promise.resolve()
  })
  return view
}
const say = async (fake: ReturnType<typeof engine>, alerts: Alert[]) => {
  await act(async () => { fake.set({ data: { alerts }, current: true }); await Promise.resolve() })
}
const press = async (button: Element | undefined) => {
  await act(async () => { button?.dispatchEvent(new MouseEvent('click', { bubbles: true })); await Promise.resolve() })
}
const bell = (view: ParentNode) => view.querySelector('button[aria-label^="Alerts,"]')
const named = (view: ParentNode, name: string) => [...view.querySelectorAll('button')].find((one) => one.textContent === name)
describe('the bell', () => {
  it('shows a missing count as a dash and a known one as its number', async () => {
    const fake = engine()
    const view = await mount(fake)
    expect(bell(view)?.textContent).toBe('—')
    expect(bell(view)?.getAttribute('aria-label')).toBe('Alerts, how many wait is not known')
    await say(fake, [])
    expect(bell(view)?.textContent).toBe('0')
    await say(fake, [alert('a'), alert('b', { severity: 'WARNING' })])
    expect(bell(view)?.textContent).toBe('2')
    expect(bell(view)?.getAttribute('aria-label')).toBe('Alerts, 2 wait')
    // A copy that may have missed a change is not a count.
    await act(async () => { fake.set({ current: false }); await Promise.resolve() })
    expect(bell(view)?.textContent).toBe('—')
  })
  it('is not there where there is no engine', () => {
    const view = document.body.appendChild(document.createElement('div'))
    const root = createRoot(view)
    act(() => { root.render(<AlertBell />) })
    expect(view.querySelector('button')).toBeNull()
    act(() => { root.unmount() })
    view.remove()
  })
})
describe('the standing alert', () => {
  it('stands for each CRITICAL alert that waits, and for no other', async () => {
    const fake = engine()
    const view = await mount(fake)
    await say(fake, [alert('a'), alert('b', { severity: 'WARNING' })])
    const standing = [...view.querySelectorAll('[role="alert"]')]
    expect(standing.map((one) => one.textContent)).toEqual([expect.stringContaining('Text of a.')])
  })
  it('says that the cause is over and that the alert waits all the same, and is gone once acknowledged', async () => {
    const fake = engine()
    const view = await mount(fake)
    await say(fake, [alert('a', { closed: '2027-03-10T10:50:00-05:00', times: 4 })])
    expect(view.textContent).toContain('Its cause is over since')
    expect(view.textContent).toContain('4 times since')
    await press(named(view, 'Acknowledge'))
    expect(fake.acknowledge).toHaveBeenCalledWith('a')
    // The engine takes it out of the topic, and with it the count.
    await say(fake, [])
    expect(view.querySelector('[role="alert"]')).toBeNull()
    expect(bell(view)?.textContent).toBe('0')
  })
  it('shows the words of a refusal and keeps standing', async () => {
    const fake = engine()
    fake.acknowledge.mockResolvedValue({ kind: 'refused', refusal: { reason_code: 'ALERT_CHANGED', message: 'It has changed.', evidence: {} } })
    const view = await mount(fake)
    await say(fake, [alert('a')])
    await press(named(view, 'Acknowledge'))
    expect(view.textContent).toContain('It has changed. (ALERT_CHANGED)')
    expect(view.querySelector('[role="alert"]')).not.toBeNull()
  })
})
describe('the inbox', () => {
  const page = (...ids: string[]): Alerts => ({ alerts: ids.map((id) => alert(id, id === 'old' ? { waits_for_owner: false, severity: 'INFO', acknowledged: '2027-03-10T11:00:00-05:00' } : {})) })
  it('lists what waits first and the finished ones, in pages, and reads again when the list of what waits changes', async () => {
    const fake = engine([page('a', 'old'), page('older'), { alerts: [] }, page('a', 'old')])
    const view = await mount(fake)
    await say(fake, [alert('a')])
    await press(bell(view) ?? undefined)
    expect(fake.inbox).toHaveBeenLastCalledWith(null)
    const rows = () => [...document.querySelectorAll('ul[aria-label="Alerts"] li')].map((one) => one.textContent)
    expect(rows()).toHaveLength(2)
    expect(rows()[1]).toContain('Acknowledged')
    await press(named(document.body, 'Show older alerts'))
    expect(fake.inbox).toHaveBeenLastCalledWith('old')
    expect(rows()).toHaveLength(3)
    // The last page is empty, so there is nothing more to ask for.
    await press(named(document.body, 'Show older alerts'))
    expect(named(document.body, 'Show older alerts')).toBeUndefined()
    // After a lost link the copy comes back with a snapshot, and the inbox is complete again.
    const before = fake.inbox.mock.calls.length
    await say(fake, [alert('a'), alert('c')])
    expect(fake.inbox.mock.calls.length).toBeGreaterThan(before)
  })
  it('says so when the inbox cannot be read, and when it is empty', async () => {
    const fake = engine()
    fake.inbox.mockResolvedValueOnce({ kind: 'bridge_error', message: 'x' })
    const view = await mount(fake)
    await press(bell(view) ?? undefined)
    expect(document.body.textContent).toContain('The inbox could not be read.')
    await say(fake, [])
    expect(document.body.textContent).toContain('No alerts.')
  })
})
describe('the count on the locked page', () => {
  const owner = (counts: number[]) => ({
    status: vi.fn<OwnerEngine['status']>(() => Promise.resolve({ kind: 'answer', data: { data_state: 'READY', alerts_waiting: counts.shift() ?? 0 } })),
  })
  async function lock(fake: ReturnType<typeof owner>) {
    const view = document.body.appendChild(document.createElement('div'))
    const root = createRoot(view)
    ends.push(() => { act(() => { root.unmount() }); view.remove() })
    await act(async () => { root.render(<LockedAlerts owner={fake} />); await Promise.resolve() })
    return view
  }
  it('says how many alerts wait and nothing of what they say, and asks again every 5 seconds', async () => {
    vi.useFakeTimers()
    const fake = owner([1, 2, 0])
    const view = await lock(fake)
    expect(view.textContent).toBe('1 alert waits for you. Sign in to read it.')
    await act(async () => { await vi.advanceTimersByTimeAsync(ASK_EVERY_MS) })
    expect(view.textContent).toBe('2 alerts wait for you. Sign in to read them.')
    await act(async () => { await vi.advanceTimersByTimeAsync(ASK_EVERY_MS) })
    expect(view.textContent).toBe('')
  })
  it('asks nothing while its window is hidden', async () => {
    vi.useFakeTimers()
    Object.defineProperty(document, 'visibilityState', { configurable: true, get: () => 'hidden' })
    try {
      const fake = owner([1])
      await lock(fake)
      await act(async () => { await vi.advanceTimersByTimeAsync(ASK_EVERY_MS * 2) })
      expect(fake.status).not.toHaveBeenCalled()
    } finally {
      Reflect.deleteProperty(document, 'visibilityState')
    }
  })
})
