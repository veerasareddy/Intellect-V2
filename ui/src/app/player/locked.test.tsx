// @vitest-environment jsdom
import { act } from 'react'
import { createRoot } from 'react-dom/client'
import { afterEach, describe, expect, it, vi } from 'vitest'
import type { PlayedSession, SystemStatus } from '@/contract/types'
import type { Answer } from '@/data/bridge'
import { ASK_AGAIN_MS, LockedBanner } from './LockedBanner'
import { button, fake, press } from './testKit'

const PLAYED: PlayedSession = { session: 'sample-day', kind: 'SYNTHETIC' }
const status = (session?: PlayedSession): Answer<SystemStatus> =>
  ({ kind: 'answer', data: { data_state: 'READY', ...(session === undefined ? {} : { session }) } })

const ends: (() => void)[] = []
afterEach(() => {
  ends.splice(0).forEach((end) => { end() })
  vi.useRealTimers()
})

async function mount(ask: () => Promise<Answer<SystemStatus>>, engine = fake()) {
  const container = document.body.appendChild(document.createElement('div'))
  const root = createRoot(container)
  ends.push(() => { act(() => { root.unmount() }); container.remove() })
  await act(async () => {
    root.render(<LockedBanner owner={{ status: ask }} player={engine} />)
    await Promise.resolve()
  })
  return { view: container, engine }
}

describe('the banner of the locked page', () => {
  it('names the loaded day and its label from the status, and offers Leave', async () => {
    const { view } = await mount(() => Promise.resolve(status(PLAYED)))
    expect(view.querySelector('[aria-label="Loaded day"]')?.textContent)
      .toBe('SYNTHETIC (invented) Sample day is loaded. Leave ends it and needs no password. Then sign in as always.Leave')
    const recorded = await mount(() => Promise.resolve(status({ session: 'a-day', kind: 'RECORDED' })))
    expect(recorded.view.textContent).toContain('RECORDED a-day is loaded.')
  })

  it('is not there while no day is loaded', async () => {
    const { view } = await mount(() => Promise.resolve(status()))
    expect(view.textContent).toBe('')
  })

  it('leaves once for two presses, and says that the app restarts', async () => {
    const { view, engine } = await mount(() => Promise.resolve(status(PLAYED)))
    await act(async () => {
      button(view, 'Leave').click()
      button(view, 'Leave').click()
      await Promise.resolve()
    })
    expect(engine.leave).toHaveBeenCalledOnce()
    expect(view.textContent).toContain('closing and starting again')
    expect(button(view, 'Leave').disabled).toBe(true)
  })

  it('shows why Leave did nothing and keeps it pressable', async () => {
    const engine = fake()
    engine.leave.mockResolvedValue({ kind: 'refused', refusal: { reason_code: 'BUSY', message: 'not now', evidence: {} } })
    const { view } = await mount(() => Promise.resolve(status(PLAYED)), engine)
    await press(view, 'Leave')
    expect(view.querySelector('[role="alert"]')?.textContent).toBe('not now')
    expect(button(view, 'Leave').disabled).toBe(false)
  })

  it('asks again while the status does not come, and stops when it has', async () => {
    vi.useFakeTimers()
    const ask = vi.fn<() => Promise<Answer<SystemStatus>>>()
      .mockResolvedValueOnce({ kind: 'bridge_error', message: 'silent' })
      .mockResolvedValue(status(PLAYED))
    const { view } = await mount(ask)
    expect(view.textContent).toBe('')
    await act(async () => { await vi.advanceTimersByTimeAsync(ASK_AGAIN_MS) })
    expect(view.textContent).toContain('Sample day is loaded')
    await act(async () => { await vi.advanceTimersByTimeAsync(ASK_AGAIN_MS * 3) })
    expect(ask).toHaveBeenCalledTimes(2)
  })

  it('asks no more once the page has gone', async () => {
    vi.useFakeTimers()
    let answer: (value: Answer<SystemStatus>) => void = () => undefined
    const ask = vi.fn<() => Promise<Answer<SystemStatus>>>()
      .mockImplementation(() => new Promise((resolve) => { answer = resolve }))
    await mount(ask)
    // The answer comes after the page has gone.
    ends.splice(0).forEach((end) => { end() })
    answer({ kind: 'bridge_error', message: 'silent' })
    await vi.advanceTimersByTimeAsync(ASK_AGAIN_MS * 3)
    expect(ask).toHaveBeenCalledOnce()
  })
})
