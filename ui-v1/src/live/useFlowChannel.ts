/**
 * Hook to subscribe to /ws/flow/{symbol} and push to live store.
 */

import { useEffect } from 'react'
import { wsManager } from './wsManager'
import { useLiveStore } from '../store/liveStore'
import type { FlowMessage } from '../types/ws'

export function useFlowChannel(symbol: 'SPX' | 'ES') {
  const setFlow = useLiveStore((s) => s.setFlow)
  const setConnection = useLiveStore((s) => s.setConnection)

  useEffect(() => {
    const channelName = `flow-${symbol}`
    const dispose = wsManager.open(channelName, {
      path: `/ws/flow/${symbol}`,
      onMessage: (data) => {
        setFlow(symbol, data as FlowMessage)
      },
      onStateChange: (state) => {
        setConnection(channelName, state)
      },
    })
    return dispose
  }, [symbol, setFlow, setConnection])
}
