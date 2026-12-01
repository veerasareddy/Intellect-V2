import { describe, expect, it } from 'vitest'
import { SESSION_MS, clearSession, loadSession, saveSession, type Session } from './session'

function memoryStore() {
  const map = new Map<string, string>()
  return {
    getItem: (k: string) => map.get(k) ?? null,
    setItem: (k: string, v: string) => { map.set(k, v) },
    removeItem: (k: string) => { map.delete(k) },
    size: () => map.size,
  }
}

const session: Session = { token: 't0k3n', username: 'Veera', environment: 'live', telegramSetupNeeded: true }

describe('session storage', () => {
  it('returns nothing when nobody has signed in', () => {
    expect(loadSession(0, memoryStore())).toBeNull()
  })

  it('round-trips a saved session', () => {
    const store = memoryStore()
    saveSession(session, 1000, store)
    expect(loadSession(2000, store)).toEqual(session)
  })

  it('expires after twelve hours and erases everything it stored', () => {
    const store = memoryStore()
    saveSession(session, 1000, store)
    expect(loadSession(1000 + SESSION_MS, store)).not.toBeNull()
    expect(loadSession(1000 + SESSION_MS + 1, store)).toBeNull()
    expect(store.size()).toBe(0)
  })

  it('forgets the Telegram reminder when a later session does not need it', () => {
    const store = memoryStore()
    saveSession(session, 0, store)
    saveSession({ ...session, telegramSetupNeeded: false }, 0, store)
    expect(loadSession(1, store)?.telegramSetupNeeded).toBe(false)
  })

  it('clears every key on sign out', () => {
    const store = memoryStore()
    saveSession(session, 0, store)
    clearSession(store)
    expect(store.size()).toBe(0)
  })

  it('treats a missing or unavailable store as signed out', () => {
    expect(loadSession(0, null)).toBeNull()
  })
})
