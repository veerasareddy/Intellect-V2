/**
 * Elite-grade tests for the setPreferredInstrument client.
 *
 * The Manual Orders page tab IS the system's trade_preference switcher.
 * The client must translate every backend response shape into a clean
 * SwitchPreferredResult so the page never has to handle raw HTTP.
 *
 *  • 200 with status="switched"        → SwitchPreferredResult.switched
 *  • 200 with status="noop"             → SwitchPreferredResult.noop
 *  • 409 with detail.conflicts          → SwitchPreferredResult.confirm_required
 *  • 400 / 503 / network errors         → SwitchPreferredResult.error
 */
import { describe, it, expect, beforeEach, vi, afterEach } from 'vitest'
import { setPreferredInstrument } from '../services/manualOrdersApi'

const ENDPOINT = '/api/v2/manual/preferred-instrument'

function mockFetchResponse(opts: { status: number; body: any }): typeof globalThis.fetch {
  return vi.fn(async () => ({
    ok: opts.status >= 200 && opts.status < 300,
    status: opts.status,
    json: async () => opts.body,
  }) as unknown as Response)
}

describe('setPreferredInstrument', () => {
  let originalFetch: typeof globalThis.fetch
  beforeEach(() => { originalFetch = globalThis.fetch })
  afterEach(() => { globalThis.fetch = originalFetch })

  it('happy path: returns switched payload from 200 response', async () => {
    globalThis.fetch = mockFetchResponse({
      status: 200,
      body: {
        status: 'switched',
        instrument: 'SPX',
        previous: 'ES',
        warmup_seconds_estimate: 25,
        conflicts: { positions: [], working_orders: [] },
        message: 'Switched preferred instrument to SPX. Greeks warming...',
      },
    })

    const result = await setPreferredInstrument('SPX')

    expect(result.status).toBe('switched')
    expect(result.instrument).toBe('SPX')
    expect(result.previous).toBe('ES')
    expect(result.warmup_seconds_estimate).toBe(25)
  })

  it('idempotent: returns noop when backend confirms same symbol', async () => {
    globalThis.fetch = mockFetchResponse({
      status: 200,
      body: { status: 'noop', instrument: 'ES', previous: 'ES', message: 'Already on ES' },
    })

    const result = await setPreferredInstrument('ES')
    expect(result.status).toBe('noop')
  })

  it('409 with conflicts: maps to confirm_required', async () => {
    globalThis.fetch = mockFetchResponse({
      status: 409,
      body: {
        detail: {
          status: 'confirm_required',
          instrument: 'SPX',
          previous: 'ES',
          conflicts: {
            positions: [{ con_id: 12345, symbol: 'ES', strike: 5200, right: 'C', quantity: 1 }],
            working_orders: [],
          },
          message: 'Switching from ES to SPX will leave 1 position(s) without a live chain view.',
        },
      },
    })

    const result = await setPreferredInstrument('SPX')

    expect(result.status).toBe('confirm_required')
    expect(result.previous).toBe('ES')
    expect(result.conflicts?.positions).toHaveLength(1)
    expect(result.conflicts?.positions[0].con_id).toBe(12345)
    expect(result.message).toContain('SPX')
  })

  it('confirm=true is forwarded in the body', async () => {
    const fetchMock = mockFetchResponse({
      status: 200,
      body: { status: 'switched', instrument: 'SPX', previous: 'ES', warmup_seconds_estimate: 25 },
    })
    globalThis.fetch = fetchMock

    await setPreferredInstrument('SPX', true)

    expect(fetchMock).toHaveBeenCalledWith(
      ENDPOINT,
      expect.objectContaining({
        method: 'POST',
        body: JSON.stringify({ instrument: 'SPX', confirm: true }),
      }),
    )
  })

  it('confirm defaults to false', async () => {
    const fetchMock = mockFetchResponse({
      status: 200,
      body: { status: 'switched', instrument: 'SPX', previous: 'ES', warmup_seconds_estimate: 25 },
    })
    globalThis.fetch = fetchMock

    await setPreferredInstrument('SPX')

    const body = JSON.parse((fetchMock as any).mock.calls[0][1].body)
    expect(body.confirm).toBe(false)
  })

  it('400 with string detail: maps to error', async () => {
    globalThis.fetch = mockFetchResponse({
      status: 400,
      body: { detail: "Unsupported instrument: 'AAPL'." },
    })

    const result = await setPreferredInstrument('AAPL')
    expect(result.status).toBe('error')
    expect(result.message).toContain('Unsupported')
  })

  it('503 with object detail: maps to error using message field', async () => {
    globalThis.fetch = mockFetchResponse({
      status: 503,
      body: { detail: { status: 'error', message: 'Config service not available' } },
    })

    const result = await setPreferredInstrument('SPX')
    expect(result.status).toBe('error')
    expect(result.message).toBe('Config service not available')
  })

  it('network error: maps to error without throwing', async () => {
    globalThis.fetch = vi.fn(async () => {
      throw new Error('ECONNREFUSED')
    }) as any

    const result = await setPreferredInstrument('SPX')
    expect(result.status).toBe('error')
    expect(result.message).toContain('ECONNREFUSED')
  })

  it('malformed response body: still returns a typed error', async () => {
    globalThis.fetch = vi.fn(async () => ({
      ok: false,
      status: 500,
      json: async () => { throw new Error('not json') },
    }) as unknown as Response) as any

    const result = await setPreferredInstrument('SPX')
    expect(result.status).toBe('error')
  })

  it('always returns the requested instrument for UI rollback', async () => {
    // Even on error, the result.instrument must be the symbol the caller asked
    // for, so the page can revert local UI state cleanly.
    globalThis.fetch = mockFetchResponse({ status: 503, body: { detail: 'broken' } })
    const result = await setPreferredInstrument('SPY')
    expect(result.instrument).toBe('SPY')
  })
})

describe('setPreferredInstrument — endpoint contract', () => {
  let originalFetch: typeof globalThis.fetch
  beforeEach(() => { originalFetch = globalThis.fetch })
  afterEach(() => { globalThis.fetch = originalFetch })

  it('uses POST with correct content-type and path', async () => {
    const fetchMock = mockFetchResponse({
      status: 200,
      body: { status: 'switched', instrument: 'SPX' },
    })
    globalThis.fetch = fetchMock

    await setPreferredInstrument('SPX')

    expect(fetchMock).toHaveBeenCalledWith(ENDPOINT, expect.objectContaining({
      method: 'POST',
      headers: expect.objectContaining({ 'Content-Type': 'application/json' }),
    }))
  })

  it('serialises body as canonical JSON {instrument, confirm}', async () => {
    const fetchMock = mockFetchResponse({
      status: 200,
      body: { status: 'switched', instrument: 'SPX' },
    })
    globalThis.fetch = fetchMock

    await setPreferredInstrument('SPX', true)

    const body = JSON.parse((fetchMock as any).mock.calls[0][1].body)
    expect(Object.keys(body).sort()).toEqual(['confirm', 'instrument'])
    expect(body.instrument).toBe('SPX')
    expect(body.confirm).toBe(true)
  })
})
