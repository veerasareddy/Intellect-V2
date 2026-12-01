import { afterEach, describe, expect, it, vi } from 'vitest'
import { fetchAppVersion, probeServer, signIn } from './auth'

const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status })

function stubRoutes(routes: Record<string, () => Response | Promise<Response>>) {
  vi.stubGlobal('fetch', vi.fn((path: string) => {
    const route = routes[path]
    return route ? Promise.resolve(route()) : Promise.reject(new TypeError('offline'))
  }))
}

afterEach(() => { vi.unstubAllGlobals() })

describe('signIn', () => {
  it('maps the reply to a session and prefers the display name', async () => {
    stubRoutes({ '/api/auth/login': () => json({ token: 'abc', username: 'veera', display_name: 'Veera', telegram_setup_needed: true }) })
    const result = await signIn({ username: 'veera', password: 'x', environment: 'live' })
    expect(result).toEqual({ ok: true, data: { token: 'abc', username: 'Veera', environment: 'live', telegramSetupNeeded: true } })
  })

  it('passes a rejection message through', async () => {
    stubRoutes({ '/api/auth/login': () => json({ detail: 'Invalid username or password' }, 401) })
    const result = await signIn({ username: 'a', password: 'b', environment: 'paper' })
    expect(!result.ok && result.failure).toMatchObject({ kind: 'http', status: 401 })
  })
})

describe('probeServer', () => {
  it('is unreachable when the TWS status call cannot connect', async () => {
    stubRoutes({})
    expect(await probeServer()).toEqual({ reachable: false })
  })

  it('reads the active environment and open TWS ports', async () => {
    stubRoutes({
      '/api/config/meta': () => json({ data: { active_environment: 'live' } }),
      '/api/auth/tws-status': () => json({ data: { paper: false, live: true } }),
    })
    expect(await probeServer()).toEqual({ reachable: true, activeEnvironment: 'live', tws: { paper: false, live: true } })
  })

  it('stays reachable, with unknown ports, when TWS status answers with an error', async () => {
    stubRoutes({ '/api/auth/tws-status': () => json({ detail: 'boom' }, 500) })
    expect(await probeServer()).toEqual({ reachable: true, activeEnvironment: null, tws: null })
  })
})

describe('fetchAppVersion', () => {
  it('returns the reported version, or null when it cannot be read', async () => {
    stubRoutes({ '/api/system/app-version': () => json({ data: { version: 'v2.0 · mock engine' } }) })
    expect(await fetchAppVersion()).toBe('v2.0 · mock engine')
    stubRoutes({})
    expect(await fetchAppVersion()).toBeNull()
  })
})
