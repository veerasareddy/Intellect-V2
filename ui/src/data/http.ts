// The only place the UI calls fetch. Every response is validated against a schema, so the rest of
// the app only ever sees data of the shape it declared. Failures are values, not exceptions.
import { z } from 'zod'

export type ApiFailure =
  | { readonly kind: 'network' }
  | { readonly kind: 'http'; readonly status: number; readonly message: string; readonly reasonCode?: string; readonly evidence?: Readonly<Record<string, unknown>> }
  | { readonly kind: 'invalid'; readonly message: string }

export type ApiResult<T> =
  | { readonly ok: true; readonly data: T }
  | { readonly ok: false; readonly failure: ApiFailure }

const errorBody = z.object({
  detail: z.union([z.string(), z.object({ message: z.string() })]).optional(),
  message: z.string().optional(),
  reason_code: z.string().optional(),
  evidence: z.record(z.string(), z.unknown()).optional(),
})

function messageFrom(body: unknown, fallback: string): string {
  const parsed = errorBody.safeParse(body)
  if (!parsed.success) return fallback
  const { detail, message } = parsed.data
  if (typeof detail === 'string') return detail
  return detail?.message ?? message ?? fallback
}

/** The engine's machine-readable reason for a refusal (REQ-API-001) and the evidence behind it, when the reply carries them. */
function reasonFrom(body: unknown): { reasonCode?: string; evidence?: Readonly<Record<string, unknown>> } {
  const parsed = errorBody.safeParse(body)
  if (!parsed.success) return {}
  const { reason_code: reasonCode, evidence } = parsed.data
  return { ...(reasonCode === undefined ? {} : { reasonCode }), ...(evidence === undefined ? {} : { evidence }) }
}
async function readJson(response: Response): Promise<unknown> {
  try {
    return await response.json()
  } catch {
    return null
  }
}

async function request<T>(path: string, schema: z.ZodType<T>, init: RequestInit): Promise<ApiResult<T>> {
  let response: Response
  try {
    response = await fetch(path, init)
  } catch {
    return { ok: false, failure: { kind: 'network' } }
  }
  const body = await readJson(response)
  if (!response.ok) {
    return { ok: false, failure: { kind: 'http', status: response.status, message: messageFrom(body, response.statusText), ...reasonFrom(body) } }
  }
  const parsed = schema.safeParse(body)
  if (!parsed.success) {
    return { ok: false, failure: { kind: 'invalid', message: parsed.error.message } }
  }
  return { ok: true, data: parsed.data }
}

interface GetOptions {
  readonly timeoutMs?: number
}

export function getJson<T>(path: string, schema: z.ZodType<T>, options: GetOptions = {}): Promise<ApiResult<T>> {
  const init: RequestInit = options.timeoutMs === undefined ? {} : { signal: AbortSignal.timeout(options.timeoutMs) }
  return request(path, schema, init)
}

type Verb = 'POST' | 'PUT' | 'PATCH' | 'DELETE'
function send<T>(method: Verb, path: string, body: unknown, schema: z.ZodType<T>): Promise<ApiResult<T>> {
  return request(path, schema, {
    method,
    ...(body === undefined ? {} : { headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) }),
  })
}
export const postJson = <T>(path: string, body: unknown, schema: z.ZodType<T>): Promise<ApiResult<T>> => send('POST', path, body, schema)
export const putJson = <T>(path: string, body: unknown, schema: z.ZodType<T>): Promise<ApiResult<T>> => send('PUT', path, body, schema)
export const patchJson = <T>(path: string, body: unknown, schema: z.ZodType<T>): Promise<ApiResult<T>> => send('PATCH', path, body, schema)
export const deleteJson = <T>(path: string, schema: z.ZodType<T>): Promise<ApiResult<T>> => send('DELETE', path, undefined, schema)
