// For the tests of this folder only: an engine whose messages and answers the test sends itself.
import { act, type ReactNode } from 'react'
import { createRoot } from 'react-dom/client'
import { afterEach, vi } from 'vitest'
import type { Accepted, JournalEvent, LoadedSession, PlayerSessions, PlayerState, RecentEvents } from '@/contract/types'
import type { Answer } from '@/data/bridge'
import type { PlayerEngine } from '@/data/player'
import { ShellContext, type Shell } from '@/shared/shell'
import { PlayerPage } from './PlayerPage'
import { PlayerProvider } from './PlayerProvider'
import { SessionBanner } from './SessionBanner'

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })

export const LOADED: LoadedSession = {
  session: 'sample-day', kind: 'SYNTHETIC', date: '20270310', start_capital: '25000.00', runs: 'SHIPPED',
  position: '2027-03-10T09:29:00.000-05:00', playing: false, over: false, broker_unwatched: false,
}
export const record = (event_id: string, at: string, to = 'LIVE'): JournalEvent => ({
  event_id, at, event: 'FeedQualityChanged', trade_id: null, order_id: null, reject: null,
  facts: [{ name: 'instrument', value: { kind: 'TEXT', value: 'SPX' } }, { name: 'to', value: { kind: 'TEXT', value: to } }],
})
export const SESSIONS: PlayerSessions = { sessions: [{ session: 'sample-day', kind: 'SYNTHETIC', date: '20270310' }] }
export const accepted: Answer<Accepted> = { kind: 'answer', data: { command_id: 'c' } }

interface Held<T> { data: T | null; current: boolean; problem: string | null }
interface Copy<T> {
  readonly get: () => Held<T>
  readonly subscribe: (told: () => void) => () => void
  readonly retry: ReturnType<typeof vi.fn<() => void>>
  readonly set: (next: Partial<Held<T>>) => void
  readonly followed: () => boolean
}

/** One topic the test fills. */
function copy<T>(): Copy<T> {
  let held: Held<T> = { data: null, current: false, problem: null }
  const readers = new Set<() => void>()
  return {
    get: () => held,
    subscribe: (told: () => void) => { readers.add(told); return () => { readers.delete(told) } },
    retry: vi.fn(),
    set: (next) => { held = { ...held, ...next }; readers.forEach((told) => { told() }) },
    followed: () => readers.size > 0,
  }
}

export function fake(sessions: Answer<PlayerSessions> = { kind: 'answer', data: SESSIONS }) {
  const player = copy<PlayerState>()
  const events = copy<RecentEvents>()
  const engine = {
    player,
    events,
    sessions: vi.fn<PlayerEngine['sessions']>(() => Promise.resolve(sessions)),
    load: vi.fn<PlayerEngine['load']>(() => Promise.resolve(accepted)),
    drive: vi.fn<PlayerEngine['drive']>(() => Promise.resolve(accepted)),
    leave: vi.fn<PlayerEngine['leave']>(() => Promise.resolve(accepted)),
  }
  return engine
}
type Fake =ReturnType<typeof fake>

const ends: (() => void)[] = []
afterEach(() => { ends.splice(0).forEach((end) => { end() }) })

const shell: Shell = { current: 'player', params: new URLSearchParams(), items: [], go: vi.fn(), username: 'Owner', signOut: vi.fn() }

export async function mount(engine: Fake, page: ReactNode = <PlayerPage />): Promise<HTMLElement> {
  // jsdom has no modal dialog.
  HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.setAttribute('open', '') }
  HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.removeAttribute('open') }
  const container = document.body.appendChild(document.createElement('div'))
  const root = createRoot(container)
  ends.push(() => { act(() => { root.unmount() }); container.remove() })
  await act(async () => {
    root.render(
      <ShellContext.Provider value={shell}>
        <PlayerProvider engine={engine}><SessionBanner />{page}</PlayerProvider>
      </ShellContext.Provider>,
    )
    await Promise.resolve()
  })
  return container
}

/** The engine says this on the topic `player`. */
export async function say(engine: Fake, data: PlayerState, more: { current?: boolean; problem?: string } = {}): Promise<void> {
  await act(async () => { engine.player.set({ data, current: true, problem: null, ...more }); await Promise.resolve() })
}
export async function told(engine: Fake, events: readonly JournalEvent[]): Promise<void> {
  await act(async () => { engine.events.set({ data: { events: [...events] }, current: true }); await Promise.resolve() })
}

export const buttons = (view: ParentNode, name: string) => [...view.querySelectorAll('button')].filter((b) => b.textContent === name)
export function button(view: ParentNode, name: string): HTMLButtonElement {
  const [found] = buttons(view, name)
  if (found === undefined) throw new Error(`no button ${name}`)
  return found
}
export async function press(view: ParentNode, name: string): Promise<void> {
  await act(async () => { button(view, name).click(); await Promise.resolve() })
}
export const drawer = (view: ParentNode): HTMLElement => {
  const found = view.querySelector('dialog')
  if (found === null) throw new Error('no drawer')
  return found
}
/** The lines of one list of events. */
export const listed = (view: ParentNode, label: string): string[] =>
  [...view.querySelectorAll(`ul[aria-label="${label}"] li`)].map((li) => li.textContent)

export async function type(view: ParentNode, id: string, value: string): Promise<void> {
  const field = view.querySelector<HTMLInputElement>(`#${id}`)
  if (field === null) throw new Error(`no field ${id}`)
  await act(async () => {
    // Past React's own setter, which would hide the change from it.
    Reflect.set(HTMLInputElement.prototype, 'value', value, field)
    field.dispatchEvent(new Event('input', { bubbles: true }))
    await Promise.resolve()
  })
}
