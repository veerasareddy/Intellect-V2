// Installs the V2 mock backend inside the browser, before the V1 app loads.
// - fetch('/api/…')        → routes.ts handler, answered from the V2 MockEngine
// - new WebSocket('/ws/…') → FakeSocket fed by streams.ts
// - new EventSource(…)     → closed immediately (not used by the kept pages)
// Anything that is not same-origin static content is refused, so this UI can never reach
// the V1 backend on :8000 or any other host. window.__mockMissing lists unanswered routes.
import { handle } from './routes'
import { openStream } from './streams'

declare global { interface Window { __mockMissing: string[]; __intellectBlocked: string[]; __mock: true } }

window.__mock = true
window.__mockMissing = []
window.__intellectBlocked = []

const realFetch = window.fetch.bind(window)
const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status, headers: { 'Content-Type': 'application/json' } })

function pathOf(input: RequestInfo | URL): URL {
  const raw = typeof input === 'string' ? input : input instanceof URL ? input.href : input.url
  return new URL(raw, window.location.href)
}

window.fetch = async (input: RequestInfo | URL, init?: RequestInit) => {
  const u = pathOf(input)
  const sameOrigin = u.origin === window.location.origin
  if (sameOrigin && u.pathname.startsWith('/api/')) {
    const method = (init?.method ?? (input instanceof Request ? input.method : 'GET')).toUpperCase()
    let body: unknown = undefined
    try { body = init?.body ? JSON.parse(String(init.body)) : undefined } catch { body = init?.body }
    const r = handle(method, u.pathname, u.searchParams, body)
    if (r === undefined) {
      const key = `${method} ${u.pathname}`
      if (!window.__mockMissing.includes(key)) window.__mockMissing.push(key)
      return json({ status: 'error', error: 'MOCK_ROUTE_NOT_IMPLEMENTED', detail: key }, 404)
    }
    await new Promise((res) => setTimeout(res, 15))
    return json(r.body, r.status ?? 200)
  }
  if (sameOrigin && !u.pathname.startsWith('/ws')) return realFetch(input, init) // Vite assets
  window.__intellectBlocked.push(u.href)
  return Promise.reject(new TypeError(`Blocked by mock network guard: ${u.href}`))
}

class FakeSocket extends EventTarget {
  static readonly CONNECTING = 0; static readonly OPEN = 1; static readonly CLOSING = 2; static readonly CLOSED = 3
  readonly CONNECTING = 0; readonly OPEN = 1; readonly CLOSING = 2; readonly CLOSED = 3
  readyState = 0
  url: string
  protocol = ''; extensions = ''; bufferedAmount = 0; binaryType: BinaryType = 'blob'
  onopen: ((e: Event) => void) | null = null
  onmessage: ((e: MessageEvent) => void) | null = null
  onclose: ((e: CloseEvent) => void) | null = null
  onerror: ((e: Event) => void) | null = null
  private stop: (() => void) | null = null
  private inbox: { last?: Record<string, unknown> } = {}
  constructor(url: string | URL) {
    super()
    this.url = String(url)
    const u = new URL(this.url, window.location.href)
    setTimeout(() => {
      if (this.readyState !== 0) return
      this.readyState = 1
      const ev = new Event('open'); this.onopen?.(ev); this.dispatchEvent(ev)
      this.stop = openStream(u.pathname, u.searchParams, (data) => {
        if (this.readyState !== 1) return
        const m = new MessageEvent('message', { data: JSON.stringify(data) }); this.onmessage?.(m); this.dispatchEvent(m)
      }, (path) => { const key = `WS ${path}`; if (!window.__mockMissing.includes(key)) window.__mockMissing.push(key) }, this.inbox)
    }, 10)
  }
  send(data: unknown) { try { const m = JSON.parse(String(data)); if (m && typeof m === 'object') this.inbox.last = m } catch { /* non-JSON keepalive */ } }
  close() {
    if (this.readyState >= 2) return
    this.readyState = 3; this.stop?.()
    const ev = new CloseEvent('close', { code: 1000, wasClean: true }); this.onclose?.(ev); this.dispatchEvent(ev)
  }
}
window.WebSocket = FakeSocket as unknown as typeof WebSocket

class FakeEventSource extends EventTarget {
  readyState = 2; url: string; withCredentials = false
  onopen = null; onmessage = null; onerror: ((e: Event) => void) | null = null
  constructor(url: string | URL) { super(); this.url = String(url); setTimeout(() => this.onerror?.(new Event('error')), 10) }
  close() { this.readyState = 2 }
}
window.EventSource = FakeEventSource as unknown as typeof EventSource
