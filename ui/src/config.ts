/**
 * Frontend configuration.
 *
 * REST and WebSocket calls use the page origin. On the mock (now) they are answered in the
 * browser by src/mock; from S4 the UI is served by the V2 engine on 127.0.0.1:8710.
 */
// Fallback base URLs (used only in SSR / non-browser contexts)
export const API_BASE_URL = import.meta.env.VITE_API_URL || 'http://127.0.0.1:8710'
export const WS_BASE_URL = import.meta.env.VITE_WS_URL || 'ws://127.0.0.1:8710'

// Build full API URL from the page origin
export function apiUrl(path: string): string {
  if (typeof window !== 'undefined') {
    return `${window.location.origin}${path}`
  }
  return `${API_BASE_URL}${path}`
}

// Build full WebSocket URL from the page origin
export function wsUrl(path: string): string {
  if (typeof window !== 'undefined') {
    const proto = window.location.protocol === 'https:' ? 'wss:' : 'ws:'
    return `${proto}//${window.location.host}${path}`
  }
  return `${WS_BASE_URL}${path}`
}
