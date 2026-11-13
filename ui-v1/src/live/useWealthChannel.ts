/**
 * Hook to subscribe to /ws/wealth and deliver per-model snapshots.
 *
 * Works alongside the existing TanStack/polling path — the page stays
 * functional if the WS connection drops; it just falls back to 10s poll.
 */

import { useEffect } from 'react'
import { wsManager } from './wsManager'
import type { ConnectionState } from '../types/ws'
import type { WealthSnapshot } from '../types/api'

export type WealthWsMessage = {
  type: 'wealth'
  timestamp: string
  seq: number
  models: Record<string, WealthSnapshot>
}

export interface UseWealthChannelOptions {
  onUpdate: (msg: WealthWsMessage) => void
  onStateChange?: (state: ConnectionState) => void
}

const CHANNEL_NAME = 'wealth'

export function useWealthChannel({ onUpdate, onStateChange }: UseWealthChannelOptions): void {
  useEffect(() => {
    const dispose = wsManager.open(CHANNEL_NAME, {
      path: '/ws/wealth',
      onMessage: (data) => {
        const msg = data as Partial<WealthWsMessage>
        if (msg && msg.type === 'wealth' && msg.models) {
          onUpdate(msg as WealthWsMessage)
        }
      },
      onStateChange,
    })
    return dispose
  }, [onUpdate, onStateChange])
}
