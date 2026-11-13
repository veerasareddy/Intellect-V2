/**
 * useLiveRail — Multiplexed real-time rail WebSocket hook (tasks 3.12, 3.13, 5.8).
 *
 * Spec: autonomous-trade-execution Phase 3 (REQ-E1, REQ-E5, REQ-G5).
 *
 * Connects to `/ws/live` and routes typed messages into the appropriate stores:
 *   - "lifecycle" → trade log + trade history
 *   - "positions_summary" → position count badge
 *   - "pnl" → unrealized P/L display
 *   - "alert" → alert notifications
 *   - "heartbeat" → connection health indicator
 *   - "snapshot" → full state hydration on connect/reconnect
 *
 * Features:
 *   5.8 — Heartbeat-based drop detection + "reconnecting/live" indicator
 *   3.12 — Route typed messages into stores (no full refetch)
 *   3.13 — Atomic cross-surface: all surfaces update from one push cycle
 *
 * Performance (v1.2.312):
 *   - onmessage no longer calls setState on every message. lastHeartbeat is
 *     tracked in a ref — the heartbeat monitor reads the ref, so it only
 *     triggers a setState when connection status actually changes. This
 *     eliminates the per-tick React re-render storm that caused 5-10s UI lag
 *     on Windows Docker.
 *   - messagesReceived is also ref-tracked and only flushed to state on
 *     status changes, not on every message.
 *   - onSnapshot still calls setState (correct — it's rare and changes real UI).
 *
 * Reconnect: exponential backoff (500ms → 30s), full snapshot on reconnect.
 * Broker blip does NOT tear down this socket (backend /ws/live stays alive
 * independently of broker connections).
 *
 * @author Kiro (autonomous-trade-execution 3.12, 3.13, 5.8)
 */

import { useEffect, useRef, useState, useCallback } from 'react'
import { wsUrl } from '../config'

export type ConnectionStatus = 'connecting' | 'live' | 'reconnecting' | 'disconnected'

export interface RailMessage {
  type: string
  seq: number
  ts: string
  data: Record<string, unknown>
}

export interface LiveRailState {
  status: ConnectionStatus
  lastSeq: number
  lastHeartbeat: number // timestamp ms
  messagesReceived: number
  snapshot: Record<string, unknown> | null
}

interface UseLiveRailOptions {
  /** Called for every lifecycle message (trade_log routing) */
  onLifecycle?: (msg: RailMessage) => void
  /** Called for position summary updates */
  onPositions?: (msg: RailMessage) => void
  /** Called for P/L tick updates */
  onPnL?: (msg: RailMessage) => void
  /** Called for alert notifications */
  onAlert?: (msg: RailMessage) => void
  /** Called on full snapshot (connect/reconnect) */
  onSnapshot?: (data: Record<string, unknown>) => void
  /** Heartbeat timeout (ms) — show "reconnecting" if exceeded */
  heartbeatTimeout?: number
}

const DEFAULT_HEARTBEAT_TIMEOUT = 5000 // 5s (heartbeat every 3s + buffer) (REQ-L4)
const MIN_BACKOFF = 500
const MAX_BACKOFF = 30000

