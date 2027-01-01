// @vitest-environment jsdom
// A status without an owner: there is nothing to sign in to yet.
import { act } from 'react'
import { createRoot } from 'react-dom/client'
import { afterEach, describe, expect, it, vi } from 'vitest'
import type { SystemStatus } from '@/contract/types'
import type { OwnerEngine } from '@/data/owner'
import { EngineLogin } from './EngineLogin'

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })

const ends: (() => void)[] = []
afterEach(() => { ends.splice(0).forEach((end) => { end() }) })

async function mount(data: SystemStatus) {
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(null) // the backdrop; jsdom draws nothing
  const engine = {
    status: () => Promise.resolve({ kind: 'answer', data }),
    version: () => new Promise<never>(() => undefined),
  } as unknown as OwnerEngine
  const container = document.body.appendChild(document.createElement('div'))
  const root = createRoot(container)
  ends.push(() => { act(() => { root.unmount() }); container.remove() })
  await act(async () => { root.render(<EngineLogin engine={engine} notice={null} leaving={null} onSignedIn={vi.fn()} />); await Promise.resolve() })
  return container
}

describe.each<[string, SystemStatus]>([
  ['with no owner', { data_state: 'READY' }],
  ['before the data is ready', { data_state: 'CHECKING', owner: { state: 'PRESENT', earlier_install: false, setup_due: false } }],
])('the sign-in card %s', (_name, data) => {
  it('asks for nothing to be typed, and says to wait', async () => {
    const container = await mount(data)
    expect(container.querySelectorAll('input')).toHaveLength(0)
    expect(container.textContent).toContain('Intellect is checking its records.')
  })
})
