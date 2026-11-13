/**
 * useVix — event-driven VIX feed for the Manual Orders header badge (L.11).
 *
 * Primary: subscribes to ``/ws/prices`` via wsManager and reads the VIX entry
 * from the pushed snapshot. Updates the moment the price-feed ticks the VIX.
 *
 * Fallback: short REST poll against ``/api/prices`` while the WS is
 * connecting or after a disconnect.
 *
 * Migrated from hand-rolled WebSocket to wsManager for unified reconnect,
 * zombie detection, and tab-visibility handling.
 */
import { useEffect, useRef, useState } from 'react'
import { wsManager } from '../live/wsManager'
import { getPrices } from '../services/api'

export function useVix(): { value: number | null; connected: boolean } {
  const [value, setValue] = useState<number | null>(null)
  const [connected, setConnected] = useState(false)
  const pollRef = useRef<ReturnType<typeof setInterval> | null>(null)
  const mountedRef = useRef(true)
  const wsActiveRef = useRef(false)

  useEffect(() => {
    mountedRef.current = true

    const stopPoll = () => {
      if (pollRef.current) {
        clearInterval(pollRef.current)
        pollRef.current = null
      }
    }

    const pollOnce = async () => {
      if (!mountedRef.current || wsActiveRef.current) return
      try {
        const data: any = await getPrices()
        if (!mountedRef.current || wsActiveRef.current) return
        const rows = Array.isArray(data?.data) ? data.data : []
        const vix = rows.find((r: any) => r?.symbol === 'VIX')
        if (vix && typeof vix.last === 'number') setValue(vix.last)
      } catch { /* ignore */ }
    }

    const startPoll = () => {
      if (pollRef.current) return
      pollOnce()
      pollRef.current = setInterval(pollOnce, 2_000)
    }

    // Start REST poll immediately so VIX appears before WS connects
    startPoll()

    const dispose = wsManager.open('vix-prices', {
      path: '/ws/prices',
      onMessage: (msg: any) => {
        if (!mountedRef.current) return
        if (msg?.type !== 'prices') return

        const payload = msg.data
        let last: number | null = null
        if (Array.isArray(payload)) {
          const row = payload.find((r: any) => r?.symbol === 'VIX')
          if (row && typeof row.last === 'number') last = row.last
        } else if (payload && typeof payload === 'object') {
          const row = payload.VIX
          if (row && typeof row.last === 'number') last = row.last
        }
        if (last != null) {
          if (!wsActiveRef.current) {
            wsActiveRef.current = true
            stopPoll()
          }
          setValue(last)
        }
      },
      onStateChange: (state) => {
        if (!mountedRef.current) return
        if (state === 'connected') {
          setConnected(true)
        } else {
          setConnected(false)
          wsActiveRef.current = false
          startPoll()
        }
      },
    })

    return () => {
      mountedRef.current = false
      stopPoll()
      dispose()
    }
  }, [])

  return { value, connected }
}
