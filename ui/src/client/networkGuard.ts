// Network guard (REQ-MOCK-001, REQ-UI-028): the Phase 1 prototype may only talk to its own
// local dev server. Any other request throws and is recorded so tests can assert zero.
const ALLOWED_HOSTS = new Set(['127.0.0.1', 'localhost'])
export const blockedRequests: string[] = []

function allowed(url: string): boolean {
  try {
    const u = new URL(url, window.location.href)
    return (u.protocol === 'http:' || u.protocol === 'https:' || u.protocol === 'ws:' || u.protocol === 'blob:' || u.protocol === 'data:') && (ALLOWED_HOSTS.has(u.hostname) || u.protocol === 'blob:' || u.protocol === 'data:')
  } catch { return false }
}

export function installNetworkGuard() {
  const realFetch = window.fetch.bind(window)
  window.fetch = (input: RequestInfo | URL, init?: RequestInit) => {
    const url = typeof input === 'string' ? input : input instanceof URL ? input.href : input.url
    if (!allowed(url)) { blockedRequests.push(url); return Promise.reject(new Error(`Blocked by network guard: ${url}`)) }
    return realFetch(input, init)
  }
  const RealWS = window.WebSocket
  window.WebSocket = class extends RealWS {
    constructor(url: string | URL, protocols?: string | string[]) {
      if (!allowed(String(url))) { blockedRequests.push(String(url)); throw new Error(`Blocked by network guard: ${String(url)}`) }
      super(url, protocols)
    }
  } as typeof WebSocket
  ;(window as unknown as { __intellectBlocked: string[] }).__intellectBlocked = blockedRequests
}
