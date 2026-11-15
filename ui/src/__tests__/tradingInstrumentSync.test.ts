/**
 * Regression: the Options page always showed ES.
 *
 * fetchPreferredInstrument() returns { instrument, active_instrument } since
 * 2026-09-30, but the Options page's 3s sync tested `typeof pref === 'string'`,
 * so it never applied the backend's instrument and the page stayed on whatever
 * the browser had cached. Separately, when the backend was unreachable the
 * client returned a hard-coded ES, which pages then cached as the user's choice.
 */
import { describe, it, expect, beforeEach, afterEach, vi } from 'vitest'
import { syncTradingInstrument, PREFERRED_INSTRUMENT_KEY } from '../utils/tradingInstrument'

function stubStorage(initial: Record<string, string> = {}) {
  const store: Record<string, string> = { ...initial }
  ;(globalThis as any).localStorage = {
    getItem: (k: string) => (k in store ? store[k] : null),
    setItem: (k: string, v: string) => { store[k] = String(v) },
    removeItem: (k: string) => { delete store[k] },
  }
  return store
}

function serverSays(body: unknown, status = 200) {
  globalThis.fetch = vi.fn(async () => ({
    ok: status >= 200 && status < 300,
    status,
    json: async () => body,
  }) as unknown as Response)
}

describe('syncTradingInstrument', () => {
  let originalFetch: typeof globalThis.fetch
  beforeEach(() => { originalFetch = globalThis.fetch })
  afterEach(() => { globalThis.fetch = originalFetch })

  it('applies the backend instrument even when the browser cached ES', async () => {
    const store = stubStorage({ [PREFERRED_INSTRUMENT_KEY]: 'ES' })
    serverSays({ instrument: 'NQ', active_instrument: 'NQ' })
    const apply = vi.fn()

    await syncTradingInstrument(apply)

    expect(apply).toHaveBeenCalledWith('NQ')
    expect(store[PREFERRED_INSTRUMENT_KEY]).toBe('NQ')
  })

  it('follows the configured instrument, the same field the Manual page tab uses', async () => {
    stubStorage()
    // Outside RTH the engine may target ES while SPX is configured.
    serverSays({ instrument: 'SPX', active_instrument: 'ES' })
    const apply = vi.fn()

    await syncTradingInstrument(apply)

    expect(apply).toHaveBeenCalledWith('SPX')
  })

  it('keeps the current instrument when the backend is unreachable — never invents ES', async () => {
    const store = stubStorage({ [PREFERRED_INSTRUMENT_KEY]: 'NQ' })
    globalThis.fetch = vi.fn(async () => { throw new TypeError('Failed to fetch') }) as any
    const apply = vi.fn()

    await syncTradingInstrument(apply)

    expect(apply).not.toHaveBeenCalled()
    expect(store[PREFERRED_INSTRUMENT_KEY]).toBe('NQ')
  })

  it('keeps the current instrument on a non-OK response', async () => {
    const store = stubStorage({ [PREFERRED_INSTRUMENT_KEY]: 'SPX' })
    serverSays({ detail: 'starting' }, 503)
    const apply = vi.fn()

    await syncTradingInstrument(apply)

    expect(apply).not.toHaveBeenCalled()
    expect(store[PREFERRED_INSTRUMENT_KEY]).toBe('SPX')
  })
})
