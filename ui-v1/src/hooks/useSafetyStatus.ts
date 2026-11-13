import { useState, useEffect, useRef, useCallback } from 'react'
import type { SafetyStatus } from '../types/manual-orders'

const DEFAULT_STATUS: SafetyStatus = {
  killSwitch: false,
  brokerConnected: false,
  dryRun: false,
  ready: false,
  environment: 'paper',
}

/**
 * Apply the instant fields of one safety_status payload (WS frame or REST
 * body): killSwitch, dryRun, environment. `ready` and `brokerConnected` keep
 * their previous values here and change only through the debounce.
 *
 * Returns `prev` itself when nothing changed, so React skips the re-render.
 * /ws/positions sends ~4 frames/s; a new object per frame re-rendered the
 * whole Manual page at that rate (KIRO-06). A real change still returns a new
 * object on the frame that carries it.
 */
function applyInstantFields(prev: SafetyStatus, ss: { kill_switch?: unknown; dry_run?: unknown; environment?: unknown }): SafetyStatus {
  const killSwitch = !!ss.kill_switch
  const dryRun = !!ss.dry_run
  const environment = typeof ss.environment === 'string' && ss.environment
    ? ss.environment.toLowerCase()
    : prev.environment || 'paper'
  if (prev.killSwitch === killSwitch && prev.dryRun === dryRun && prev.environment === environment) return prev
  return { ...prev, killSwitch, dryRun, environment }
}

/**
 * Safety status hook — WebSocket primary, REST fallback.
 *
 * Primary: consumes `safety_status` field from `/ws/positions` WebSocket.
 * Fallback: polls `/api/system/safety-status` (same builder as the WS field)
 *           at 2s intervals when WebSocket is disconnected.
 *
 * Pipeline latency optimization: eliminates 3 REST polls every 2s when WS is active.
 *
 * `ready` debounce: the READY badge only changes state after the new value has
 * been stable for ≥2.5 seconds. killSwitch / brokerConnected / dryRun remain
 * instant (safety-critical — must respond immediately to a kill switch event).
 */
