/**
 * Regression: the Manual page opened on the wrong instrument and loaded its
 * ladder + Moxy data before correcting itself (2026-10-26: ES requests on an
 * SPX session). The first-paint instrument was read from localStorage ONCE,
 * when the module was imported, so every later visit in the same tab used
 * whatever was cached when the bundle loaded.
 */
import { describe, it, expect, vi, beforeAll } from 'vitest'

const store = new Map<string, string>()
vi.stubGlobal('localStorage', {
  getItem: (k: string) => store.get(k) ?? null,
  setItem: (k: string, v: string) => { store.set(k, v) },
  removeItem: (k: string) => { store.delete(k) },
})

let makeInitialState: () => { symbol: string }

beforeAll(async () => {
  store.set('intellect_preferred_instrument', 'ES')
  makeInitialState = (await import('../pages/ManualOrdersPage')).makeInitialState
})

describe('Manual page first-paint instrument', () => {
  it('is read at mount time, not frozen at import', () => {
    expect(makeInitialState().symbol).toBe('ES')
    store.set('intellect_preferred_instrument', 'SPX')   // switched later (another page / tab)
    expect(makeInitialState().symbol).toBe('SPX')
  })
})
