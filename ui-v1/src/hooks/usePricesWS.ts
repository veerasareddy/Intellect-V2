import { useEffect, useRef, useState } from "react";
import { wsUrl } from "../config";

/**
 * @deprecated Use wsManager.open('prices', { path: '/ws/prices', ... }) directly
 * or consume from liveStore via the /ws/live rail. This hook is unused and retained
 * only for reference. Will be removed in a future cleanup pass.
 *
 * usePricesWS — live prices WebSocket with automatic reconnect.
 *
 * Previously used a raw WebSocket with no reconnect logic, meaning any
 * backend restart or transient network hiccup silently killed price updates
 * for the entire session until the page was reloaded.
 *
 * Now uses the same exponential-backoff reconnect pattern as all other WS
 * hooks (500ms base → 30s max, infinite retries).
 */
export function usePricesWS() {
  const [prices, setPrices] = useState<any[]>([]);
  const wsRef = useRef<WebSocket | null>(null);
  const reconnectRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const backoffRef = useRef(500);
  const mountedRef = useRef(true);

  useEffect(() => {
    mountedRef.current = true;
    backoffRef.current = 500;

    const connect = () => {
      if (!mountedRef.current) return;

      const ws = new WebSocket(wsUrl("/ws/prices"));
      wsRef.current = ws;

      ws.onopen = () => {
        if (!mountedRef.current) { ws.close(); return; }
        backoffRef.current = 500; // reset backoff on successful connect
      };

      ws.onmessage = (event) => {
        if (!mountedRef.current) return;
        try {
          const msg = JSON.parse(event.data);
          if (msg.type === "prices") {
            setPrices(msg.data);
          }
        } catch { /* ignore malformed */ }
      };

      ws.onerror = () => {
        // onclose fires after onerror — reconnect handled there
      };

      ws.onclose = () => {
        if (!mountedRef.current) return;
        const delay = Math.min(backoffRef.current, 30_000);
        backoffRef.current = Math.min(delay * 2, 30_000);
        reconnectRef.current = setTimeout(connect, delay);
      };
    };

    connect();

    return () => {
      mountedRef.current = false;
      if (reconnectRef.current) clearTimeout(reconnectRef.current);
      if (wsRef.current) {
        wsRef.current.onclose = null; // prevent reconnect on intentional close
        wsRef.current.close();
      }
    };
  }, []);

  return prices;
}
