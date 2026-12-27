// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { Asked, Reply } from './useAsked'
import { useAskedOnChange } from './useAskedOnChange'

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })

const open: ((reply: Reply<string>) => void)[] = []
const ask = () => new Promise<Reply<string>>((resolve) => { open.push(resolve) })
let seen: Asked<string> | null = null
function Probe({ changes, active }: { readonly changes: number; readonly active: boolean }) {
  seen = useAskedOnChange(ask, changes, active)
  return null
}

let root: Root
beforeEach(() => {
  vi.useFakeTimers()
  open.length = 0
  seen = null
  root = createRoot(document.createElement('div'))
})
afterEach(() => {
  act(() => { root.unmount() })
  vi.useRealTimers()
})

const show = (changes: number, active = true) => { act(() => { root.render(<Probe changes={changes} active={active} />) }) }
const answer = async (n: number, data: string) => { await act(async () => { open[n]?.({ kind: 'answer', data }); await Promise.resolve() }) }
const wait = (ms: number) => act(async () => { await vi.advanceTimersByTimeAsync(ms) })

describe('asking when something changed', () => {
  it('has one question open, and asks once more after it for all that changed meanwhile', async () => {
    show(0)
    show(1)
    show(2)
    expect(open).toHaveLength(1)
    await answer(0, 'first')
    expect(seen?.data).toBe('first')
    expect(open).toHaveLength(2)
    await answer(1, 'second')
    expect(open).toHaveLength(2)
    expect(seen?.data).toBe('second')
  })

  it('gives up a question without an answer, says so and leaves a late one aside', async () => {
    show(0)
    await wait(9000)
    expect(seen?.problem).toBe('Intellect has not answered for a while.')
    await answer(0, 'late')
    expect(seen?.data).toBeNull()
  })

  it('asks nothing while the page is away, and anew when it is back', async () => {
    show(0, false)
    expect(open).toHaveLength(0)
    show(0, true)
    expect(open).toHaveLength(1)
    await answer(0, 'a')
    show(0, false)
    await wait(60_000)
    show(0, true)
    expect(open).toHaveLength(2)
  })
})
