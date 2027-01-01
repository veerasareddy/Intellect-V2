// @vitest-environment jsdom
// What follows the sign-in (25 §2, ADR-0063): the list when `system.status` says that it is due, the pages
// otherwise. The page asks and follows; it keeps no fact of its own about the list.
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { Answer } from '@/data/bridge'
import type { OwnerEngine } from '@/data/owner'
import { SetupGate } from './SetupGate'
Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })
vi.mock('@/data/studioEngine', () => ({ studioEngine: () => null }))
vi.mock('@/data/mode', () => {
  const held = { data: null, current: false, problem: null }
  return { modeCopy: () => ({ get: () => held, subscribe: () => () => undefined, retry: () => undefined }) }
})
type Status = Awaited<ReturnType<OwnerEngine['status']>>
const ready = (setupDue: boolean): Status => ({ kind: 'answer', data: { data_state: 'READY', owner: { state: 'PRESENT', earlier_install: false, setup_due: setupDue } } })
const finish = vi.fn<OwnerEngine['finishSetup']>()
let container: HTMLElement
let root: Root
beforeEach(() => {
  finish.mockReset()
  finish.mockResolvedValue({ kind: 'answer', data: { command_id: 'c' } } satisfies Answer<{ command_id: string }>)
  container = document.createElement('div')
  document.body.append(container)
  root = createRoot(container)
})
afterEach(() => {
  act(() => { root.unmount() })
  container.remove()
})
const settle = () => new Promise((resolve) => { setTimeout(resolve) })
async function show(status: Status): Promise<void> {
  const engine = { status: () => Promise.resolve(status), finishSetup: finish } as unknown as OwnerEngine
  act(() => { root.render(<SetupGate engine={engine}><p>the pages</p></SetupGate>) })
  await act(settle)
}
const heading = () => container.querySelector('h1')?.textContent
describe('what follows the sign-in', () => {
  it('waits for the engine before it shows anything else', () => {
    const engine = { status: () => new Promise<Status>(() => undefined) } as unknown as OwnerEngine
    act(() => { root.render(<SetupGate engine={engine}><p>the pages</p></SetupGate>) })
    expect(container.textContent).toBe('Opening Intellect…')
  })
  it('shows the list when the engine says it is due', async () => {
    await show(ready(true))
    expect(heading()).toBe('Set up Intellect')
    expect(container.textContent).not.toContain('the pages')
  })
  it('shows the pages when the engine says it is not due', async () => {
    await show(ready(false))
    expect(heading()).toBeUndefined()
    expect(container.textContent).toBe('the pages')
  })
  it.each([
    ['says nothing about the owner', { kind: 'answer', data: { data_state: 'READY' } } satisfies Status],
    ['refuses', { kind: 'refused', refusal: { reason_code: 'NOT_LOGGED_IN', message: 'm', evidence: {} } } satisfies Status],
    ['gives no answer', { kind: 'bridge_error', message: 'The engine did not answer' } satisfies Status],
  ])('shows the pages when the engine %s', async (_name, status) => {
    await show(status)
    expect(container.textContent).toBe('the pages')
  })
  it('goes on to the pages once the engine has accepted "Go to the Dashboard"', async () => {
    await show(ready(true))
    const go = [...container.querySelectorAll('button')].find((b) => b.textContent === 'Go to the Dashboard')
    await act(async () => { go?.click(); await settle() })
    expect(finish).toHaveBeenCalledWith(true)
    expect(container.textContent).toBe('the pages')
  })
})
