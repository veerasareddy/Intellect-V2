/**
 * useSpreadWebSocket — Real-time hook for /ws/spreads events.
 *
 * Delivers typed spread lifecycle events from the SpreadEventBus via the
 * dedicated /ws/spreads WebSocket endpoint. The page reacts to events
 * immediately (< 1s) instead of waiting for the 3-5s REST poll cycle.
 *
 * Event types received:
 *   snapshot        — initial state on connect (working_orders, open_positions, history)
 *   order_submitted — a spread order was placed and acknowledged
 *   order_filled    — a spread order filled; position is now open
 *   order_cancelled — a working order was cancelled
 *   position_closed — a position was closed (target, shield, manual)
 *   price_tick      — live P&L / current_value batch update (≤ 500ms)
 *   ping            — keepalive (caller can ignore)
 *
 * Reconnect behaviour:
 *   Uses the shared wsManager for exponential-backoff reconnect (500ms → 30s).
 *   On reconnect the server sends a fresh snapshot, restoring full state.
 *
 * Usage:
 *   const { connected, lastEvent } = useSpreadWebSocket(onEvent)
 *
 *   where onEvent: (event: SpreadWsEvent) => void is a stable callback
 *   (wrap in useCallback or ref to avoid re-registering on every render).
 */
import { useEffect, useRef, useState } from 'react'
import { wsManager } from '../live/wsManager'

// ─────────────────────────────────────────────────────────────────────────────
// Types
// ─────────────────────────────────────────────────────────────────────────────

export type SpreadWsEventType =
  | 'snapshot'
  | 'order_submitted'
  | 'order_filled'
  | 'order_cancelled'
  | 'position_closed'
  | 'price_tick'
  | 'ping'

export interface SpreadWsEvent {
  type: SpreadWsEventType
  ts: string
  payload: Record<string, unknown>
}

export interface SpreadSnapshotPayload {
  working_orders: unknown[]
  open_positions: unknown[]
  history: unknown[]
}

export interface SpreadPriceTick {
  trade_id: string
  current_value: number | null
  pnl_dollars: number | null
  pnl_percent: number | null
  status?: string
}

export interface UseSpreadWebSocketResult {
  /** True when the WebSocket is connected and delivering events */
  connected: boolean
  /** Timestamp of the last received event (for stale-data indicators) */
  lastEventTs: Date | null
}

// ─────────────────────────────────────────────────────────────────────────────
// Hook
// ─────────────────────────────────────────────────────────────────────────────

const WS_CHANNEL_KEY = 'spread-ws-hook'

export function useSpreadWebSocket(
  onEvent: (event: SpreadWsEvent) => void
): UseSpreadWebSocketResult {
  const [connected, setConnected] = useState(false)
  const [lastEventTs, setLastEventTs] = useState<Date | null>(null)

  // Stable ref so wsManager callback doesn't re-register on every render
  const onEventRef = useRef(onEvent)
  useEffect(() => {
    onEventRef.current = onEvent
  }, [onEvent])

  useEffect(() => {
    const dispose = wsManager.open(WS_CHANNEL_KEY, {
      path: '/ws/spreads',
      onMessage: (rawMessage: unknown) => {
        // wsManager delivers the already-parsed JSON object
        const msg = rawMessage as Record<string, unknown>
        const type = (msg?.type ?? msg?.data) as string | undefined
        if (!type) return

        // Ignore keepalive pings — don't update lastEventTs for pings
        if (type === 'ping') return

        const event: SpreadWsEvent = {
          type: type as SpreadWsEventType,
          ts: (msg?.ts as string) ?? new Date().toISOString(),
          payload: (msg?.payload as Record<string, unknown>) ?? {},
        }

        setLastEventTs(new Date())
        onEventRef.current(event)
      },
      onStateChange: (state) => {
        setConnected(state === 'connected')
      },
    })

    return dispose
  }, []) // Empty deps — wsManager channel is keyed by WS_CHANNEL_KEY

  return { connected, lastEventTs }
}
