/**
 * Regression: every page opened duplicate WebSockets to the same stream
 * (measured in Chrome, 2026-10-26). Manual Orders had two /ws/orders sockets
 * (positions panel + the app-wide trade-sound channel), Positions had two as
 * well, each one a full ~orders payload build and push on the server.
 *
 * Channels are a subscription API; the physical socket is now one per path,
 * fanned out to every subscriber, closed when the last one leaves.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

class FakeWebSocket {
  static instances: FakeWebSocket[] = []
  url: string
  readyState = 0
  onopen: (() => void) | null = null
  onmessage: ((ev: { data: string }) => void) | null = null
  onerror: (() => void) | null = null
  onclose: (() => void) | null = null
  closed = false
  constructor(url: string) { this.url = url; FakeWebSocket.instances.push(this) }
  accept() { this.readyState = 1; this.onopen?.() }
  deliver(p: unknown) { this.onmessage?.({ data: JSON.stringify(p) }) }
  drop() { this.readyState = 3; this.closed = true; this.onclose?.() }
  close() { this.closed = true; this.readyState = 3 }
  static live(path: string) { return FakeWebSocket.instances.filter(w => !w.closed && w.url.endsWith(path)) }
}

let wsManager: typeof import('../live/wsManager').wsManager

beforeEach(async () => {
  vi.useFakeTimers()
  FakeWebSocket.instances = []
  vi.stubGlobal('WebSocket', FakeWebSocket as unknown as typeof WebSocket)
  vi.stubGlobal('window', {
    location: { origin: 'http://localhost:8000', protocol: 'http:', host: 'localhost:8000' },
    addEventListener: () => {},
  })
  vi.resetModules()
  wsManager = (await import('../live/wsManager')).wsManager
})

afterEach(() => {
  wsManager.closeAll()
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

describe('one socket per path', () => {
  it('two channels on the same path share one socket and both get every message', () => {
    const a: unknown[] = [], b: unknown[] = []
    wsManager.open('panel', { path: '/ws/orders', onMessage: m => a.push(m) })
    wsManager.open('sounds', { path: '/ws/orders', onMessage: m => b.push(m) })
    expect(FakeWebSocket.live('/ws/orders')).toHaveLength(1)
    const ws = FakeWebSocket.live('/ws/orders')[0]
    ws.accept()
    expect(wsManager.getState('panel')).toBe('connected')
    expect(wsManager.getState('sounds')).toBe('connected')
    ws.deliver({ n: 1 })
    expect(a).toEqual([{ n: 1 }])
    expect(b).toEqual([{ n: 1 }])
  })

  it('the socket stays while any subscriber remains and closes with the last', () => {
    const dPanel = wsManager.open('panel', { path: '/ws/orders', onMessage: () => {} })
    const dSounds = wsManager.open('sounds', { path: '/ws/orders', onMessage: () => {} })
    const ws = FakeWebSocket.live('/ws/orders')[0]
    ws.accept()
    dPanel()
    expect(ws.closed).toBe(false)
    expect(wsManager.getState('panel')).toBe('disconnected')
    dSounds()
    expect(ws.closed).toBe(true)
  })

  it('a drop reconnects once for all subscribers', () => {
    const states: string[] = []
    wsManager.open('panel', { path: '/ws/orders', onMessage: () => {}, onStateChange: s => states.push(`p:${s}`) })
    wsManager.open('sounds', { path: '/ws/orders', onMessage: () => {}, onStateChange: s => states.push(`s:${s}`) })
    FakeWebSocket.live('/ws/orders')[0].accept()
    FakeWebSocket.live('/ws/orders')[0].drop()
    vi.advanceTimersByTime(1000)
    expect(FakeWebSocket.live('/ws/orders')).toHaveLength(1)
    expect(FakeWebSocket.instances.filter(w => w.url.endsWith('/ws/orders'))).toHaveLength(2)
    expect(states).toContain('p:disconnected')
    expect(states).toContain('s:disconnected')
  })

  it('re-opening a name replaces only that subscription', () => {
    const a: unknown[] = []
    wsManager.open('panel', { path: '/ws/orders', onMessage: () => a.push('old') })
    wsManager.open('panel', { path: '/ws/orders', onMessage: () => a.push('new') })
    const ws = FakeWebSocket.live('/ws/orders')[0]
    ws.accept()
    ws.deliver({})
    expect(a).toEqual(['new'])
    expect(FakeWebSocket.live('/ws/orders')).toHaveLength(1)
  })

  it('different paths still get their own sockets', () => {
    wsManager.open('o', { path: '/ws/orders', onMessage: () => {} })
    wsManager.open('p', { path: '/ws/positions', onMessage: () => {} })
    expect(FakeWebSocket.live('/ws/orders')).toHaveLength(1)
    expect(FakeWebSocket.live('/ws/positions')).toHaveLength(1)
  })
})
