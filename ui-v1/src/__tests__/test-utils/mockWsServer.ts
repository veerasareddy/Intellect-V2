/**
 * Mock WebSocket server for frontend tests.
 *
 * Simulates the backend's per-channel WebSocket protocol.
 * Tests can push messages and verify component reactions without
 * needing a real backend running.
 *
 * Usage:
 *   import { setupMockWebSocket, teardownMockWebSocket } from './test-utils/mockWsServer'
 *
 *   beforeEach(() => { mockWs = setupMockWebSocket() })
 *   afterEach(() => { teardownMockWebSocket() })
 *
 *   // Simulate server sending data:
 *   mockWs.simulateMessage('/ws/orders', { type: 'fill', data: {...} })
 */

import { vi } from 'vitest'

type MessageHandler = ((event: MessageEvent) => void) | null

/** Tracks all MockWebSocket instances by URL path for targeted message injection. */
const _instances = new Map<string, MockWebSocket>()

export class MockWebSocket {
  url: string
  readyState: number = 0 // CONNECTING
  onopen: (() => void) | null = null
  onclose: ((event: CloseEvent) => void) | null = null
  onmessage: MessageHandler = null
  onerror: ((event: Event) => void) | null = null

  private _sentMessages: string[] = []
  private _closed = false

  static readonly CONNECTING = 0
  static readonly OPEN = 1
  static readonly CLOSING = 2
  static readonly CLOSED = 3

  constructor(url: string) {
    this.url = url

    // Extract path for lookup
    const path = new URL(url, 'ws://localhost').pathname
    _instances.set(path, this)

    // Auto-connect after microtask (simulates real WebSocket async open)
    queueMicrotask(() => {
      if (!this._closed) {
        this.readyState = MockWebSocket.OPEN
        this.onopen?.()
      }
    })
  }

  send(data: string): void {
    if (this.readyState !== MockWebSocket.OPEN) {
      throw new Error('WebSocket is not open')
    }
    this._sentMessages.push(data)
  }

  close(_code?: number, _reason?: string): void {
    this._closed = true
    this.readyState = MockWebSocket.CLOSED
    // CloseEvent may not exist in Node/vitest env — create a minimal shim
    const event = {
      type: 'close',
      code: _code ?? 1000,
      reason: _reason ?? '',
      wasClean: true,
    } as unknown as CloseEvent
    this.onclose?.(event)
  }

  // ── Test helpers (called from tests to simulate server behaviour) ──────

  /** Simulate server sending a JSON message to the client. */
  simulateMessage(data: unknown): void {
    if (this.readyState !== MockWebSocket.OPEN) return
    const event = new MessageEvent('message', {
      data: JSON.stringify(data),
    })
    this.onmessage?.(event)
  }

  /** Simulate server sending a raw string message. */
  simulateRawMessage(raw: string): void {
    if (this.readyState !== MockWebSocket.OPEN) return
    const event = new MessageEvent('message', { data: raw })
    this.onmessage?.(event)
  }

  /** Simulate unexpected server disconnect. */
  simulateDisconnect(): void {
    this.readyState = MockWebSocket.CLOSED
    const event = {
      type: 'close',
      code: 1006,
      reason: 'abnormal',
      wasClean: false,
    } as unknown as CloseEvent
    this.onclose?.(event)
  }

  /** Simulate connection error. */
  simulateError(): void {
    this.onerror?.(new Event('error'))
  }

  /** Get all messages sent by the client (subscriptions, pings, etc.) */
  get sentMessages(): string[] {
    return [...this._sentMessages]
  }

  /** Clear sent messages. */
  clearSent(): void {
    this._sentMessages = []
  }

  /** Check if the connection was opened (onopen fired). */
  get isOpen(): boolean {
    return this.readyState === MockWebSocket.OPEN
  }
}

// ── Global setup/teardown ─────────────────────────────────────────────────────

/**
 * Install MockWebSocket as the global WebSocket constructor.
 * Call in beforeEach().
 */
export function setupMockWebSocket(): typeof MockWebSocket {
  _instances.clear()
  vi.stubGlobal('WebSocket', MockWebSocket)
  return MockWebSocket
}

/**
 * Remove the MockWebSocket global stub.
 * Call in afterEach().
 */
export function teardownMockWebSocket(): void {
  vi.unstubAllGlobals()
  _instances.clear()
}

/**
 * Get a MockWebSocket instance by its URL path.
 * Useful when you need to target a specific channel.
 *
 * Example:
 *   const ordersWs = getInstanceByPath('/ws/orders')
 *   ordersWs?.simulateMessage({ type: 'fill', data: {...} })
 */
export function getInstanceByPath(path: string): MockWebSocket | undefined {
  return _instances.get(path)
}

/**
 * Get all active MockWebSocket instances.
 */
export function getAllInstances(): Map<string, MockWebSocket> {
  return new Map(_instances)
}
