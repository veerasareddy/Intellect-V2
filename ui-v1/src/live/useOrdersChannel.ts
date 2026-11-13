/**
 * Hook to subscribe to /ws/orders and push to live store.
 */

import { useEffect } from 'react'
import { wsManager } from './wsManager'
import { useLiveStore } from '../store/liveStore'
import type { OrdersMessage } from '../types/ws'

export function useOrdersChannel() {
  const setOrders = useLiveStore((s) => s.setOrders)
  const setConnection = useLiveStore((s) => s.setConnection)

  useEffect(() => {
    const dispose = wsManager.open('orders', {
      path: '/ws/orders',
      onMessage: (data) => {
        setOrders(data as OrdersMessage)
      },
      onStateChange: (state) => {
        setConnection('orders', state)
      },
    })
    return dispose
  }, [setOrders, setConnection])
}
