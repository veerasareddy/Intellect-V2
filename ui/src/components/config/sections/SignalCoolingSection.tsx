/**
 * Signal Cooling Section — Elite Grade, User-Oriented
 *
 * Guiding principle: a user who has never seen this page should
 * immediately understand WHAT is happening, WHY, and WHAT to do.
 */

import { useState, useEffect, useRef } from 'react'
import { useSignalCooling, useClearExpiredCooling } from '../../../hooks/useConfig'
import type { ConfigSectionProps } from './types'

// ── Types ──────────────────────────────────────────────────────────

interface CoolingEntry {
  id?: string | number
  lane_id?: string
  scanner_name: string
  symbol?: string
  direction: string
  cooled_until: string
  started_at?: string
  trigger?: string
  reason?: string
}

// ── Pure helpers ───────────────────────────────────────────────────

function msLeft(until: string): number {
  return new Date(until).getTime() - Date.now()
}

function formatCountdown(ms: number): string {
  if (ms <= 0) return 'Expired'
  const s = Math.floor(ms / 1000)
  const h = Math.floor(s / 3600)
  const m = Math.floor((s % 3600) / 60)
  const ss = s % 60
  if (h > 0) return `${h}h ${m}m ${ss}s`
  if (m > 0) return `${m}m ${ss}s`
  return `${ss}s`
}

function formatDuration(startIso?: string, endIso?: string): string {
  if (!startIso || !endIso) return '—'
  const ms = new Date(endIso).getTime() - new Date(startIso).getTime()
  if (ms <= 0) return '—'
  const s = Math.floor(ms / 1000)
  const m = Math.floor(s / 60)
  const h = Math.floor(m / 60)
  if (h > 0) return `${h}h ${m % 60}m`
  if (m > 0) return `${m}m ${s % 60}s`
  return `${s}s`
}

function formatTime(iso?: string | null): string {
  if (!iso) return '—'
  const d = new Date(iso)
  return isNaN(d.getTime()) ? iso : d.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' })
}

function progressPct(entry: CoolingEntry): number {
  if (!entry.started_at) return 0
  const total = new Date(entry.cooled_until).getTime() - new Date(entry.started_at).getTime()
  if (total <= 0) return 100
  const elapsed = Date.now() - new Date(entry.started_at).getTime()
  return Math.min(100, Math.max(0, (elapsed / total) * 100))
}

function triggerInfo(trigger?: string): { label: string; cls: string; why: string } {
  switch (trigger) {
    case 'trade_closed':
      return { label: 'Trade Closed', cls: 'tc', why: 'Locked after a trade was closed to prevent re-entry' }
    case 'trade_executed':
      return { label: 'Executed', cls: 'te', why: 'Locked after order was executed' }
    case 'order_submitted':
      return { label: 'Order Placed', cls: 'os', why: 'Locked when an order was submitted to the broker' }
    case 'strategy_pass':
      return { label: 'Strategy Pass', cls: 'sp', why: 'Locked after passing a strategy entry filter' }
    case 'manual':
      return { label: 'Manual', cls: 'mn', why: 'Manually set cooling lock' }
    default:
      return { label: trigger || 'Unknown', cls: 'os', why: 'Cooling lock was set by the system' }
  }
}

function statusTier(ms: number): 'active-long' | 'active-short' | 'urgent' | 'expired' {
  if (ms <= 0) return 'expired'
  if (ms < 30_000) return 'urgent'
  if (ms < 120_000) return 'active-short'
  return 'active-long'
}

