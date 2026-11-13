import { useEffect, useRef, useState, useCallback } from 'react'
import type { DeltaLadderSnapshot, DeltaLadderRow } from '../types/manual-orders'
import { wsUrl } from '../config'

/**
 * Apply a diff message to an existing snapshot.
 * Diff contains only changed rows keyed by strike — merge into existing.
 */
function applyDiff(
  base: DeltaLadderSnapshot,
  diff: Record<string, any>,
): DeltaLadderSnapshot {
  const mergeSide = (existing: DeltaLadderRow[], changed: DeltaLadderRow[]): DeltaLadderRow[] => {
    const byStrike = new Map(existing.map((r) => [r.strike, r]))
    for (const row of changed) byStrike.set(row.strike, row)
    return Array.from(byStrike.values()).sort((a, b) => a.strike - b.strike)
  }

  return {
    ...base,
    calls: Array.isArray(diff.calls) ? mergeSide(base.calls, diff.calls) : base.calls,
    puts: Array.isArray(diff.puts) ? mergeSide(base.puts, diff.puts) : base.puts,
    data_version: diff.data_version ?? base.data_version,
    timestamp: diff.timestamp ?? base.timestamp,
    underlying_price: diff.underlying_price !== undefined ? diff.underlying_price : base.underlying_price,
    all_stale: diff.all_stale !== undefined ? diff.all_stale : base.all_stale,
    effective_underlying: diff.effective_underlying !== undefined ? diff.effective_underlying : base.effective_underlying,
    underlying_source: diff.underlying_source !== undefined ? diff.underlying_source : base.underlying_source,
    parity_implied_underlying: diff.parity_implied_underlying !== undefined ? diff.parity_implied_underlying : base.parity_implied_underlying,
    parity_drift_points: diff.parity_drift_points !== undefined ? diff.parity_drift_points : base.parity_drift_points,
    max_greeks_age_ms: diff.max_greeks_age_ms !== undefined ? diff.max_greeks_age_ms : base.max_greeks_age_ms,
    data_health: diff.data_health !== undefined ? diff.data_health : base.data_health,
    atm_source: diff.atm_source !== undefined ? diff.atm_source : base.atm_source,
  }
}

/**
 * Fetch delta ladder snapshot via REST with retry on 204/503 (warming).
 * Returns null if data is unavailable (not an error — just not ready yet).
 *
 * Accepts an AbortSignal so the caller can cancel in-flight requests when the
 * WS takes over — without this, a slow REST response can resolve AFTER the WS
 * has already pushed fresh data and stomp it with stale REST values, which is
 * the dominant cause of bid/ask flicker on the Manual Orders page.
 */
async function fetchDeltaLadderWithRetry(
  symbol: string,
  signal?: AbortSignal,
): Promise<DeltaLadderSnapshot | null> {
  try {
    const res = await fetch(`/api/v2/options/delta-ladder/${symbol}`, { signal })
    if (res.status === 204 || res.status === 503) return null  // warming — retry soon
    if (!res.ok) return null
    return res.json()
  } catch {
    return null
  }
}

/**
 * Stall watchdog. The server speaks TEXT at least every 5 s (a full, diff,
 * status or `keepalive` frame; backend v2_options._LADDER_KEEPALIVE_S). Binary
 * pings do not count: they come from a separate heartbeat task and keep flowing
 * when the data loop has died. A socket can stop delivering with no onclose and
 * no onerror, so with no text frame for STALL_MS the socket is treated as dead
 * and goes through the normal close path (warm poll + backoff reconnect).
 * Keep STALL_MS well above the server's keepalive interval.
 */
const STALL_MS = 12_000
const STALL_CHECK_MS = 1_000

