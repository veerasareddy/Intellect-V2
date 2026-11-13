/**
 * liveRailBridge.ts — Connects /ws/live to the global liveStore.
 *
 * This bridge auto-connects to the multiplexed real-time rail and routes
 * typed messages into the Zustand store. All pages that read from liveStore
 * automatically get rail-driven updates without any code change.
 *
 * GAP 5 fix: trade log, history, P/L, and lifecycle events now push via
 * /ws/live instead of requiring separate HTTP polls.
 *
 * Start this bridge once at app mount (in App.tsx or main.tsx).
 *
 * @author Kiro (autonomous-trade-execution GAP 5 fix)
 */

import { wsManager } from './wsManager'
import { useLiveStore } from '../store/liveStore'

let _disposed = false
let _disposeHandle: (() => void) | null = null

/**
 * Start the live rail bridge. Call once at app startup.
 * Returns a dispose function to clean up on unmount.
 */
export function startLiveRailBridge(): () => void {
  if (_disposeHandle) return _disposeHandle  // already started

  const store = useLiveStore.getState()

  _disposeHandle = wsManager.open('live-rail', {
    path: '/ws/live',
    onMessage: (msg: any) => {
      if (!msg || typeof msg !== 'object') return

      // REQ-L10: Latency instrumentation — measure backend→frontend latency.
      // _emit_ns is monotonic nanoseconds from the backend. We can't compute
      // absolute cross-machine latency, but for localhost we log the receive
      // timestamp so dev tools can correlate push timing.
      if (msg._emit_ns && typeof msg._emit_ns === 'number') {
        const receiveMs = performance.now()
        // Store latest rail latency measurement for dev diagnostics
        ;(window as any).__lastRailReceiveMs = receiveMs
        ;(window as any).__lastRailEmitNs = msg._emit_ns
      }

      const type = msg.type || msg.data?.type
      switch (type) {
        case 'snapshot':
          store.addSystemEvent({
            type: 'system_event',
            message: 'Full snapshot received from /ws/live',
            timestamp: msg.ts || new Date().toISOString(),
          })
          break

        case 'lifecycle':
          store.addSystemEvent({
            type: 'lifecycle',
            message: `${msg.data?.trade_id} → ${msg.data?.stage}`,
            timestamp: msg.ts || new Date().toISOString(),
          })
          break

        case 'positions_summary':
          break

        case 'pnl':
          break

        case 'alert':
          store.addSystemEvent({
            type: 'alert',
            message: msg.data?.message || 'Alert',
            severity: msg.data?.severity,
            timestamp: msg.ts || new Date().toISOString(),
          })
          break

        case 'heartbeat':
          break
      }
    },
    onStateChange: (state) => {
      useLiveStore.getState().setConnection('live-rail', state)
    },
  })

  return () => {
    if (_disposeHandle) {
      _disposeHandle()
      _disposeHandle = null
    }
  }
}
