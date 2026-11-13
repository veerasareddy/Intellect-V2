/**
 * Frontend Configuration
 * 
 * API endpoints point to the embedded FastAPI backend on port 8000.
 * main.py runs the trading system AND the FastAPI server with live runtime handles.
 *
 * In dev mode (Vite on :5173), both REST and WebSocket go through the Vite
 * proxy so there are no cross-origin issues.  In production the frontend is
 * served by the same FastAPI process on :8000.
 */

// Fallback base URLs (used only in SSR / non-browser contexts)
export const API_BASE_URL = import.meta.env.VITE_API_URL || 'http://localhost:8000'
export const WS_BASE_URL = import.meta.env.VITE_WS_URL || 'ws://localhost:8000'

// Build full API URL — use page origin so Vite proxy works in dev
export function apiUrl(path: string): string {
  if (typeof window !== 'undefined') {
    return `${window.location.origin}${path}`
  }
  return `${API_BASE_URL}${path}`
}

// Build full WebSocket URL — use page origin so Vite proxy works in dev
export function wsUrl(path: string): string {
  if (typeof window !== 'undefined') {
    const proto = window.location.protocol === 'https:' ? 'wss:' : 'ws:'
    return `${proto}//${window.location.host}${path}`
  }
  return `${WS_BASE_URL}${path}`
}
