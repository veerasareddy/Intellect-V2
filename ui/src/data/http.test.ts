import { afterEach, describe, expect, it, vi } from 'vitest'
import { z } from 'zod'
import { deleteJson, getJson, patchJson, postJson, putJson } from './http'

const schema = z.object({ value: z.number() })
const reply = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status })

afterEach(() => { vi.unstubAllGlobals() })

describe('http client', () => {
  it('returns validated data', async () => {
    vi.stubGlobal('fetch', vi.fn(() => Promise.resolve(reply({ value: 7 }))))
    expect(await getJson('/x', schema)).toEqual({ ok: true, data: { value: 7 } })
  })

  it('reports a network failure as a value, not an exception', async () => {
    vi.stubGlobal('fetch', vi.fn(() => Promise.reject(new TypeError('down'))))
    expect(await getJson('/x', schema)).toEqual({ ok: false, failure: { kind: 'network' } })
  })

  it('rejects a reply that does not match the schema', async () => {
    vi.stubGlobal('fetch', vi.fn(() => Promise.resolve(reply({ value: 'seven' }))))
    const result = await getJson('/x', schema)
    expect(result.ok).toBe(false)
    expect(!result.ok && result.failure.kind).toBe('invalid')
  })

  it.each([
    [{ detail: 'Invalid username or password' }, 'Invalid username or password'],
    [{ detail: { message: 'Account locked' } }, 'Account locked'],
    [{ message: 'Try later' }, 'Try later'],
  ])('reads the server message from %j', async (body, expected) => {
    vi.stubGlobal('fetch', vi.fn(() => Promise.resolve(reply(body, 401))))
    const result = await postJson('/x', {}, schema)
    expect(!result.ok && result.failure).toEqual({ kind: 'http', status: 401, message: expected })
  })

  it('sends JSON in a POST', async () => {
    const calls: (RequestInit | undefined)[] = []
    vi.stubGlobal('fetch', vi.fn((_path: string, init?: RequestInit) => { calls.push(init); return Promise.resolve(reply({ value: 1 })) }))
    await postJson('/x', { a: 1 }, schema)
    const init = calls[0]
    expect(init?.method).toBe('POST')
    expect(init?.body).toBe('{"a":1}')
  })
  it('carries the reason code of a refusal beside its message', async () => {
    vi.stubGlobal('fetch', vi.fn(() => Promise.resolve(reply({ reason_code: 'ORDER_NOT_FOUND', message: 'unknown order', evidence: {} }, 404))))
    expect(await getJson('/x', schema)).toEqual({ ok: false, failure: { kind: 'http', status: 404, message: 'unknown order', reasonCode: 'ORDER_NOT_FOUND', evidence: {} } })
  })
  it('carries the evidence of a refusal, so a screen can list what is in the way', async () => {
    vi.stubGlobal('fetch', vi.fn(() => Promise.resolve(reply({ reason_code: 'SWITCH_CONFLICT', message: 'Open exposure on SPX', evidence: { previous: 'SPX', working_orders: 2 } }, 409))))
    const result = await putJson('/x', {}, schema)
    expect(!result.ok && result.failure.kind === 'http' && result.failure.evidence).toEqual({ previous: 'SPX', working_orders: 2 })
  })
  it.each([['PUT', putJson], ['PATCH', patchJson], ['POST', postJson]] as const)('sends a %s with a JSON body', async (verb, send) => {
    const fetchMock = vi.fn(() => Promise.resolve(reply({ value: 1 })))
    vi.stubGlobal('fetch', fetchMock)
    await send('/x', { a: 1 }, schema)
    expect(fetchMock).toHaveBeenCalledWith('/x', expect.objectContaining({ method: verb, body: '{"a":1}' }))
  })
  it('sends a DELETE with no body', async () => {
    const fetchMock = vi.fn(() => Promise.resolve(reply({ value: 1 })))
    vi.stubGlobal('fetch', fetchMock)
    await deleteJson('/x', schema)
    expect(fetchMock).toHaveBeenCalledWith('/x', { method: 'DELETE' })
  })
})
