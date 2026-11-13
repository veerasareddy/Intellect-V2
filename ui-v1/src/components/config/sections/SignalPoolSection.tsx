/**
 * Signal Pool Section — Elite Grade, User-Oriented
 *
 * Shows the live in-memory SignalPool: every scanner that has recently fired
 * and what it reported. Updates every 5 seconds automatically.
 *
 * What is the Signal Pool?
 *   Scanners publish their latest fired signal here. The strategy engine reads
 *   this pool on every cycle and decides whether to place a trade. Only the
 *   MOST RECENT signal per scanner is kept — older signals are overwritten.
 */

import { useState, useEffect } from 'react'
import { useSignalPool } from '../../../hooks/useConfig'
import type { SignalPoolEntry } from '../../../services/api'

// ── Helpers ────────────────────────────────────────────────────────

function formatAge(seconds: number | null): string {
  if (seconds === null) return '—'
  if (seconds < 60) return `${Math.round(seconds)}s ago`
  const m = Math.floor(seconds / 60)
  const s = Math.round(seconds % 60)
  return `${m}m ${s}s ago`
}

function freshnessClass(seconds: number | null): string {
  if (seconds === null) return 'sp-age-unknown'
  if (seconds < 30)  return 'sp-age-hot'
  if (seconds < 120) return 'sp-age-warm'
  if (seconds < 300) return 'sp-age-cool'
  return 'sp-age-cold'
}

function freshnessLabel(seconds: number | null): string {
  if (seconds === null) return 'Unknown'
  if (seconds < 30)  return '🔴 Hot'
  if (seconds < 120) return '🟡 Warm'
  if (seconds < 300) return '🔵 Fresh'
  return '⚪ Stale'
}

function dirClass(dir: string): string {
  const d = dir?.toUpperCase()
  if (d === 'CALL') return 'sp-call'
  if (d === 'PUT')  return 'sp-put'
  return 'sp-dir-neutral'
}

function formatPrice(p: number | null): string {
  if (p === null || p === undefined) return '—'
  return p.toLocaleString(undefined, { minimumFractionDigits: 2, maximumFractionDigits: 2 })
}

// ── Ticker (for live age ticking) ─────────────────────────────────
// Only ticks when the document is visible — prevents wasted re-renders
// when the tab is hidden or the page isn't active.
function useTicker(ms = 1000) {
  const [, set] = useState(0)
  useEffect(() => {
    let id: ReturnType<typeof setInterval> | null = null
    const start = () => { if (!id) id = setInterval(() => set(n => n + 1), ms) }
    const stop = () => { if (id) { clearInterval(id); id = null } }

    // Only tick when document is visible
    if (document.visibilityState === 'visible') start()

    const onVisChange = () => {
      if (document.visibilityState === 'visible') start()
      else stop()
    }
    document.addEventListener('visibilitychange', onVisChange)
    return () => {
      stop()
      document.removeEventListener('visibilitychange', onVisChange)
    }
  }, [ms])
}

// ── Explainer ─────────────────────────────────────────────────────

function WhatIsPool() {
  const [open, setOpen] = useState(false)
  return (
    <div className="sc-explainer">
      <div className="sc-explainer-header" onClick={() => setOpen(v => !v)}>
        <span className="sc-explainer-icon">📶</span>
        <div className="sc-explainer-title-block">
          <span className="sc-explainer-title">What is the Signal Pool?</span>
          <span className="sc-explainer-sub">
            Every scanner that fires publishes here. The strategy engine reads this pool to decide if a trade should be placed. This is the <strong>live feed of scanner activity</strong>.
          </span>
        </div>
        <span className="sc-explainer-toggle">{open ? '▲' : '▼'}</span>
      </div>
      {open && (
        <div className="sc-explainer-body">
          <div className="sc-explainer-grid">
            <div className="sc-explainer-card">
              <span className="sc-explainer-card-icon">🔴</span>
              <div>
                <div className="sc-explainer-card-title">Hot (under 30s)</div>
                <div className="sc-explainer-card-text">
                  Signal just fired. The strategy engine is likely evaluating it right now to decide whether to place a trade.
                </div>
              </div>
            </div>
            <div className="sc-explainer-card">
              <span className="sc-explainer-card-icon">🟡</span>
              <div>
                <div className="sc-explainer-card-title">Warm (30s – 2min)</div>
                <div className="sc-explainer-card-text">
                  Signal is still fresh and within the typical strategy evaluation window. It may still lead to a trade if conditions are met.
                </div>
              </div>
            </div>
            <div className="sc-explainer-card">
              <span className="sc-explainer-card-icon">🔵</span>
              <div>
                <div className="sc-explainer-card-title">Fresh (2–5min)</div>
                <div className="sc-explainer-card-text">
                  Signal is a few minutes old. Depending on the scanner's configured max-age window, it may still be acted on.
                </div>
              </div>
            </div>
            <div className="sc-explainer-card">
              <span className="sc-explainer-card-icon">⚪</span>
              <div>
                <div className="sc-explainer-card-title">Stale (5min+)</div>
                <div className="sc-explainer-card-text">
                  Signal has aged past most strategy windows. It will be ignored on the next scan cycle. Only 1 signal per scanner is kept — newer signals overwrite old ones.
                </div>
              </div>
            </div>
          </div>
        </div>
      )}
    </div>
  )
}