export function useDeltaLadderWS(symbol: string) {
  const [data, setData] = useState<DeltaLadderSnapshot | null>(null)
  const [connected, setConnected] = useState(false)
  const wsRef = useRef<WebSocket | null>(null)
  // REST poll used when WS is warming (no full snapshot received yet) OR disconnected
  const warmPollRef = useRef<ReturnType<typeof setInterval> | null>(null)
  const warmAbortRef = useRef<AbortController | null>(null)
  const reconnectRef = useRef<ReturnType<typeof setTimeout> | null>(null)
  const stallTimerRef = useRef<ReturnType<typeof setInterval> | null>(null)
  const backoffRef = useRef(500)
  const mountedRef = useRef(true)
  // Track whether WS has delivered a real snapshot — if not, keep warm-polling
  const hasRealDataRef = useRef(false)

  const stopWarmPoll = useCallback(() => {
    if (warmPollRef.current) {
      clearInterval(warmPollRef.current)
      warmPollRef.current = null
    }
    // Abort any in-flight REST request so it cannot resolve after the WS
    // already pushed newer data — this prevents bid/ask flicker.
    if (warmAbortRef.current) {
      warmAbortRef.current.abort()
      warmAbortRef.current = null
    }
  }, [])

  /**
   * Start a fast REST poll (500ms) to show data immediately while WS
   * is connecting or the server is warming greeks for this symbol.
   * Once WS delivers a full snapshot, warm-poll is stopped.
   */
  const startWarmPoll = useCallback(() => {
    // Don't restart if already running
    if (warmPollRef.current !== null) return
    const poll = async () => {
      if (!mountedRef.current) return
      // If WS already took over while a previous tick was waiting, bail.
      if (hasRealDataRef.current) {
        stopWarmPoll()
        return
      }
      // Use a fresh AbortController per request so stopWarmPoll() can cancel
      // an in-flight fetch the instant the WS delivers real data.
      const controller = new AbortController()
      warmAbortRef.current = controller
      const snap = await fetchDeltaLadderWithRetry(symbol, controller.signal)
      // Drop the result if we were aborted or WS already took over —
      // setting state here would stomp the WS-pushed snapshot.
      if (!mountedRef.current || controller.signal.aborted) return
      if (hasRealDataRef.current) return
      if (snap) setData(snap)
    }
    void poll()  // fire immediately
    warmPollRef.current = setInterval(poll, 1000)
  }, [symbol, stopWarmPoll])

  useEffect(() => {
    mountedRef.current = true
    hasRealDataRef.current = false
    backoffRef.current = 500
    // Keep stale data from the previous symbol visible while the new one warms.
    // Clearing to null here caused a blank chain for 5–30s on every switch.
    // The stale chain (ES data while SPX loads) is clearly labelled via
    // snapshot.symbol in the header.  When the WS sends a full snapshot for
    // the new symbol, setData(msg) replaces it seamlessly.
    // We intentionally do NOT call setData(null) on symbol change.

    // Start warm-poll immediately so data appears as fast as possible,
    // even before the WS handshake completes.
    startWarmPoll()

    const stopStallWatchdog = () => {
      if (stallTimerRef.current) {
        clearInterval(stallTimerRef.current)
        stallTimerRef.current = null
      }
    }

    const connect = () => {
      if (!mountedRef.current) return

      const ws = new WebSocket(wsUrl('/ws/v2/manual/delta-ladder'))
      wsRef.current = ws
      // Counted from creation, so a handshake that never completes is caught too.
      let lastTextAt = Date.now()

      const handleClose = () => {
        stopStallWatchdog()
        if (!mountedRef.current) return
        setConnected(false)
        hasRealDataRef.current = false
        // Fall back to REST polling while reconnecting
        startWarmPoll()
        const delay = Math.min(backoffRef.current, 15000)
        backoffRef.current = Math.min(delay * 2, 15000)
        reconnectRef.current = setTimeout(connect, delay)
      }

      stopStallWatchdog()
      stallTimerRef.current = setInterval(() => {
        if (Date.now() - lastTextAt < STALL_MS) return
        // Silent socket: detach it so nothing it delivers later can merge,
        // close it, and take the same path a real onclose takes. Calling the
        // handler directly matters: close() on a dead TCP link may not fire
        // onclose until the closing handshake times out.
        ws.onopen = null
        ws.onmessage = null
        ws.onclose = null
        ws.onerror = null
        try { ws.close() } catch { /* already closed */ }
        if (wsRef.current === ws) wsRef.current = null
        handleClose()
      }, STALL_CHECK_MS)

      ws.onopen = () => {
        if (!mountedRef.current) { ws.close(); return }
        setConnected(true)
        backoffRef.current = 500
        ws.send(JSON.stringify({ symbol }))
        // Keep warm-poll running until WS delivers a full snapshot
      }

      ws.onmessage = (event) => {
        try {
          // Binary ping frames from heartbeat — ignore
          // (they do not prove the data loop is alive, so they do not feed
          // the stall watchdog either).
          if (event.data instanceof ArrayBuffer || event.data instanceof Blob) return
          lastTextAt = Date.now()

          const msg = JSON.parse(event.data as string)
          if (!mountedRef.current) return

          if (msg.type === 'keepalive') {
            // Liveness only. Never merged: its data_version is the server's
            // real (possibly frozen) value and must not refresh the snapshot
            // or any freshness marker.
            return
          } else if (msg.type === 'full' && Array.isArray(msg.calls) && Array.isArray(msg.puts)) {
            // Real full snapshot — stop warm-poll, take over with WS-push
            hasRealDataRef.current = true
            stopWarmPoll()
            setData(msg as DeltaLadderSnapshot)

          } else if (msg.type === 'diff') {
            // Diff update — merge into existing state
            setData((prev) => prev ? applyDiff(prev, msg) : prev)

          } else if (msg.type === 'status') {
            // Server sent warming/unavailable/stale status.
            // Keep warm-poll running so we catch data the moment it arrives.
            // If status is 'stale' but includes rows, we'll get a follow-up full.
            // Nothing to do here — warm-poll handles the retry.
          }
          // Ignore heartbeat / unknown types
        } catch {
          // ignore malformed messages
        }
      }

      ws.onclose = handleClose

      ws.onerror = () => {
        // onclose fires after onerror — handled there
      }
    }

    connect()

    return () => {
      mountedRef.current = false
      stopWarmPoll()
      stopStallWatchdog()
      if (reconnectRef.current) clearTimeout(reconnectRef.current)
      if (wsRef.current) {
        wsRef.current.onclose = null
        wsRef.current.close()
        wsRef.current = null
      }
    }
  }, [symbol, startWarmPoll, stopWarmPoll])

  return { data, connected }
}
