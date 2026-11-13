import { useEffect, useState } from 'react'
import type { Envelope, FlowSnapshot } from '../types/api'
import { wsManager } from '../live/wsManager'

/**
 * useFlowSocket — live options flow WebSocket via wsManager (REQ-L3, L.11).
 *
 * Migrated from hand-rolled WebSocket to wsManager for unified:
 *   - Exponential-backoff reconnect (500ms → 30s)
 *   - Zombie detection (10s threshold)
 *   - Tab-visibility reconnect
 *   - Shared connection state tracking
 */
export function useFlowSocket(symbol: 'SPX' | 'ES') {
  const [data, setData] = useState<Envelope<FlowSnapshot> | null>(null)

  useEffect(() => {
    const channelName = `flow-socket-${symbol}`

    const dispose = wsManager.open(channelName, {
      path: `/ws/flow/${symbol}`,
      onMessage: (msg) => {
        if (msg && typeof msg === 'object') {
          setData(msg as Envelope<FlowSnapshot>)
        }
      },
    })

    return dispose
  }, [symbol])

  return data
}
