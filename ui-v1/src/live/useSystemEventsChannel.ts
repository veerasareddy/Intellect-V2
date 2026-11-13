/**
 * Hook to subscribe to /ws/system/events and push to live store.
 */

import { useEffect } from 'react'
import { wsManager } from './wsManager'
import { useLiveStore } from '../store/liveStore'
import type { SystemEventMessage } from '../types/ws'

export function useSystemEventsChannel() {
  const addSystemEvent = useLiveStore((s) => s.addSystemEvent)
  const setConnection = useLiveStore((s) => s.setConnection)

  useEffect(() => {
    const dispose = wsManager.open('system-events', {
      path: '/ws/system/events',
      onMessage: (data) => {
        // The server sends {type:'keepalive'} on a quiet stream so the zombie
        // detector does not tear the socket down every ~12 s. It is not an event.
        if ((data as { type?: string })?.type === 'keepalive') return
        addSystemEvent(data as SystemEventMessage)
      },
      onStateChange: (state) => {
        setConnection('system-events', state)
      },
    })
    return dispose
  }, [addSystemEvent, setConnection])
}
