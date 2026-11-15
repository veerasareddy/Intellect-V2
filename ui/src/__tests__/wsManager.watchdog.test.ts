/**
 * The feed must never sit stale — including after an overnight idle.
 *
 * WHY THIS EXISTS
 * ---------------
 * A WebSocket can stop delivering with NO `onclose` and NO `onerror`: the machine
 * sleeps and resumes, Wi-Fi drops or re-NATs, an intermediary silently drops the
 * connection, or the server stalls while TCP stays open. `readyState` stays OPEN,
 * so the client believes it is connected forever.
 *
 * All the zombie-detection machinery existed (lastMessageAt, ZOMBIE_THRESHOLD_MS,
 * reconnectStaleChannels) but its ONLY trigger was `visibilitychange` — i.e. only
 * "tab was backgrounded and came back".
 *
 * Observed 2026-08-20: the Health page sat on a frame generated ~9.6h earlier
 * (ES 7,738.00, SPY/QQQ/IWM 0.00) while the same backend served ES 7,697.00 live
 * to REST and Manual Orders rendered live prices. The tab had been left VISIBLE
 * overnight, so `visibilitychange` never fired and nothing re-checked the socket.
 *
 * These tests pin the continuous watchdog that makes recovery independent of any
 * user or browser event.
 */

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

const OPEN = 1
const CLOSED = 3

/** Minimal controllable WebSocket double. */
class FakeWebSocket {
  static instances: FakeWebSocket[] = []

  url: string
  readyState = 0
  onopen: (() => void) | null = null
  onmessage: ((ev: { data: string }) => void) | null = null
  onerror: (() => void) | null = null
  onclose: (() => void) | null = null
  closed = false

  constructor(url: string) {
    this.url = url
    FakeWebSocket.instances.push(this)
  }

  /** Complete the handshake. */
  accept() {
    this.readyState = OPEN
    this.onopen?.()
  }

  deliver(payload: unknown) {
    this.onmessage?.({ data: JSON.stringify(payload) })
  }

  /** Silently stop delivering — no close, no error. The zombie case. */
  goSilent() {
    /* deliberately nothing */
  }

  close() {
    this.closed = true
    this.readyState = CLOSED
  }

  static reset() {
    FakeWebSocket.instances = []
  }

  static get last(): FakeWebSocket {
    return FakeWebSocket.instances[FakeWebSocket.instances.length - 1]
  }
}

let wsManager: typeof import('../live/wsManager').wsManager

beforeEach(async () => {
  vi.useFakeTimers()
  FakeWebSocket.reset()
  vi.stubGlobal('WebSocket', FakeWebSocket as unknown as typeof WebSocket)
  vi.resetModules()
  wsManager = (await import('../live/wsManager')).wsManager
})

afterEach(() => {
  wsManager?.closeAll()
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

function openChannel(name = 'health-full') {
  const messages: unknown[] = []
  const dispose = wsManager.open(name, {
    path: '/ws/health/full',
    onMessage: (d) => messages.push(d),
  })
  return { messages, dispose }
}

describe('wsManager liveness watchdog', () => {
  it('delivers messages on a healthy channel', () => {
    const { messages } = openChannel()
    FakeWebSocket.last.accept()
    FakeWebSocket.last.deliver({ prices: { ES: 7697 } })
    expect(messages).toEqual([{ prices: { ES: 7697 } }])
    expect(wsManager.getState('health-full')).toBe('connected')
  })

  it('does NOT reconnect a channel that keeps delivering', () => {
    openChannel()
    FakeWebSocket.last.accept()
    const socketsBefore = FakeWebSocket.instances.length

    // Server pushes every 500ms; run 60s of healthy traffic.
    for (let i = 0; i < 120; i++) {
      FakeWebSocket.last.deliver({ tick: i })
      vi.advanceTimersByTime(500)
    }
    expect(FakeWebSocket.instances.length).toBe(socketsBefore)
    expect(FakeWebSocket.last.closed).toBe(false)
  })

  it('detects a SILENT zombie and reconnects with no close/error event', () => {
    openChannel()
    const first = FakeWebSocket.last
    first.accept()
    first.deliver({ prices: { ES: 7738 } })

    // Socket dies silently — exactly the overnight case.
    first.goSilent()
    expect(first.readyState).toBe(OPEN) // still "open" as far as the client knows

    // No visibilitychange, no user interaction — only time passes.
    vi.advanceTimersByTime(20_000)

    expect(first.closed).toBe(true)
    expect(FakeWebSocket.instances.length).toBeGreaterThan(1)
    expect(FakeWebSocket.last).not.toBe(first)
  })

  it('recovers with NO visibility API present at all', () => {
    // This suite runs in a node environment: `document` and `window` do not
    // exist, so neither `visibilitychange` nor `pageshow` nor `online` can ever
    // fire. Recovery here therefore proves the watchdog is the mechanism, and
    // that it does not depend on any browser or user event.
    expect(typeof document).toBe('undefined')

    openChannel()
    const first = FakeWebSocket.last
    first.accept()
    first.deliver({ ok: true })

    vi.advanceTimersByTime(20_000)

    expect(first.closed).toBe(true)
    expect(FakeWebSocket.instances.length).toBeGreaterThan(1)
  })

  it('resumes delivering after an overnight-style stall', () => {
    const { messages } = openChannel()
    const first = FakeWebSocket.last
    first.accept()
    first.deliver({ prices: { ES: 7738 } })

    // ~9.6 hours of silence, mirroring the observed freeze.
    vi.advanceTimersByTime(34_700_000)

    const revived = FakeWebSocket.last
    expect(revived).not.toBe(first)
    revived.accept()
    revived.deliver({ prices: { ES: 7697 } })

    expect(messages[messages.length - 1]).toEqual({ prices: { ES: 7697 } })
  })

  it('recovers a handshake that never completes', () => {
    openChannel()
    const first = FakeWebSocket.last
    // Never accept() — stuck in 'connecting' with no error and no close.
    expect(wsManager.getState('health-full')).toBe('connecting')

    vi.advanceTimersByTime(30_000)

    expect(first.closed).toBe(true)
    expect(FakeWebSocket.instances.length).toBeGreaterThan(1)
  })

  it('reconnects every stale channel, not just one', () => {
    openChannel('health-full')
    const a = FakeWebSocket.last
    a.accept(); a.deliver({ a: 1 })

    openChannel('orders')
    const b = FakeWebSocket.last
    b.accept(); b.deliver({ b: 1 })

    const before = FakeWebSocket.instances.length
    vi.advanceTimersByTime(20_000)

    expect(a.closed).toBe(true)
    expect(b.closed).toBe(true)
    expect(FakeWebSocket.instances.length).toBeGreaterThan(before)
  })

  it('stops reconnecting once disposed', () => {
    const { dispose } = openChannel()
    FakeWebSocket.last.accept()
    dispose()
    const after = FakeWebSocket.instances.length
    vi.advanceTimersByTime(60_000)
    expect(FakeWebSocket.instances.length).toBe(after)
  })

  it('freeze() halts the watchdog so unload cannot resurrect sockets', () => {
    openChannel()
    FakeWebSocket.last.accept()
    wsManager.freeze()
    const after = FakeWebSocket.instances.length
    vi.advanceTimersByTime(60_000)
    expect(FakeWebSocket.instances.length).toBe(after)
  })
})
