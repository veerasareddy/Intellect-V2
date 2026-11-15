// V2: install the in-browser mock backend before anything else runs (no network, no V1 backend).
import './mock/install'
import React from 'react'
import ReactDOM from 'react-dom/client'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import * as Sentry from '@sentry/react'
import App from './app/App'
import { wsManager } from './live/wsManager'
import './theme/globals.css'

// ── Sentry — error tracking (no-ops when DSN env var is unset) ────────────
if (import.meta.env.VITE_SENTRY_DSN) {
  Sentry.init({
    dsn: import.meta.env.VITE_SENTRY_DSN,
    environment: import.meta.env.MODE,
    tracesSampleRate: 0.0, // Error-only capture — no perf tracing overhead
  })
}

// Close all WebSocket connections immediately on page unload/refresh.
// Without this, the old page's sockets can overlap with the new page's
// sockets during a refresh, doubling memory pressure from incoming messages.
window.addEventListener('beforeunload', () => {
  wsManager.freeze()
})

const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      // Garbage-collect unused query cache entries after 60s (default is 5min
      // which allows dozens of stale entries to pile up during navigation).
      gcTime: 60_000,
      // Disable automatic refetch on window focus — we use WebSockets for
      // real-time data, so refetchOnWindowFocus just adds load on tab switch.
      refetchOnWindowFocus: false,
      // Limit retries — default is 3 which can pile up when backend is down.
      retry: 2,
      retryDelay: (attemptIndex) => Math.min(1000 * 2 ** attemptIndex, 10_000),
    },
  },
})

ReactDOM.createRoot(document.getElementById('root')!).render(
  <Sentry.ErrorBoundary fallback={<p>Something went wrong. Check console for details.</p>}>
    <QueryClientProvider client={queryClient}>
      <App />
    </QueryClientProvider>
  </Sentry.ErrorBoundary>,
)

// Start the multiplexed real-time rail bridge (GAP 5 fix: one push channel for all data)
import { startLiveRailBridge } from './live/liveRailBridge'
startLiveRailBridge()
