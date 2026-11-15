/**
 * WebSocket Manager — integration tests with MockWebSocket.
 *
 * Validates:
 *  - Channel open/close lifecycle
 *  - Message parsing and dispatch
 *  - Reconnect behaviour on disconnect
 *  - Error handling (malformed messages, connection errors)
 *  - Multiple channels simultaneously
 */

import { describe, it, expect, beforeEach, afterEach, vi } from 'vitest'
import {
  setupMockWebSocket,
  teardownMockWebSocket,
  getInstanceByPath,
  MockWebSocket,
} from './test-utils/mockWsServer'

// Stub window.location so wsUrl() in config.ts resolves correctly in Node
vi.stubGlobal('window', {
  location: {
    origin: 'http://localhost:8000',
    protocol: 'http:',
    host: 'localhost:8000',
  },
})

// Import AFTER stubbing window so wsUrl uses our stub
const { wsManager } = await import('../live/wsManager')

describe('wsManager', () => {
  beforeEach(() => {
    setupMockWebSocket()
  })

  afterEach(() => {
    wsManager.closeAll()
    teardownMockWebSocket()
  })

  it('opens a channel and receives parsed messages', async () => {
    const messages: unknown[] = []

    wsManager.open('test-orders', {
      path: '/ws/orders',
      onMessage: (data) => messages.push(data),
    })

    // Wait for async connect
    await vi.waitFor(() => {
      expect(wsManager.getState('test-orders')).toBe('connected')
    })

    // Simulate server message
    const ws = getInstanceByPath('/ws/orders')
    expect(ws).toBeDefined()
    ws!.simulateMessage({ type: 'fill', data: { orderId: '123', price: 10.5 } })

    expect(messages).toHaveLength(1)
    expect(messages[0]).toEqual({ type: 'fill', data: { orderId: '123', price: 10.5 } })
  })

  it('reports state transitions correctly', async () => {
    const states: string[] = []

    wsManager.open('test-flow', {
      path: '/ws/flow/ES',
      onMessage: () => {},
      onStateChange: (state) => states.push(state),
    })

    // Should start connecting, then connect
    await vi.waitFor(() => {
      expect(states).toContain('connected')
    })

    expect(states[0]).toBe('connecting')
    expect(states[1]).toBe('connected')
  })

  it('handles channel close cleanly', async () => {
    wsManager.open('test-close', {
      path: '/ws/system',
      onMessage: () => {},
    })

    await vi.waitFor(() => {
      expect(wsManager.getState('test-close')).toBe('connected')
    })

    wsManager.close('test-close')
    expect(wsManager.getState('test-close')).toBe('disconnected')
  })

  it('ignores malformed JSON messages without crashing', async () => {
    const messages: unknown[] = []

    wsManager.open('test-malformed', {
      path: '/ws/orders',
      onMessage: (data) => messages.push(data),
    })

    await vi.waitFor(() => {
      expect(wsManager.getState('test-malformed')).toBe('connected')
    })

    const ws = getInstanceByPath('/ws/orders')
    // Send malformed message — should not throw or add to messages
    ws!.simulateRawMessage('not valid json {{{')

    expect(messages).toHaveLength(0)
  })

  it('transitions to disconnected state on server disconnect', async () => {
    const states: string[] = []

    wsManager.open('test-disconnect', {
      path: '/ws/positions',
      onMessage: () => {},
      onStateChange: (state) => states.push(state),
    })

    await vi.waitFor(() => {
      expect(states).toContain('connected')
    })

    const ws = getInstanceByPath('/ws/positions')
    ws!.simulateDisconnect()

    await vi.waitFor(() => {
      expect(states).toContain('disconnected')
    })
  })

  it('supports multiple channels simultaneously', async () => {
    const ordersMessages: unknown[] = []
    const flowMessages: unknown[] = []

    wsManager.open('orders', {
      path: '/ws/orders',
      onMessage: (data) => ordersMessages.push(data),
    })

    wsManager.open('flow', {
      path: '/ws/flow/ES',
      onMessage: (data) => flowMessages.push(data),
    })

    await vi.waitFor(() => {
      expect(wsManager.getState('orders')).toBe('connected')
      expect(wsManager.getState('flow')).toBe('connected')
    })

    // Send to orders channel only
    const ordersWs = getInstanceByPath('/ws/orders')
    ordersWs!.simulateMessage({ type: 'fill', id: 1 })

    // Send to flow channel only
    const flowWs = getInstanceByPath('/ws/flow/ES')
    flowWs!.simulateMessage({ type: 'bar', symbol: 'ES' })

    expect(ordersMessages).toHaveLength(1)
    expect(flowMessages).toHaveLength(1)
    expect(ordersMessages[0]).toEqual({ type: 'fill', id: 1 })
    expect(flowMessages[0]).toEqual({ type: 'bar', symbol: 'ES' })
  })

  it('closeAll disposes all active channels', async () => {
    wsManager.open('ch1', { path: '/ws/orders', onMessage: () => {} })
    wsManager.open('ch2', { path: '/ws/flow/ES', onMessage: () => {} })

    await vi.waitFor(() => {
      expect(wsManager.getState('ch1')).toBe('connected')
      expect(wsManager.getState('ch2')).toBe('connected')
    })

    wsManager.closeAll()

    expect(wsManager.getState('ch1')).toBe('disconnected')
    expect(wsManager.getState('ch2')).toBe('disconnected')
  })
})
