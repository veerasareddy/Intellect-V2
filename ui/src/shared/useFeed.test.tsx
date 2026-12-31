// @vitest-environment jsdom
// Two polls can be in flight at once. Only the newest one started may change what the screen shows:
// an older answer that arrives late is dropped, whether it succeeded or failed.
import { act } from 'react'
import { createRoot } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { useFeed, type Feed } from './useFeed'
Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })
type Reply = { readonly ok: true; readonly data: string } | { readonly ok: false }
const good = (data: string): Reply => ({ ok: true, data })
const bad: Reply = { ok: false }
const ends: (() => void)[] = []
beforeEach(() => { vi.useFakeTimers() })
afterEach(() => { ends.splice(0).forEach((end) => { end() }); vi.useRealTimers() })
/** A poll whose answers the test gives by hand: `give(n, reply)` answers the n-th request started. */
function mount() {
  const open: ((reply: Reply) => void)[] = []
  const load = vi.fn(() => new Promise<Reply>((resolve) => { open.push(resolve) }))
  let held: Feed<string> = { state: 'loading' }
  function Probe() {
    held = useFeed<string>(load, 1000, true)
    return null
  }
  const root = createRoot(document.createElement('div'))
  ends.push(() => { act(() => { root.unmount() }) })
  act(() => { root.render(<Probe />) })
  return {
    get: () => held,
    started: () => open.length,
    next: () => act(async () => { await vi.advanceTimersByTimeAsync(1000) }),
    give: (n: number, reply: Reply) => act(async () => { open[n]?.(reply); await Promise.resolve() }),
  }
}
describe('useFeed with overlapping polls', () => {
  it('drops an older success that arrives after a newer one', async () => {
    const feed = mount()
    await feed.next()
    expect(feed.started()).toBe(2)
    await feed.give(1, good('newer'))
    await feed.give(0, good('older'))
    expect(feed.get()).toEqual({ state: 'ready', value: 'newer', stale: false })
  })
  it('does not mark newer data stale when an older poll fails after it', async () => {
    const feed = mount()
    await feed.next()
    await feed.give(1, good('newer'))
    await feed.give(0, bad)
    expect(feed.get()).toEqual({ state: 'ready', value: 'newer', stale: false })
  })
})
