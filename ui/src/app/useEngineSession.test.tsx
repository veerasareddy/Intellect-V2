// @vitest-environment jsdom
// What the end of a session leaves behind: nothing that was read in it.
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { act } from 'react'
import { createRoot } from 'react-dom/client'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { createBridge, type Transport } from '@/data/bridge'
import type { OwnerEngine } from '@/data/owner'
import { useEngineSession } from './useEngineSession'

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })

const roots: (() => void)[] = []
afterEach(() => { roots.splice(0).forEach((end) => { end() }) })

/** The hook, mounted on a cache that already holds a value read in the session. */
function session(logout: OwnerEngine['logout']) {
  const queries = new QueryClient()
  let now: ReturnType<typeof useEngineSession> | undefined
  const engine = { logout } as OwnerEngine
  function Probe() {
    now = useEngineSession(engine)
    return null
  }
  const root = createRoot(document.createElement('div'))
  roots.push(() => { act(() => { root.unmount() }) })
  act(() => { root.render(<QueryClientProvider client={queries}><Probe /></QueryClientProvider>) })
  const held = () => queries.getQueryData(['read'])
  const signIn = () => {
    act(() => { now?.open() })
    queries.setQueryData(['read'], 'in this session')
  }
  return { get: () => now, held, signIn }
}

const never = () => new Promise<never>(() => undefined)

describe('the end of a session', () => {
  it('empties what was read at the press of Sign out, before the engine has answered', () => {
    const { get, held, signIn } = session(never)
    signIn()
    act(() => { get()?.signOut() })
    expect(held()).toBeUndefined()
    expect(get()?.signedIn).toBe(false)
    expect(get()?.leaving).toBe('asking')
  })

  it('empties what was read when a call finds the session over', async () => {
    const { get, held, signIn } = session(never)
    signIn()
    const transport: Transport = {
      invoke: () => Promise.resolve({ reason_code: 'NOT_LOGGED_IN', message: 'locked', evidence: {} }),
      channel: () => null,
      now: () => 0,
      randomBytes: (length) => new Uint8Array(length),
    }
    const bridge = createBridge(transport)
    await act(async () => { await bridge.command('session.logout', {}, vi.fn() as never).send() })
    expect(held()).toBeUndefined()
    expect(get()?.signedIn).toBe(false)
    expect(get()?.notice).toBe('locked')
  })
})
