/**
 * useDirectionEngine — live WebSocket hook for DirectionEngine verdicts.
 *
 * Connects to /ws/direction and returns the latest verdict.
 * Reconnects automatically on disconnect (2 s backoff).
 */
import { useEffect, useRef, useState } from 'react'

export interface DirectionVote {
  name: string
  vote: number   // +1 CALL, -1 PUT, 0 ABSTAIN
  reason: string
}

export interface GateStatus {
  vix?: number | null
  vix_min?: number
  vix_ok?: boolean
  hour_et?: number | null
  session_ok?: boolean
  session_label?: string
  all_frames_gate?: boolean
  two_m_threshold?: number
  gates_active?: boolean
  abstain_reasons?: string[]
}

export interface DirectionFrame {
  tf: string         // "1m" | "2m" | "3m" | "5m"
  net: number        // weighted net score for this frame (call_pts − put_pts)
  calls: number
  puts: number
  abstains: number
  lean: 'CALL' | 'PUT' | 'FLAT'
}

export interface DirectionVerdict {
  available: boolean
  direction: 'CALL' | 'PUT' | null
  label: 'CALL' | 'PUT' | 'ABSTAIN' | 'UNAVAILABLE' | 'ERROR'
  net_score: number
  call_count: number
  put_count: number
  abstain_count: number
  summary: string
  symbol: string
  votes: DirectionVote[]
  gate_status?: GateStatus
  // Per-frame breakdown — actionable context on ABSTAIN
  frames?: DirectionFrame[]
  threshold?: number          // |net| required for CALL/PUT (typically 6)
  ema_stack_2m?: number       // +1 CALL / -1 PUT / 0 abstain — 2m gatekeeper
  progress_hint?: string      // human-readable abstain reason
}

interface DirectionState {
  verdict: DirectionVerdict | null
  connected: boolean
  lastUpdated: Date | null
}

const RECONNECT_DELAY_MS = 2000

export function useDirectionEngine(): DirectionState {
  const [state, setState] = useState<DirectionState>({
    verdict: null,
    connected: false,
    lastUpdated: null,
  })

  const wsRef = useRef<WebSocket | null>(null)
  const mountedRef = useRef(true)
  const timerRef = useRef<ReturnType<typeof setTimeout> | null>(null)

  useEffect(() => {
    mountedRef.current = true

    const connect = () => {
      if (!mountedRef.current) return

      const protocol = window.location.protocol === 'https:' ? 'wss' : 'ws'
      const ws = new WebSocket(`${protocol}://${window.location.host}/ws/direction`)
      wsRef.current = ws

      ws.onopen = () => {
        if (!mountedRef.current) return
        setState((prev) => ({ ...prev, connected: true }))
      }

      ws.onmessage = (event) => {
        if (!mountedRef.current) return
        try {
          const msg = JSON.parse(event.data)
          if (msg?.type === 'direction' && msg?.data) {
            setState({
              verdict: msg.data as DirectionVerdict,
              connected: true,
              lastUpdated: new Date(),
            })
          }
        } catch {
          // ignore malformed frames
        }
      }

      ws.onclose = () => {
        if (!mountedRef.current) return
        setState((prev) => ({ ...prev, connected: false }))
        timerRef.current = setTimeout(connect, RECONNECT_DELAY_MS)
      }

      ws.onerror = () => {
        // onclose fires after onerror — reconnect handled there
      }
    }

    connect()

    return () => {
      mountedRef.current = false
      if (timerRef.current) clearTimeout(timerRef.current)
      if (wsRef.current) {
        wsRef.current.onclose = null
        wsRef.current.close()
      }
    }
  }, [])

  return state
}