export function useSafetyStatus(): SafetyStatus {
  const [status, setStatus] = useState<SafetyStatus>(DEFAULT_STATUS)
  const mountedRef = useRef(true)
  const wsRef = useRef<WebSocket | null>(null)
  const pollRef = useRef<ReturnType<typeof setInterval> | null>(null)
  const wsActiveRef = useRef(false)
  const reconnectTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null)

  // ── `ready` debounce — only update after 2.5s of stability ──────────
  // The IBKR TWS reconnect sequence takes 2-5s during which `connected`
  // oscillates true→false→true. Without debounce the READY badge flashes
  // red every second during reconnect — alarming and misleading.
  // killSwitch remains instant — that is a safety signal.
  const pendingReadyRef    = useRef<boolean | null>(null)
  const readyTimerRef      = useRef<ReturnType<typeof setTimeout> | null>(null)
  const pendingConnRef     = useRef<boolean | null>(null)
  const connTimerRef       = useRef<ReturnType<typeof setTimeout> | null>(null)
  const READY_DEBOUNCE_MS  = 2500   // ready: 2.5s — covers full TWS reconnect window
  const CONN_DEBOUNCE_MS   = 1500   // brokerConnected: 1.5s — shorter, still hides blips

  const applyReady = useCallback((newReady: boolean) => {
    if (pendingReadyRef.current === newReady) return
    pendingReadyRef.current = newReady
    if (readyTimerRef.current) { clearTimeout(readyTimerRef.current); readyTimerRef.current = null }
    readyTimerRef.current = setTimeout(() => {
      if (!mountedRef.current) return
      setStatus(prev => prev.ready === newReady ? prev : { ...prev, ready: newReady })
      readyTimerRef.current = null
    }, READY_DEBOUNCE_MS)
  }, [])

  const applyBrokerConnected = useCallback((newConn: boolean) => {
    if (pendingConnRef.current === newConn) return
    pendingConnRef.current = newConn
    if (connTimerRef.current) { clearTimeout(connTimerRef.current); connTimerRef.current = null }
    connTimerRef.current = setTimeout(() => {
      if (!mountedRef.current) return
      setStatus(prev => prev.brokerConnected === newConn ? prev : { ...prev, brokerConnected: newConn })
      connTimerRef.current = null
    }, CONN_DEBOUNCE_MS)
  }, [])

  useEffect(() => {
    mountedRef.current = true

    // ── REST fallback polling ──
    // Only runs when the WS is not delivering safety_status.  Doesn't
    // attempt to fetch ``environment`` because that field comes from the
    // WS once connected (and effectively never changes mid-session).
    // GET /api/system/safety-status returns exactly the WebSocket's
    // safety_status (one builder on the server). This used to poll
    // /api/readiness, which does not exist — so whenever the socket was
    // reconnecting the page showed the broker as DISCONNECTED and the system
    // as NOT READY while both were fine (2026-10-26).
    // A failed request leaves the previous status: unknown is not "down"
    // (the server-unreachable state is shown separately).
    const pollRest = async () => {
      try {
        const res = await fetch('/api/system/safety-status', { cache: 'no-store' })
        if (!res.ok || !mountedRef.current) return
        const ss = await res.json()
        if (!mountedRef.current || !ss || typeof ss !== 'object') return
        setStatus((prev) => applyInstantFields(prev, ss))
        applyReady(!!ss.ready)
        applyBrokerConnected(!!ss.broker_connected)
      } catch {
        // On error, keep previous status
      }
    }

    const startRestPolling = () => {
      if (pollRef.current) return // already polling
      pollRest() // immediate first poll
      pollRef.current = setInterval(pollRest, 2000)
    }

    const stopRestPolling = () => {
      if (pollRef.current) {
        clearInterval(pollRef.current)
        pollRef.current = null
      }
    }

    // ── WebSocket primary ──
    const connect = () => {
      if (!mountedRef.current) return
      const protocol = window.location.protocol === 'https:' ? 'wss' : 'ws'
      const ws = new WebSocket(protocol + '://' + window.location.host + '/ws/positions')
      wsRef.current = ws

      ws.onmessage = (event) => {
        try {
          const msg = JSON.parse(event.data)
          if (msg && msg.safety_status) {
            const ss = msg.safety_status
            if (!wsActiveRef.current) {
              wsActiveRef.current = true
              stopRestPolling() // WS delivering safety_status — stop REST
            }
            if (mountedRef.current) {
              setStatus((prev) => applyInstantFields(prev, ss))
              // Apply ready + brokerConnected through debounce
              applyReady(!!ss.ready)
              applyBrokerConnected(!!ss.broker_connected)
            }
          }
        } catch {
          // ignore malformed messages
        }
      }

      ws.onclose = () => {
        wsActiveRef.current = false
        if (mountedRef.current) {
          startRestPolling() // fall back to REST
          // reconnect after 2s
          reconnectTimerRef.current = setTimeout(connect, 2000)
        }
      }

      ws.onerror = () => {
        // onclose will fire after onerror
      }
    }

    // Start REST polling immediately, then try WS
    startRestPolling()
    connect()

    return () => {
      mountedRef.current = false
      stopRestPolling()
      if (readyTimerRef.current) { clearTimeout(readyTimerRef.current); readyTimerRef.current = null }
      if (connTimerRef.current)  { clearTimeout(connTimerRef.current);  connTimerRef.current  = null }
      if (reconnectTimerRef.current) {
        clearTimeout(reconnectTimerRef.current)
        reconnectTimerRef.current = null
      }
      if (wsRef.current) {
        wsRef.current.onclose = null
        wsRef.current.close()
      }
    }
  }, [])

  return status
}
