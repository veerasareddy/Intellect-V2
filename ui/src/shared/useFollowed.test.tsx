// @vitest-environment jsdom
// How a page follows topics: the newest message kept, and a topic that failed before it gave
// anything asked for again.
import { act } from 'react'
import { createRoot } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { useFollowed } from './useFollowed'

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })

type Event = { readonly kind: 'snapshot'; readonly data: string } | { readonly kind: 'stale' } | { readonly kind: 'bridge_error'; readonly message: string }

const ends: (() => void)[] = []
beforeEach(() => { vi.useFakeTimers() })
afterEach(() => { ends.splice(0).forEach((end) => { end() }); vi.useRealTimers() })

/** A topic whose messages the test sends, to whoever follows it now. */
function topic() {
  let listener: ((event: Event) => void) | null = null
  const stop = vi.fn()
  const follow = vi.fn(() => (heard: (event: Event) => void) => { listener = heard; return stop })
  const send = (event: Event) => { act(() => { listener?.(event) }) }
  let held: { data: string | null; problem: string | null } | undefined
  function Probe({ active }: { readonly active: boolean }) {
    held = useFollowed<string>(['a'], follow, active)('a')
    return null
  }
  const root = createRoot(document.createElement('div'))
  ends.push(() => { act(() => { root.unmount() }) })
  const show = (active: boolean) => { act(() => { root.render(<Probe active={active} />) }) }
  show(true)
  return { follow, stop, send, show, get: () => held }
}
const wait = (ms: number) => act(async () => { await vi.advanceTimersByTimeAsync(ms) })

describe('following a topic', () => {
  it('keeps the last message when the topic goes wrong, and says why', async () => {
    const t = topic()
    t.send({ kind: 'snapshot', data: 'first' })
    t.send({ kind: 'stale' })
    expect(t.get()).toEqual({ data: 'first', problem: 'A message was lost.' })
    await wait(20_000)
    expect(t.follow).toHaveBeenCalledTimes(1)
  })

  it('counts what it held as old when it follows again, until the next message', () => {
    const t = topic()
    t.send({ kind: 'snapshot', data: 'first' })
    t.show(false)
    t.show(true)
    expect(t.get()).toEqual({ data: 'first', problem: 'Waiting for the price…' })
    t.send({ kind: 'snapshot', data: 'second' })
    expect(t.get()).toEqual({ data: 'second', problem: null })
  })

  it('asks again only for the topic that failed, and the others stay as they are', async () => {
    const listeners = new Map<string, (event: Event) => void>()
    const follow = vi.fn((name: string) => (heard: (event: Event) => void) => { listeners.set(name, heard); return () => undefined })
    let problem: string | null | undefined
    function Probe() {
      problem = useFollowed<string>(['a', 'b'], follow, true)('a').problem
      return null
    }
    const root = createRoot(document.createElement('div'))
    ends.push(() => { act(() => { root.unmount() }) })
    act(() => { root.render(<Probe />) })
    act(() => { listeners.get('a')?.({ kind: 'snapshot', data: 'first' }) })
    act(() => { listeners.get('b')?.({ kind: 'bridge_error', message: 'gone' }) })
    await wait(5000)
    expect(follow.mock.calls.map(([name]) => name)).toEqual(['a', 'b', 'b'])
    expect(problem).toBeNull()
  })

  it('asks again for a topic that failed before it gave anything', async () => {
    const t = topic()
    t.send({ kind: 'bridge_error', message: 'gone' })
    expect(t.get()).toEqual({ data: null, problem: 'Intellect gave no answer that this page can read.' })
    await wait(5000)
    expect(t.stop).toHaveBeenCalledTimes(1)
    expect(t.follow).toHaveBeenCalledTimes(2)
    t.send({ kind: 'snapshot', data: 'now' })
    expect(t.get()).toEqual({ data: 'now', problem: null })
  })
})
