// @vitest-environment jsdom
// How a page asks the engine again and again: one question at a time, the last answer kept when one
// fails, and nothing carried over to another question.
import { act } from 'react'
import { createRoot } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { useAsked, type Asked } from './useAsked'

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })

const answer = (data: string) => ({ kind: 'answer', data }) as const
type Reply = ReturnType<typeof answer> | { kind: 'bridge_error'; message: string } | { kind: 'refused'; refusal: { message: string } }

/** A question whose answers the test gives, one for each time it is asked. */
function question() {
  const open: ((reply: Reply) => void)[] = []
  const ask = vi.fn(() => new Promise<Reply>((resolve) => { open.push(resolve) }))
  return { ask, give: async (reply: Reply) => { await act(async () => { open.shift()?.(reply); await Promise.resolve() }) } }
}

const ends: (() => void)[] = []
beforeEach(() => { vi.useFakeTimers() })
afterEach(() => { ends.splice(0).forEach((end) => { end() }); vi.useRealTimers() })

function mount(ask: (() => Promise<Reply>) | null, active = true) {
  let held: Asked<string> | undefined
  const seen: Asked<string>[] = []
  function Probe({ of, on }: { of: (() => Promise<Reply>) | null; on: boolean }) {
    held = useAsked<string>(of, 1000, on)
    seen.push(held)
    return null
  }
  const root = createRoot(document.createElement('div'))
  ends.push(() => { act(() => { root.unmount() }) })
  const render = (of: typeof ask, on: boolean) => { act(() => { root.render(<Probe of={of} on={on} />) }) }
  render(ask, active)
  return { get: () => held, seen, render }
}
const wait = (ms: number) => act(async () => { await vi.advanceTimersByTimeAsync(ms) })

describe('asking the engine', () => {
  it('asks at once and again, never while the question is open', async () => {
    const q = question()
    mount(q.ask)
    expect(q.ask).toHaveBeenCalledTimes(1)
    await wait(2500)
    expect(q.ask).toHaveBeenCalledTimes(1) // not yet three intervals
    await q.give(answer('a'))
    await wait(1000)
    expect(q.ask).toHaveBeenCalledTimes(2)
  })

  it('keeps the last answer when a question fails, and says why', async () => {
    const q = question()
    const page = mount(q.ask)
    await q.give(answer('a'))
    expect(page.get()).toMatchObject({ data: 'a', problem: null })
    await wait(1000)
    await q.give({ kind: 'bridge_error', message: 'x' })
    expect(page.get()).toMatchObject({ data: 'a', problem: 'Intellect gave no answer that this page can read.' })
    await wait(1000)
    await q.give({ kind: 'refused', refusal: { message: 'no such thing' } })
    expect(page.get()?.problem).toBe('Intellect refused to answer: no such thing')
    await wait(1000)
    await q.give(answer('b'))
    expect(page.get()).toMatchObject({ data: 'b', problem: null })
  })

  it('tells a question that was never answered from one that is still open', async () => {
    const q = question()
    const page = mount(q.ask)
    expect(page.get()).toMatchObject({ data: null, problem: null })
    await q.give({ kind: 'bridge_error', message: 'x' })
    expect(page.get()).toMatchObject({ data: null, problem: 'Intellect gave no answer that this page can read.' })
  })

  it('asks anew after three intervals and leaves the old answer aside', async () => {
    const q = question()
    const page = mount(q.ask)
    await wait(3000)
    expect(q.ask).toHaveBeenCalledTimes(2)
    await q.give(answer('old'))
    expect(page.get()?.data).toBeNull()
    await q.give(answer('new'))
    expect(page.get()).toMatchObject({ data: 'new', problem: null })
  })

  it('says after three intervals that a question is not answered, and keeps the last answer', async () => {
    const q = question()
    const page = mount(q.ask)
    await q.give(answer('a'))
    await wait(1000) // asks again, and nothing comes
    await wait(2000)
    expect(page.get()?.problem).toBeNull()
    await wait(1000)
    expect(page.get()).toMatchObject({ data: 'a', problem: 'Intellect has not answered for a while.' })
  })

  it('counts from when the answer arrived', async () => {
    const q = question()
    const page = mount(q.ask)
    vi.setSystemTime(5000)
    await q.give(answer('a'))
    expect(page.get()?.at).toBe(5000)
  })

  it('shows nothing of the last question under another one, and takes no late answer', async () => {
    const first = question()
    const second = question()
    const page = mount(first.ask)
    await first.give(answer('SPX'))
    await wait(1000)
    page.seen.length = 0
    page.render(second.ask, true)
    expect(page.seen.map((s) => s.data)).not.toContain('SPX')
    await first.give(answer('SPX late'))
    expect(page.get()?.data).toBeNull()
    await second.give(answer('SPY'))
    expect(page.get()?.data).toBe('SPY')
  })

  it('asks nothing while the page is hidden or has no question', async () => {
    const q = question()
    mount(q.ask, false)
    mount(null)
    await wait(5000)
    expect(q.ask).not.toHaveBeenCalled()
  })
})
