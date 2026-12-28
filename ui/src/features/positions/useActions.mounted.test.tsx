// @vitest-environment jsdom
// What is confirmed is what goes out (13 §5c): the dialog keeps the words it showed, and a command
// that gets no answer holds only what it was about.
import { act, StrictMode } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { Position } from '@/contract/types'
import type { PositionsEngine } from '@/data/positionsEngine'
import type { Seen } from './logic/plan'
import { ActionDialogs } from './parts/ActionDialogs'
import { held, position, waiting } from './testData'
import { useActions, type Actions } from './useActions'

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })
// jsdom has no modal dialog.
Object.assign(HTMLDialogElement.prototype, { showModal() { /* shown */ }, close() { /* closed */ } })

let root: Root
let api: Actions
let sent: unknown[][] = []
const record = (name: string) => (...args: unknown[]) => {
  sent.push([name, ...args])
  return args[0] === 'T-HANG' ? new Promise(() => undefined) : Promise.resolve({ kind: 'answer', data: { command_id: 'c' } })
}
/** Close all that never gets its answer. */
const unanswered = () => { sent.push(['flattenAll']); return new Promise(() => undefined) }
const engine = { flatten: record('flatten'), flattenAll: unanswered, positions: { retry: () => undefined }, orders: { retry: () => undefined } } as unknown as PositionsEngine

const seen = (...positions: Position[]): Seen => ({ data: held(positions), orders: [] })

function Harness({ at }: { at: Seen }) {
  api = useActions(engine, at)
  return null
}
const see = (...positions: Position[]) => { act(() => { root.render(<StrictMode><Harness at={seen(...positions)} /></StrictMode>) }) }

beforeEach(() => {
  vi.useFakeTimers()
  sent = []
  root = createRoot(document.createElement('div'))
})
afterEach(() => {
  act(() => { root.unmount() })
  vi.useRealTimers()
})

describe('the question the owner answers', () => {
  it('asks again instead of selling a position that filled while it was read (13 §5c)', () => {
    see(waiting('T-A'), waiting('T-B'))
    expect(api.plan?.message).toContain('#T-B')
    see(waiting('T-A'), waiting('T-B'), position({ trade_id: 'T-C' }))
    act(() => { api.confirm(false) })
    expect(sent).toEqual([])
    expect(api.changed).toBe(true)
    expect(api.plan?.message).not.toContain('#T-B')
    act(() => { api.confirm(false) })
    expect(sent).toEqual([['flatten', 'T-A', true]])
  })

  it('keeps the words it showed, and sends nothing that they did not say', () => {
    see(position())
    act(() => { api.ask({ kind: 'sell', trade: 'T-A' }) })
    see(waiting('T-A'))
    expect(api.plan?.message).not.toContain('short position')
    act(() => { api.confirm(false) })
    expect(sent).toEqual([])
    expect(api.plan?.message).toContain('short position')
  })

  it('closes when its subject is gone, and does not come back with it', () => {
    see(position())
    act(() => { api.ask({ kind: 'sell', trade: 'T-A' }) })
    see()
    see(position())
    expect(api.plan).toBeNull()
  })

  it('asks anew about a position that stopped waiting and waits again', () => {
    see(waiting('T-A'))
    act(() => { api.dismiss() })
    see(waiting('T-A'))
    expect(api.plan).toBeNull()
    see(position())
    see(waiting('T-A'))
    expect(api.plan).not.toBeNull()
  })
})

/** The page's dialogs as the owner sees them. */
function Dialogs({ at }: { at: Seen }) {
  const actions = useActions(engine, at)
  api = actions
  return <ActionDialogs actions={actions} seen={at} />
}

describe('the tick of 13 §5c', () => {
  it('is given to the words it stood under, and new words start without it', () => {
    const host = document.createElement('div')
    const own = createRoot(host)
    const draw = (...positions: Position[]) => { act(() => { own.render(<Dialogs at={seen(...positions)} />) }) }
    draw(waiting('T-A'), position({ trade_id: 'T-B' }))
    act(() => { api.dismiss() })
    act(() => { api.ask({ kind: 'sell-all' }) })
    act(() => { host.querySelector('input')?.click() })
    expect(host.querySelector('input')?.checked).toBe(true)
    draw(waiting('T-A'), waiting('T-B'))
    act(() => { api.confirm(true) })
    expect(host.querySelector('input')?.checked).toBe(false)
    expect(sent).toEqual([])
    act(() => { own.unmount() })
  })
})

describe('a confirmed press while a command is still waiting', () => {
  it('is not followed by a question about what Close all may be selling', () => {
    see(position({ trade_id: 'T-A' }), position({ trade_id: 'T-B' }))
    act(() => { api.ask({ kind: 'sell-all' }) })
    act(() => { api.confirm(false) })
    see(waiting('T-A'), waiting('T-B'))
    expect(api.plan).toBeNull()
    act(() => { vi.advanceTimersByTime(10_000) })
    expect(api.plan).not.toBeNull()
  })

  it('is never dropped silently: the dialog stays', () => {
    see(position({ trade_id: 'T-HANG' }))
    act(() => { api.ask({ kind: 'sell', trade: 'T-HANG' }) })
    act(() => { api.confirm(false) })
    act(() => { api.ask({ kind: 'sell', trade: 'T-HANG' }) })
    act(() => { api.confirm(false) })
    expect(api.plan).not.toBeNull()
    expect(sent).toHaveLength(1)
  })
})

describe('a command with no answer', () => {
  it('holds only its own subject, becomes a lost answer and is never sent again', async () => {
    see(position({ trade_id: 'T-HANG' }), position())
    act(() => { api.ask({ kind: 'sell', trade: 'T-HANG' }) })
    act(() => { api.confirm(false) })
    expect([api.plan, api.pending('T-HANG'), api.pending('T-A')]).toEqual([null, true, false])
    act(() => { api.ask({ kind: 'sell', trade: 'T-A' }) })
    await act(async () => { api.confirm(false); await Promise.resolve() })
    expect(sent.map((one) => one[1])).toEqual(['T-HANG', 'T-A'])
    await act(async () => { await vi.advanceTimersByTimeAsync(10_000) })
    expect(api.pending('T-HANG')).toBe(false)
    expect(api.banners.find((one) => one.subject === 'T-HANG')?.text).toContain('not known whether your order arrived')
    expect(sent).toHaveLength(2)
  })
})