export function useLiveRail(options: UseLiveRailOptions = {}): LiveRailState {
  const [state, setState] = useState<LiveRailState>({
    status: 'connecting',
    lastSeq: 0,
    lastHeartbeat: Date.now(),
    messagesReceived: 0,
    snapshot: null,
  })

  const wsRef = useRef<WebSocket | null>(null)
  const backoffRef = useRef(MIN_BACKOFF)
  const reconnectTimer = useRef<ReturnType<typeof setTimeout> | null>(null)
  const heartbeatTimer = useRef<ReturnType<typeof setInterval> | null>(null)
  const mountedRef = useRef(true)
  const optionsRef = useRef(options)
  optionsRef.current = options

  // ── Refs that update at tick rate — NOT setState, so no re-render ────────
  // lastHeartbeatRef: updated on every WS message. The heartbeat monitor
  // reads this ref — it only calls setState when status needs to change.
  const lastHeartbeatRef = useRef<number>(Date.now())
  const lastSeqRef = useRef<number>(0)
  const messagesReceivedRef = useRef<number>(0)

  const heartbeatTimeout = options.heartbeatTimeout ?? DEFAULT_HEARTBEAT_TIMEOUT

  const connect = useCallback(() => {
    if (!mountedRef.current) return

    setState(s => ({ ...s, status: 'connecting' }))

    const ws = new WebSocket(wsUrl('/ws/live'))
    wsRef.current = ws

    ws.onopen = () => {
      if (!mountedRef.current) return
      backoffRef.current = MIN_BACKOFF
      const now = Date.now()
      lastHeartbeatRef.current = now
      setState(s => ({ ...s, status: 'live', lastHeartbeat: now }))
    }

    ws.onmessage = (event) => {
      if (!mountedRef.current) return

      try {
        const msg: RailMessage = JSON.parse(event.data)
        const now = Date.now()

        // Update refs at tick rate — no setState, no re-render
        lastHeartbeatRef.current = now
        lastSeqRef.current = Math.max(lastSeqRef.current, msg.seq || 0)
        messagesReceivedRef.current += 1

        // Route by type — only setState when actual UI state changes (3.12)
        switch (msg.type) {
          case 'snapshot':
            // Full snapshot: always triggers a render (connect/reconnect, rare)
            setState(s => ({
              ...s,
              status: 'live',
              lastHeartbeat: now,
              lastSeq: lastSeqRef.current,
              messagesReceived: messagesReceivedRef.current,
              snapshot: msg.data,
            }))
            optionsRef.current.onSnapshot?.(msg.data)
            break

          case 'lifecycle':
            // Lifecycle events (stage transitions, fills): render for trade log
            setState(s => ({
              ...s,
              status: 'live',
              lastHeartbeat: now,
              lastSeq: lastSeqRef.current,
              messagesReceived: messagesReceivedRef.current,
            }))
            optionsRef.current.onLifecycle?.(msg)
            break

          case 'alert':
            // Alerts: always render (operator needs to see them immediately)
            setState(s => ({
              ...s,
              status: 'live',
              lastHeartbeat: now,
              lastSeq: lastSeqRef.current,
              messagesReceived: messagesReceivedRef.current,
            }))
            optionsRef.current.onAlert?.(msg)
            break

          case 'positions_summary':
            // Position count changes: render (already debounced 500ms by backend)
            setState(s => ({
              ...s,
              status: 'live',
              lastHeartbeat: now,
              lastSeq: lastSeqRef.current,
              messagesReceived: messagesReceivedRef.current,
            }))
            optionsRef.current.onPositions?.(msg)
            break

          case 'pnl':
            // P/L ticks: fire callback only, no setState (callbacks update
            // their own stores with internal throttling)
            optionsRef.current.onPnL?.(msg)
            break

          case 'heartbeat':
            // Heartbeat: ref only — no re-render. The heartbeat monitor below
            // handles status changes via setInterval + ref check.
            break
        }
      } catch {
        // Ignore parse errors
      }
    }

    ws.onclose = () => {
      if (!mountedRef.current) return
      setState(s => ({
        ...s,
        status: 'reconnecting',
        lastSeq: lastSeqRef.current,
        messagesReceived: messagesReceivedRef.current,
      }))
      scheduleReconnect()
    }

    ws.onerror = () => {
      // onclose will fire after onerror
    }
  }, [])

  const scheduleReconnect = useCallback(() => {
    if (!mountedRef.current) return
    const delay = backoffRef.current
    backoffRef.current = Math.min(delay * 2, MAX_BACKOFF)
    reconnectTimer.current = setTimeout(() => {
      if (mountedRef.current) connect()
    }, delay)
  }, [connect])

  // Heartbeat monitor — reads ref, only setState on status change (5.8)
  // Runs every 2s but only triggers a render when the connection goes stale.
  // Previously this called setState on every interval tick regardless.
  useEffect(() => {
    heartbeatTimer.current = setInterval(() => {
      if (!mountedRef.current) return
      setState(s => {
        if (s.status !== 'live') return s  // already not live, nothing to do
        const elapsed = Date.now() - lastHeartbeatRef.current
        if (elapsed > heartbeatTimeout) {
          // Connection stale — force reconnect
          if (wsRef.current) {
            wsRef.current.close()
          }
          return {
            ...s,
            status: 'reconnecting',
            lastHeartbeat: lastHeartbeatRef.current,
            lastSeq: lastSeqRef.current,
            messagesReceived: messagesReceivedRef.current,
          }
        }
        return s  // still live, no re-render
      })
    }, 2000)

    return () => {
      if (heartbeatTimer.current) clearInterval(heartbeatTimer.current)
    }
  }, [heartbeatTimeout])

  // Connect on mount
  useEffect(() => {
    mountedRef.current = true
    connect()

    return () => {
      mountedRef.current = false
      if (wsRef.current) wsRef.current.close()
      if (reconnectTimer.current) clearTimeout(reconnectTimer.current)
      if (heartbeatTimer.current) clearInterval(heartbeatTimer.current)
    }
  }, [connect])

  return state
}
