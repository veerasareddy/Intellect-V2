import { useEffect } from 'react'
import type { DeltaLadderSnapshot } from '../../types/manual-orders'
import { getOptionBarsFull } from '../../services/api'

// ── Chart pre-warm: fire background bar requests for all delta 0.10–0.70 strikes ──
// Purpose: by calling /health/option-bars-full for every visible strike as soon as the
// chain loads, we achieve two things simultaneously:
//   1. Trigger OCBC on-demand backfill (skip_pacing=True) for any cold strike —
//      far-OTM strikes outside the startup ATM window get their IBKR/DXFeed bars
//      fetched immediately instead of waiting for the next cold-strike sweep.
//   2. Warm the server-side 2-min response cache (HA + EMA 8/21/50 + Moxy computation
//      takes 300-400ms; cached result is served in <1ms on next request).
//
// Result: clicking the 👁 eye icon on any delta 10–70 strike opens the chart
// with full candles instantly — the data is already in cache by the time the
// user clicks.
//
// Batching: 2 concurrent warmers, next batch fires 250ms after the batch finishes.
// Near-ATM strikes (delta closest to 0.40) warm first. KIRO-06 fix 7: 4 in flight
// held 4 of the browser's 6 connections for ~3 s after every chain load, so a BUY
// POST could queue behind them; in-flight requests are now aborted on cleanup.
export function useOptionBarsPrewarm(snapshot: DeltaLadderSnapshot | null | undefined): void {
  useEffect(() => {
    if (!snapshot?.symbol || !snapshot.calls?.length) return

    const sym     = snapshot.symbol

    // Collect delta 0.10–0.70 strikes for both sides; sort near-ATM first
    // so the most-clicked strikes are ready first.
    type WarmTarget = { strike: number; right: 'C' | 'P' }
    const targets: WarmTarget[] = []
    for (const row of snapshot.calls) {
      const d = row.delta != null ? Math.abs(row.delta) : null
      if (d != null && d >= 0.10 && d <= 0.70)
        targets.push({ strike: row.strike, right: 'C' })
    }
    for (const row of snapshot.puts) {
      const d = row.delta != null ? Math.abs(row.delta) : null
      if (d != null && d >= 0.10 && d <= 0.70)
        targets.push({ strike: row.strike, right: 'P' })
    }
    // Near-ATM first (delta closest to 0.40 = most actively traded)
    const sorted = targets.slice().sort((a, b) => {
      const da = snapshot.calls.find(r => r.strike === a.strike)?.delta
        ?? snapshot.puts.find(r => r.strike === a.strike)?.delta ?? 0
      const db = snapshot.calls.find(r => r.strike === b.strike)?.delta
        ?? snapshot.puts.find(r => r.strike === b.strike)?.delta ?? 0
      return Math.abs(Math.abs(da) - 0.40) - Math.abs(Math.abs(db) - 0.40)
    })

    if (sorted.length === 0) return

    // One controller per chain: cleanup (symbol/expiry change, unmount) aborts
    // every in-flight request, not just the scheduling of the next batch.
    const controller = new AbortController()
    const { signal } = controller
    const CONCURRENCY = 2    // requests in flight at once (Chrome allows 6 per origin; orders need the rest)
    const BATCH_GAP_MS = 250 // ms between batches (lets server breathe)
    const N_BARS_WARM = 300  // must match OptionChartModal N_BARS constant

    const warmOne = async (t: WarmTarget): Promise<void> => {
      if (signal.aborted) return
      try {
        // The response is discarded: only the server-side cache is warmed, so an
        // aborted or failed prewarm leaves no client-side data behind.
        await getOptionBarsFull(sym, t.strike, t.right, N_BARS_WARM, 120, signal)
      } catch { /* fire-and-forget — aborts are expected; errors are handled when the chart opens */ }
    }

    let gapTimer: ReturnType<typeof setTimeout> | undefined
    const runBatch = (startIdx: number): void => {
      if (signal.aborted || startIdx >= sorted.length) return
      const batch = sorted.slice(startIdx, startIdx + CONCURRENCY)
      void Promise.all(batch.map(warmOne)).then(() => {
        if (!signal.aborted) gapTimer = setTimeout(() => runBatch(startIdx + CONCURRENCY), BATCH_GAP_MS)
      })
    }

    // Start once the browser is idle after the chain has rendered, so the first
    // paint and user clicks are not competing with the prewarm. Fallback when
    // requestIdleCallback is unavailable: a short delay.
    const idle = globalThis as {
      requestIdleCallback?: (cb: () => void, opts?: { timeout: number }) => number
      cancelIdleCallback?: (id: number) => void
    }
    let idleId: number | undefined
    let kickoff: ReturnType<typeof setTimeout> | undefined
    if (typeof idle.requestIdleCallback === 'function') {
      idleId = idle.requestIdleCallback(() => runBatch(0), { timeout: 2000 })
    } else {
      kickoff = setTimeout(() => runBatch(0), 300)
    }
    return () => {
      controller.abort()
      clearTimeout(kickoff)
      clearTimeout(gapTimer)
      if (idleId !== undefined) idle.cancelIdleCallback?.(idleId)
    }
  // Re-run when symbol or expiry changes (new chain loaded, different 0DTE)
  // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [snapshot?.symbol, snapshot?.chain_expiry])
}