// ── Ticker ─────────────────────────────────────────────────────────
// Only ticks when the document is visible — prevents wasted re-renders
// when the tab is hidden or the page isn't active.
function useTicker(ms = 1000) {
  const [, set] = useState(0)
  useEffect(() => {
    let id: ReturnType<typeof setInterval> | null = null
    const start = () => { if (!id) id = setInterval(() => set(n => n + 1), ms) }
    const stop = () => { if (id) { clearInterval(id); id = null } }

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

// ── Sub-components ─────────────────────────────────────────────────

/** Inline callout explaining what this page is about */
function WhatIsThis() {
  const [open, setOpen] = useState(false)
  return (
    <div className="sc-explainer">
      <div className="sc-explainer-header" onClick={() => setOpen(v => !v)}>
        <span className="sc-explainer-icon">❄️</span>
        <div className="sc-explainer-title-block">
          <span className="sc-explainer-title">What is Signal Cooling?</span>
          <span className="sc-explainer-sub">
            After a trade fires, the scanner is <strong>locked</strong> for a short window so it can't fire again immediately. These are the active locks.
          </span>
        </div>
        <span className="sc-explainer-toggle">{open ? '▲' : '▼'}</span>
      </div>
      {open && (
        <div className="sc-explainer-body">
          <div className="sc-explainer-grid">
            <div className="sc-explainer-card">
              <span className="sc-explainer-card-icon">🔒</span>
              <div>
                <div className="sc-explainer-card-title">Why is a scanner locked?</div>
                <div className="sc-explainer-card-text">
                  Every time a scanner fires an order, it enters a cooling window. During this time the same scanner + direction won't trigger another trade — protecting against rapid-fire duplication.
                </div>
              </div>
            </div>
            <div className="sc-explainer-card">
              <span className="sc-explainer-card-icon">⏱️</span>
              <div>
                <div className="sc-explainer-card-title">How long does cooling last?</div>
                <div className="sc-explainer-card-text">
                  Normal scanners use <code>trade_cooldown_minutes</code> from Strategy Engine. Rapid-test scanners use a shorter <code>rapid_test_cooldown_seconds</code>. Loss trades extend the cooldown further.
                </div>
              </div>
            </div>
            <div className="sc-explainer-card">
              <span className="sc-explainer-card-icon">✅</span>
              <div>
                <div className="sc-explainer-card-title">What should I do?</div>
                <div className="sc-explainer-card-text">
                  Usually nothing — this is automatic. If you see many <em>expired</em> entries piling up, click <strong>Clear Expired</strong> to clean the table. Active entries expire on their own.
                </div>
              </div>
            </div>
            <div className="sc-explainer-card">
              <span className="sc-explainer-card-icon">📡</span>
              <div>
                <div className="sc-explainer-card-title">CALL vs PUT are independent</div>
                <div className="sc-explainer-card-text">
                  A CALL lock on a scanner does not block a PUT signal from the same scanner. Each direction is tracked separately, so both sides can run simultaneously.
                </div>
              </div>
            </div>
          </div>
        </div>
      )}
    </div>
  )
}

/** Visual lock card (used in active-only view) */
function LockCard({ c, onClick, expanded }: { c: CoolingEntry; onClick: () => void; expanded: boolean }) {
  const ms = msLeft(c.cooled_until)
  const tier = statusTier(ms)
  const pct = progressPct(c)
  const trig = triggerInfo(c.trigger || c.reason)
  const dir = c.direction?.toUpperCase()

  return (
    <div
      className={`sc-card sc-card-${tier} ${expanded ? 'sc-card-open' : ''}`}
      onClick={onClick}
      role="button"
      tabIndex={0}
      onKeyDown={e => e.key === 'Enter' && onClick()}
      title={trig.why}
    >
      {/* Card header */}
      <div className="sc-card-header">
        <div className="sc-card-left">
          <span className={`sc-dir-dot sc-dot-${dir === 'CALL' ? 'call' : 'put'}`} />
          <div className="sc-card-names">
            <span className="sc-card-scanner">{c.scanner_name}</span>
            {c.symbol && <span className="sc-card-symbol">{c.symbol}</span>}
          </div>
        </div>
        <div className="sc-card-right">
          <span className={`sc-dir-badge sc-${dir === 'CALL' ? 'call' : 'put'}`}>{dir}</span>
          {tier === 'expired'
            ? <span className="sc-card-expired-tag">Expired</span>
            : <span className={`sc-card-countdown sc-cd-${tier}`}>{formatCountdown(ms)}</span>
          }
        </div>
      </div>

      {/* Progress track */}
      {tier !== 'expired' && (
        <div className="sc-card-track">
          <div className={`sc-card-fill sc-fill-${tier}`} style={{ width: `${pct}%` }} />
        </div>
      )}

      {/* Footer meta */}
      <div className="sc-card-meta">
        <span className={`sc-trigger-badge sc-trig-${trig.cls}`}>{trig.label}</span>
        {c.lane_id && c.lane_id !== c.scanner_name && (
          <span className="sc-lane-chip">{c.lane_id}</span>
        )}
        <span className="sc-card-duration">
          {tier !== 'expired' ? `${formatDuration(c.started_at, c.cooled_until)} window` : 'window complete'}
        </span>
      </div>

      {/* Expanded detail */}
      {expanded && (
        <div className="sc-card-detail">
          <div className="sc-card-detail-row">
            <span className="sc-cdl">Why locked</span>
            <span className="sc-cdv">{trig.why}</span>
          </div>
          <div className="sc-card-detail-row">
            <span className="sc-cdl">Lane</span>
            <span className="sc-cdv sc-mono">{c.lane_id || c.scanner_name}</span>
          </div>
          <div className="sc-card-detail-row">
            <span className="sc-cdl">Started</span>
            <span className="sc-cdv sc-mono">{c.started_at ? new Date(c.started_at).toLocaleString() : '—'}</span>
          </div>
          <div className="sc-card-detail-row">
            <span className="sc-cdl">Unlocks at</span>
            <span className="sc-cdv sc-mono">{new Date(c.cooled_until).toLocaleString()}</span>
          </div>
          <div className="sc-card-detail-row">
            <span className="sc-cdl">Window</span>
            <span className="sc-cdv">{formatDuration(c.started_at, c.cooled_until)}</span>
          </div>
          <div className="sc-card-detail-row">
            <span className="sc-cdl">Remaining</span>
            <span className={`sc-cdv ${tier === 'expired' ? 'sc-cd-expired' : 'sc-cd-active'}`}>
              {tier === 'expired' ? 'Unlocked' : formatCountdown(ms)}
            </span>
          </div>
        </div>
      )}
    </div>
  )
}

// ── Main component ─────────────────────────────────────────────────

type ViewMode = 'cards' | 'table'
type FilterMode = 'all' | 'active' | 'expired'

export function SignalCoolingSection({
  env,
  showToast,
}: Omit<ConfigSectionProps, 'onConfigChanged'> & Partial<Pick<ConfigSectionProps, 'onConfigChanged'>>) {
  const { data, isLoading, refetch } = useSignalCooling(env)
  const clearMutation = useClearExpiredCooling(env)
  const [view, setView] = useState<ViewMode>('cards')
  const [filter, setFilter] = useState<FilterMode>('active')
  const [search, setSearch] = useState('')
  const [expandedId, setExpandedId] = useState<string | null>(null)
  const timerRef = useRef<ReturnType<typeof setInterval> | null>(null)

  useTicker() // live second-by-second re-render

  // Auto-refresh data every 30s
  useEffect(() => {
    timerRef.current = setInterval(() => refetch(), 30_000)
    return () => { if (timerRef.current) clearInterval(timerRef.current) }
  }, [refetch])

  const raw: CoolingEntry[] = (data?.data as { cooling?: CoolingEntry[] })?.cooling ?? []
  const active  = raw.filter(c => msLeft(c.cooled_until) > 0)
  const expired = raw.filter(c => msLeft(c.cooled_until) <= 0)
  const callActive = active.filter(c => c.direction?.toUpperCase() === 'CALL').length
  const putActive  = active.filter(c => c.direction?.toUpperCase() === 'PUT').length
  const activeScanners = new Set(active.map(c => c.scanner_name)).size

  // Next lock to expire
  const nextExpiry = active.length
    ? active.reduce((a, b) => msLeft(a.cooled_until) < msLeft(b.cooled_until) ? a : b)
    : null

  // Filtered list
  let pool = filter === 'active' ? active : filter === 'expired' ? expired : raw
  if (search.trim()) {
    const q = search.toLowerCase()
    pool = pool.filter(c =>
      c.scanner_name?.toLowerCase().includes(q) ||
      c.symbol?.toLowerCase().includes(q) ||
      c.lane_id?.toLowerCase().includes(q) ||
      c.direction?.toLowerCase().includes(q)
    )
  }

  const handleClear = async () => {
    try {
      await clearMutation.mutateAsync()
      showToast?.('ok', `Cleared ${expired.length} expired lock${expired.length !== 1 ? 's' : ''}`)
    } catch (e: unknown) {
      showToast?.('err', (e as Error).message || 'Clear failed')
    }
  }

  const toggleExpand = (id: string) => setExpandedId(v => v === id ? null : id)

  if (isLoading) {
    return (
      <div className="sc-loading">
        <span className="sc-loading-icon">❄️</span>
        <span className="sc-loading-text">Loading cooling locks…</span>
      </div>
    )
  }

  return (
    <div className="sc-root">

      {/* ── Explain what this page does ────────────────────── */}
      <WhatIsThis />

      {/* ── Situation summary ──────────────────────────────── */}
      <div className="sc-situation">
        {/* System status read-out */}
        <div className="sc-situation-status">
          {active.length === 0 ? (
            <>
              <span className="sc-status-dot sc-dot-free" />
              <span className="sc-status-text">All scanners are <strong>free to trade</strong> — no active cooling locks</span>
            </>
          ) : (
            <>
              <span className="sc-status-dot sc-dot-locked" />
              <span className="sc-status-text">
                <strong>{active.length} scanner{active.length !== 1 ? 's' : ''} locked</strong>
                {nextExpiry && <> · Next unlock in <strong>{formatCountdown(msLeft(nextExpiry.cooled_until))}</strong></>}
              </span>
            </>
          )}
        </div>

        {/* Stat pills */}
        <div className="sc-situation-pills">
          <div className="sc-pill sc-pill-active">
            <span className="sc-pill-val">{active.length}</span>
            <span className="sc-pill-label">Active Locks</span>
          </div>
          <div className="sc-pill sc-pill-call">
            <span className="sc-pill-val">{callActive}</span>
            <span className="sc-pill-label">CALL</span>
          </div>
          <div className="sc-pill sc-pill-put">
            <span className="sc-pill-val">{putActive}</span>
            <span className="sc-pill-label">PUT</span>
          </div>
          <div className="sc-pill sc-pill-scanners">
            <span className="sc-pill-val">{activeScanners}</span>
            <span className="sc-pill-label">Scanners</span>
          </div>
          {expired.length > 0 && (
            <div className="sc-pill sc-pill-expired">
              <span className="sc-pill-val">{expired.length}</span>
              <span className="sc-pill-label">Expired</span>
            </div>
          )}
        </div>
      </div>

      {/* ── Toolbar ────────────────────────────────────────── */}
      <div className="sc-toolbar">
        <div className="sc-toolbar-left">
          {/* Filter tabs */}
          <div className="sc-tabs">
            {(['active', 'expired', 'all'] as FilterMode[]).map(f => {
              const count = f === 'active' ? active.length : f === 'expired' ? expired.length : raw.length
              const label = f === 'active' ? '🔒 Active' : f === 'expired' ? '✓ Expired' : '≡ All'
              return (
                <button
                  key={f}
                  className={`sc-tab ${filter === f ? 'sc-tab-on' : ''}`}
                  onClick={() => { setFilter(f); setExpandedId(null) }}
                >
                  {label} <span className="sc-tab-count">{count}</span>
                </button>
              )
            })}
          </div>

          {/* Search */}
          <div className="sc-search-wrap">
            <span className="sc-search-icon">⌕</span>
            <input
              className="sc-search"
              placeholder="Scanner, symbol…"
              value={search}
              onChange={e => setSearch(e.target.value)}
            />
            {search && <button className="sc-search-x" onClick={() => setSearch('')}>✕</button>}
          </div>
        </div>

        <div className="sc-toolbar-right">
          {/* View toggle */}
          <div className="sc-view-toggle">
            <button
              className={`sc-view-btn ${view === 'cards' ? 'sc-view-on' : ''}`}
              onClick={() => setView('cards')}
              title="Card view"
            >⊞ Cards</button>
            <button
              className={`sc-view-btn ${view === 'table' ? 'sc-view-on' : ''}`}
              onClick={() => setView('table')}
              title="Table view"
            >≡ Table</button>
          </div>

          <button className="sc-btn-ghost" onClick={() => refetch()} title="Refresh now">
            ↻ Refresh
          </button>

          {expired.length > 0 && (
            <button
              className="sc-btn-clear"
              onClick={handleClear}
              disabled={clearMutation.isPending}
              title={`Remove ${expired.length} expired entries from the list`}
            >
              {clearMutation.isPending ? '…' : `🗑 Clear ${expired.length} Expired`}
            </button>
          )}
        </div>
      </div>

      {/* ── Content ────────────────────────────────────────── */}
      {raw.length === 0 ? (
        <div className="sc-empty">
          <div className="sc-empty-icon">✅</div>
          <div className="sc-empty-title">No cooling locks</div>
          <div className="sc-empty-body">
            All scanners can fire freely right now. Entries appear here after a trade is placed and automatically disappear once the cooldown window expires.
          </div>
        </div>
      ) : pool.length === 0 ? (
        <div className="sc-empty">
          <div className="sc-empty-icon">🔍</div>
          <div className="sc-empty-title">No matches</div>
          <div className="sc-empty-body">
            {filter === 'active'
              ? 'No active locks. All scanners are currently free to trade.'
              : filter === 'expired'
                ? 'No expired entries. You can clear them once they appear.'
                : 'Nothing matches your search.'}
          </div>
        </div>
      ) : view === 'cards' ? (

        /* ── Card grid ──────────────────────────────────── */
        <div className="sc-card-grid">
          {pool.map((c, i) => {
            const id = `${c.scanner_name}|${c.direction}|${c.symbol}|${i}`
            return (
              <LockCard
                key={id}
                c={c}
                onClick={() => toggleExpand(id)}
                expanded={expandedId === id}
              />
            )
          })}
        </div>

      ) : (

        /* ── Table view ─────────────────────────────────── */
        <div className="sc-table-wrap">
          <table className="sc-table">
            <thead>
              <tr>
                <th className="sc-th">Scanner</th>
                <th className="sc-th">Symbol</th>
                <th className="sc-th">Direction</th>
                <th className="sc-th">Why Locked</th>
                <th className="sc-th">Window</th>
                <th className="sc-th">Unlocks At</th>
                <th className="sc-th">Cooling Progress</th>
                <th className="sc-th">Time Left</th>
              </tr>
            </thead>
            <tbody>
              {pool.map((c, i) => {
                const id = `${c.scanner_name}|${c.direction}|${c.symbol}|${i}`
                const ms = msLeft(c.cooled_until)
                const tier = statusTier(ms)
                const pct = progressPct(c)
                const trig = triggerInfo(c.trigger || c.reason)
                const dir = c.direction?.toUpperCase()
                const isExp = tier === 'expired'
                const isExp2 = expandedId === id

                return (
                  <>
                    <tr
                      key={id}
                      className={`sc-row ${isExp ? 'sc-row-expired' : ''} ${tier === 'urgent' ? 'sc-row-urgent' : ''} ${isExp2 ? 'sc-row-open' : ''}`}
                      onClick={() => toggleExpand(id)}
                    >
                      <td className="sc-td">
                        <div className="sc-scanner-cell">
                          <span className="sc-scanner-name">{c.scanner_name}</span>
                          {c.lane_id && c.lane_id !== c.scanner_name && (
                            <span className="sc-lane-chip">{c.lane_id}</span>
                          )}
                        </div>
                      </td>
                      <td className="sc-td">
                        <span className="sc-sym">{c.symbol || '—'}</span>
                      </td>
                      <td className="sc-td">
                        <span className={`sc-dir-badge sc-${dir === 'CALL' ? 'call' : 'put'}`}>{dir || '—'}</span>
                      </td>
                      <td className="sc-td">
                        <span className={`sc-trigger-badge sc-trig-${trig.cls}`} title={trig.why}>{trig.label}</span>
                      </td>
                      <td className="sc-td sc-td-mono sc-muted">
                        {formatDuration(c.started_at, c.cooled_until)}
                      </td>
                      <td className="sc-td sc-td-mono sc-muted">
                        {formatTime(c.cooled_until)}
                      </td>
                      <td className="sc-td" style={{ minWidth: 120 }}>
                        {isExp
                          ? <div className="sc-prog-wrap"><div className="sc-prog-track"><div className="sc-prog-bar sc-prog-done" style={{ width: '100%' }} /></div><span className="sc-prog-lbl sc-prog-done-lbl">Done</span></div>
                          : <div className="sc-prog-wrap"><div className="sc-prog-track"><div className={`sc-prog-bar sc-prog-${tier}`} style={{ width: `${pct}%` }} /></div><span className="sc-prog-lbl">{Math.round(pct)}%</span></div>
                        }
                      </td>
                      <td className="sc-td">
                        {isExp
                          ? <span className="sc-exp-tag">Unlocked</span>
                          : <span className={`sc-countdown sc-cd-${tier}`}>{formatCountdown(ms)}</span>
                        }
                      </td>
                    </tr>

                    {isExp2 && (
                      <tr key={`${id}-detail`} className="sc-detail-row">
                        <td colSpan={8} className="sc-detail-td">
                          <div className="sc-detail-why">
                            <span className="sc-detail-why-icon">💡</span>
                            <span>{trig.why}</span>
                          </div>
                          <div className="sc-detail-grid">
                            {[
                              ['Lane', c.lane_id || c.scanner_name],
                              ['Symbol', c.symbol || '—'],
                              ['Trigger', c.trigger || c.reason || '—'],
                              ['Started at', c.started_at ? new Date(c.started_at).toLocaleString() : '—'],
                              ['Unlocks at', new Date(c.cooled_until).toLocaleString()],
                              ['Window', formatDuration(c.started_at, c.cooled_until)],
                              ['Remaining', tier === 'expired' ? 'Unlocked' : formatCountdown(ms)],
                              ['Status', tier === 'expired' ? 'Completed' : `Active (${Math.round(pct)}% elapsed)`],
                            ].map(([lbl, val]) => (
                              <div key={lbl} className="sc-detail-item">
                                <span className="sc-detail-label">{lbl}</span>
                                <span className="sc-detail-val sc-mono">{val}</span>
                              </div>
                            ))}
                          </div>
                        </td>
                      </tr>
                    )}
                  </>
                )
              })}
            </tbody>
          </table>
        </div>
      )}

      {/* ── Footer ─────────────────────────────────────────── */}
      {raw.length > 0 && (
        <div className="sc-footer">
          <span className="sc-footer-left">
            <span className="sc-refresh-dot" />
            Auto-refreshes every 30s · {pool.length} of {raw.length} shown
          </span>
          <span className="sc-footer-right">
            {view === 'cards' ? 'Click a card for full details' : 'Click a row for full details'}
          </span>
        </div>
      )}
    </div>
  )
}
