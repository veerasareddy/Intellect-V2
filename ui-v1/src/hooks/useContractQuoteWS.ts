import { useEffect, useRef, useState, useCallback } from 'react'
import type { ContractQuote } from '../types/manual-orders'
import { fetchContractQuote } from '../services/manualOrdersApi'
import { wsUrl } from '../config'

export function useContractQuoteWS(
  symbol: string,
  strike: number | null,
  right: string | null,
) {
  const [data, setData] = useState<ContractQuote | null>(null)
  const [connected, setConnected] = useState(false)
  const wsRef = useRef<WebSocket | null>(null)
  const pollingRef = useRef<ReturnType<typeof setInterval> | null>(null)
  const reconnectRef = useRef<ReturnType<typeof setTimeout> | null>(null)
  const backoffRef = useRef(1000)
  const mountedRef = useRef(true)
  const paramsRef = useRef({ symbol, strike, right })

  // Keep params ref in sync for the subscription message
  paramsRef.current = { symbol, strike, right }

  const stopPolling = useCallback(() => {
    if (pollingRef.current) {
      clearInterval(pollingRef.current)
      pollingRef.current = null
    }
  }, [])

  const startPolling = useCallback(() => {
    if (strike === null || right === null) return
    stopPolling()
    const s = strike
    const r = right
    const poll = () => {
      fetchContractQuote(symbol, s, r)
        .then((q) => { if (mountedRef.current) setData(q) })
        .catch(() => { /* ignore polling errors */ })
    }
    poll()
    pollingRef.current = setInterval(poll, 2000)
  }, [symbol, strike, right, stopPolling])

  // Send subscription message when params change on an open connection
  useEffect(() => {
    if (strike === null || right === null) return
    const ws = wsRef.current
    if (ws && ws.readyState === WebSocket.OPEN) {
      ws.send(JSON.stringify({ symbol, strike, right }))
    }
  }, [symbol, strike, right])

  useEffect(() => {
    // Don't connect if strike or right is null
    if (strike === null || right === null) {
      setData(null)
      setConnected(false)
      return
    }

    mountedRef.current = true
    backoffRef.current = 1000

    const connect = () => {
      if (!mountedRef.current) return

      const ws = new WebSocket(wsUrl('/ws/v2/manual/contract-quote'))
      wsRef.current = ws

      ws.onopen = () => {
        if (!mountedRef.current) { ws.close(); return }
        setConnected(true)
        stopPolling()
        backoffRef.current = 1000
        const p = paramsRef.current
        if (p.strike !== null && p.right !== null) {
          ws.send(JSON.stringify({ symbol: p.symbol, strike: p.strike, right: p.right }))
        }
      }

      ws.onmessage = (event) => {
        try {
          const msg = JSON.parse(event.data)
          // Skip non-quote messages (status, heartbeat, etc.)
          // A valid quote always has contract_key and strike
          if (!msg.contract_key || msg.strike == null) return
          if (mountedRef.current) setData(msg as ContractQuote)
        } catch {
          // ignore malformed messages
        }
      }

      ws.onclose = () => {
        if (!mountedRef.current) return
        setConnected(false)
        startPolling()
        const delay = Math.min(backoffRef.current, 30000)
        backoffRef.current = delay * 2
        reconnectRef.current = setTimeout(connect, delay)
      }

      ws.onerror = () => {
        // onclose will fire after onerror, triggering reconnect
      }
    }

    connect()

    return () => {
      mountedRef.current = false
      stopPolling()
      if (reconnectRef.current) clearTimeout(reconnectRef.current)
      if (wsRef.current) {
        wsRef.current.onclose = null
        wsRef.current.close()
      }
    }
  }, [symbol, strike, right, startPolling, stopPolling])

  return { data, connected }
}
