/**
 * useOrdersSocket — REQ-3.1
 *
 * Replaced the raw WebSocket (no reconnect) with wsManager which provides
 * full exponential-backoff reconnect, connection state tracking, and
 * zero-gap recovery. A raw WS with no reconnect is unacceptable on a live
 * trading system — if the connection drops, orders data goes permanently
 * stale until the component unmounts.
 */
import { useEffect, useState } from 'react'
import { wsManager } from '../live/wsManager'
import type { ConnectionState } from '../types/ws'

export interface OrdersSocketResult {
  message: unknown | null
  state: ConnectionState
}

export function useOrdersSocket(): OrdersSocketResult {
  const [message, setMessage] = useState<unknown | null>(null)
  const [state, setState] = useState<ConnectionState>('connecting')

  useEffect(() => {
    const dispose = wsManager.open('orders-socket-hook', {
      path: '/ws/orders',
      onMessage: (data) => {
        setMessage(data)
      },
      onStateChange: (s) => {
        setState(s)
      },
    })

    return dispose
  }, [])

  return { message, state }
}
