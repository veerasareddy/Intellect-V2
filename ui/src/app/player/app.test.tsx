// @vitest-environment jsdom
// The player as the app puts it together: the banner stays when a page breaks, and the topics of
// the player are left at sign-out.
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { act } from 'react'
import { createRoot } from 'react-dom/client'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { App } from '../App'
import { button, fake, LOADED, press, say } from './testKit'

const held = vi.hoisted((): { player: unknown; broken: boolean } => ({ player: null, broken: false }))

vi.mock('@/data/player', async (original) => ({ ...await original(), playerEngine: () => held.player }))
vi.mock('@/data/owner', async (original) => ({
  ...await original(),
  ownerEngine: () => ({
    status: () => Promise.resolve({ kind: 'answer', data: { data_state: 'READY' } }),
    logout: () => Promise.resolve({ kind: 'answer', data: { command_id: 'c' } }),
  }),
}))
vi.mock('@/features/login/EngineLogin', () => ({
  EngineLogin: ({ onSignedIn }: { onSignedIn: () => void }) => <button type="button" onClick={onSignedIn}>Sign in</button>,
}))
vi.mock('@/features/dashboard/DashboardPage', async () => {
  const { useShell } = await import('@/shared/shell')
  return {
    DashboardPage: () => {
      const shell = useShell()
      if (held.broken) throw new Error('broken page')
      return <button type="button" onClick={shell.signOut}>Sign out</button>
    },
  }
})

const ends: (() => void)[] = []
afterEach(() => {
  ends.splice(0).forEach((end) => { end() })
  held.broken = false
})

async function signedIn() {
  const engine = fake()
  held.player = engine
  const view = document.body.appendChild(document.createElement('div'))
  const root = createRoot(view)
  ends.push(() => { act(() => { root.unmount() }); view.remove() })
  await act(async () => {
    root.render(<QueryClientProvider client={new QueryClient()}><App /></QueryClientProvider>)
    await Promise.resolve()
  })
  await press(view, 'Sign in')
  return { view, engine }
}

describe('the player in the app', () => {
  it('keeps the banner and Leave when the page under it breaks', async () => {
    const quiet = vi.spyOn(console, 'error').mockImplementation(() => undefined)
    held.broken = true
    const { view, engine } = await signedIn()
    await say(engine, { loaded: LOADED })
    expect(view.textContent).toContain('This page stopped working.')
    expect(button(view, 'Leave').disabled).toBe(false)
    quiet.mockRestore()
  })

  it('leaves the topics player and events at sign-out', async () => {
    const { view, engine } = await signedIn()
    await say(engine, { loaded: LOADED })
    expect(engine.player.followed()).toBe(true)
    expect(engine.events.followed()).toBe(true)
    await press(view, 'Sign out')
    expect(engine.player.followed()).toBe(false)
    expect(engine.events.followed()).toBe(false)
  })
})