// ── Main Component ─────────────────────────────────────────────────

export function SignalPoolSection() {
  const { data, isLoading, refetch, dataUpdatedAt } = useSignalPool()
  const [expandedId, setExpandedId] = useState<string | null>(null)
  const [dirFilter, setDirFilter] = useState<'all' | 'CALL' | 'PUT'>('all')
  const [search, setSearch] = useState('')

  useTicker() // re-render every second so ages tick live

  const payload = data?.data as { signals?: SignalPoolEntry[]; pool_available?: boolean; total?: number } | undefined
  const poolAvailable = payload?.pool_available ?? false
  const raw: SignalPoolEntry[] = payload?.signals ?? []

  // Adjust ages: dataUpdatedAt is when the query resolved; add elapsed time
  const elapsed = dataUpdatedAt ? (Date.now() - dataUpdatedAt) / 1000 : 0
  const signals = raw.map(s => ({
    ...s,
    age_seconds: s.age_seconds !== null ? s.age_seconds + elapsed : null,
  }))

  const hotCount  = signals.filter(s => (s.age_seconds ?? 999) < 30).length
  const warmCount = signals.filter(s => { const a = s.age_seconds ?? 999; return a >= 30 && a < 120 }).length
  const callCount = signals.filter(s => s.direction?.toUpperCase() === 'CALL').length
  const putCount  = signals.filter(s => s.direction?.toUpperCase() === 'PUT').length

  // Filter
  let pool = dirFilter === 'all' ? signals
    : signals.filter(s => s.direction?.toUpperCase() === dirFilter)

  if (search.trim()) {
    const q = search.toLowerCase()
    pool = pool.filter(s =>
      s.scanner_name?.toLowerCase().includes(q) ||
      s.ticker?.toLowerCase().includes(q) ||
      s.direction?.toLowerCase().includes(q)
    )
  }

  if (isLoading) {
    return (
      <div className="sc-loading">
        <span className="sc-loading-icon">📶</span>
        <span className="sc-loading-text">Loading signal pool…</span>
      </div>
    )
  }

  if (!poolAvailable) {
    return (
      <div className="sp-unavailable">
        <div className="sp-unavailable-icon">🔌</div>
        <div className="sp-unavailable-title">Signal Pool not connected</div>
        <div className="sp-unavailable-body">
          The signal pool is only available when the trading engine is running. Start the engine and the pool will appear here automatically. This is normal in Paper / offline mode when no scanner process is active.
        </div>
      </div>
    )
  }

  return (
    <div className="sc-root">

      {/* ── Explainer ──────────────────────────────────────── */}
      <WhatIsPool />

      {/* ── Live activity bar ──────────────────────────────── */}
      <div className="sp-activity-bar">
        <div className="sp-activity-left">
          <span className={`sp-pulse-dot ${hotCount > 0 ? 'sp-pulse-hot' : 'sp-pulse-idle'}`} />
          <span className="sp-activity-status">
            {signals.length === 0
              ? 'No signals in pool — scanners have not fired recently'
              : hotCount > 0
                ? <><strong>{hotCount} hot signal{hotCount !== 1 ? 's' : ''}</strong> — strategy engine is evaluating</>
                : <><strong>{signals.length} signal{signals.length !== 1 ? 's' : ''}</strong> in pool — waiting for next scan cycle</>
            }
          </span>
        </div>
        <div className="sp-activity-pills">
          {hotCount > 0  && <span className="sp-pill sp-pill-hot">{hotCount} Hot</span>}
          {warmCount > 0 && <span className="sp-pill sp-pill-warm">{warmCount} Warm</span>}
          {callCount > 0 && <span className="sp-pill sp-c">{callCount} CALL</span>}
          {putCount > 0  && <span className="sp-pill sp-p">{putCount} PUT</span>}
          <span className="sp-pill sp-pill-total">{signals.length} Total</span>
        </div>
      </div>

      {/* ── Toolbar ────────────────────────────────────────── */}
      <div className="sc-toolbar">
        <div className="sc-toolbar-left">
          <div className="sc-tabs">
            {(['all', 'CALL', 'PUT'] as const).map(d => (
              <button
                key={d}
                className={`sc-tab ${dirFilter === d ? 'sc-tab-on' : ''}`}
                onClick={() => setDirFilter(d)}
              >
                {d === 'all' ? `All (${signals.length})` : d === 'CALL' ? `📗 CALL (${callCount})` : `📕 PUT (${putCount})`}
              </button>
            ))}
          </div>
          <div className="sc-search-wrap">
            <span className="sc-search-icon">⌕</span>
            <input
              className="sc-search"
              placeholder="Scanner, ticker…"
              value={search}
              onChange={e => setSearch(e.target.value)}
            />
            {search && <button className="sc-search-x" onClick={() => setSearch('')}>✕</button>}
          </div>
        </div>
        <div className="sc-toolbar-right">
          <span className="sp-auto-note">Auto-refreshes every 5s</span>
          <button className="sc-btn-ghost" onClick={() => refetch()}>↻ Refresh</button>
        </div>
      </div>

      {/* ── Empty state ──────────────────────────────────────── */}
      {signals.length === 0 ? (
        <div className="sc-empty">
          <div className="sc-empty-icon">📡</div>
          <div className="sc-empty-title">Signal pool is empty</div>
          <div className="sc-empty-body">
            No scanners have fired recently. Signals appear here the moment a scanner detects a setup and publishes. They expire as new signals overwrite old ones.
          </div>
        </div>
      ) : pool.length === 0 ? (
        <div className="sc-empty">
          <div className="sc-empty-icon">🔍</div>
          <div className="sc-empty-title">No matches</div>
          <div className="sc-empty-body">Try adjusting the filter or search.</div>
        </div>
      ) : (

        /* ── Signal cards ────────────────────────────────────── */
        <div className="sp-grid">
          {pool.map((s, i) => {
            const id = `${s.scanner_name}|${i}`
            const expanded = expandedId === id
            const ageCls = freshnessClass(s.age_seconds)
            const dir = s.direction?.toUpperCase()

            return (
              <div
                key={id}
                className={`sp-card sp-card-${ageCls} ${expanded ? 'sp-card-open' : ''}`}
                onClick={() => setExpandedId(expanded ? null : id)}
                role="button"
                tabIndex={0}
                onKeyDown={e => e.key === 'Enter' && setExpandedId(expanded ? null : id)}
              >
                {/* Card header */}
                <div className="sp-card-header">
                  <div className="sp-card-header-left">
                    <span className={`sp-freshdot ${ageCls}`} />
                    <div className="sp-card-names">
                      <span className="sp-scanner">{s.scanner_name}</span>
                      {s.ticker && <span className="sp-ticker">{s.ticker}</span>}
                    </div>
                  </div>
                  <div className="sp-card-header-right">
                    {dir && (
                      <span className={`sc-dir-badge ${dirClass(dir)}`}>{dir}</span>
                    )}
                    <span className={`sp-age ${ageCls}`}>{formatAge(s.age_seconds)}</span>
                  </div>
                </div>

                {/* Freshness bar (time since fired, decaying) */}
                <div className="sp-freshness-track">
                  <div
                    className={`sp-freshness-bar ${ageCls}`}
                    style={{ width: `${Math.max(0, 100 - ((s.age_seconds ?? 0) / 300) * 100)}%` }}
                  />
                </div>

                {/* Summary */}
                {s.summary && (
                  <div className="sp-summary">{s.summary}</div>
                )}

                {/* Meta row */}
                <div className="sp-meta">
                  <span className="sp-meta-item">
                    <span className="sp-meta-label">Freshness</span>
                    <span className={`sp-meta-val sp-freshness-label ${ageCls}`}>{freshnessLabel(s.age_seconds)}</span>
                  </span>
                  {s.timeframe && (
                    <span className="sp-meta-item">
                      <span className="sp-meta-label">Timeframe</span>
                      <span className="sp-meta-val sp-mono">{s.timeframe}</span>
                    </span>
                  )}
                  {s.price !== null && (
                    <span className="sp-meta-item">
                      <span className="sp-meta-label">Price</span>
                      <span className="sp-meta-val sp-mono sp-price">{formatPrice(s.price)}</span>
                    </span>
                  )}
                  {s.custom_scanner && (
                    <span className="sp-meta-item">
                      <span className="sp-custom-badge">Custom</span>
                    </span>
                  )}
                  {s.signal_log_id && (
                    <span className="sp-meta-item">
                      <span className="sp-meta-label">Log ID</span>
                      <span className="sp-meta-val sp-mono sp-logid">#{s.signal_log_id}</span>
                    </span>
                  )}
                </div>

                {/* Expanded detail */}
                {expanded && (
                  <div className="sp-detail">
                    <div className="sp-detail-why">
                      <span className="sp-detail-why-icon">💡</span>
                      <span>
                        {s.direction === 'CALL'
                          ? 'This scanner detected bullish conditions and fired a CALL signal. The strategy engine will evaluate if a CALL trade should be placed based on active lane configuration.'
                          : s.direction === 'PUT'
                            ? 'This scanner detected bearish conditions and fired a PUT signal. The strategy engine will evaluate if a PUT trade should be placed based on active lane configuration.'
                            : 'Scanner fired a signal. The strategy engine will evaluate based on active lane configuration.'}
                      </span>
                    </div>
                    <div className="sp-detail-grid">
                      {[
                        ['Scanner', s.scanner_name],
                        ['Ticker', s.ticker || '—'],
                        ['Direction', dir || '—'],
                        ['Timeframe', s.timeframe || '—'],
                        ['Price', formatPrice(s.price)],
                        ['Age', formatAge(s.age_seconds)],
                        ['Freshness', freshnessLabel(s.age_seconds)],
                        ['Log ID', s.signal_log_id ? `#${s.signal_log_id}` : '—'],
                        ['Type', s.custom_scanner ? 'Custom scanner' : 'Built-in scanner'],
                        ['Fired at', s.timestamp ? new Date(s.timestamp * 1000).toLocaleTimeString() : '—'],
                      ].map(([lbl, val]) => (
                        <div key={lbl} className="sp-detail-item">
                          <span className="sc-detail-label">{lbl}</span>
                          <span className="sc-detail-val sc-mono">{val}</span>
                        </div>
                      ))}
                    </div>
                    {Object.keys(s.raw).length > 0 && (
                      <details className="sp-raw">
                        <summary className="sp-raw-summary">Raw signal fields</summary>
                        <div className="sp-raw-grid">
                          {Object.entries(s.raw).map(([k, v]) => (
                            <div key={k} className="sp-detail-item">
                              <span className="sc-detail-label">{k}</span>
                              <span className="sc-detail-val sc-mono">{String(v)}</span>
                            </div>
                          ))}
                        </div>
                      </details>
                    )}
                  </div>
                )}
              </div>
            )
          })}
        </div>
      )}

      {/* ── Footer ───────────────────────────────────────────── */}
      {signals.length > 0 && (
        <div className="sc-footer">
          <span className="sc-footer-left">
            <span className="sc-refresh-dot" />
            Pool live · {pool.length} of {signals.length} shown
          </span>
          <span className="sc-footer-right">Click a card to see what triggered the signal</span>
        </div>
      )}
    </div>
  )
}
