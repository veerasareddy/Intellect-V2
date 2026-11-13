import { useCallback, useEffect, useRef, useState, type CSSProperties } from 'react'

import { AppPageHeader, PageHeaderChip } from '../components/layout/AppPageHeader'
import { useAppNavigation } from '../app/navigation'
import { getWealthFull, getWealthModels, postWealthReconcileCheck } from '../services/api'
import type { WealthFullSnapshot, WealthPlanRow, WealthSnapshot, WealthModelInfo } from '../types/api'
import { EliteWealthChart } from '../components/common/EliteWealthChart'
import type { ChartTrade } from '../components/common/EliteWealthChart'
import { WealthAdjustPanel } from '../components/wealth/WealthAdjustPanel'
import { wealthFreshness } from '../components/wealth/wealthFreshness'
import {
  heroCapitals,
  pushTargetModel,
  resolveViewedEnv,
  shouldApplyWealthPush,
} from '../components/wealth/wealthTargeting'
import { useWealthChannel, type WealthWsMessage } from '../live/useWealthChannel'
import { useActivePageEffect } from '../hooks/usePageActive'

const POLL_INTERVAL_MS = 10_000

const EXPORT_STYLES = `
body{background:#0f172a;color:#e2e8f0;font-family:'SF Mono','Fira Code','Consolas',monospace;font-size:13px;padding:16px 20px}
.wealth-page{max-width:1200px;margin:0 auto}
.app-page-header{text-align:center;padding:6px 0 7px;margin:0 auto 8px;border-bottom:1px solid #1e293b;max-width:1200px}
.app-page-header__brand{display:inline-flex;align-items:center;gap:8px;margin-bottom:2px}
.app-page-header__brand-name{font-size:13px;font-weight:900;letter-spacing:2.6px;color:#c9a84c;font-family:Georgia,serif}
.app-page-header__brand-subtitle{font-size:6px;font-weight:600;letter-spacing:3.2px;color:#94a3b8;font-family:Arial,sans-serif;border-top:1px solid #c9a84c40;padding-top:1px}
.app-page-header__title{font-size:14px;font-weight:600;color:#f8fafc;letter-spacing:.8px;margin-bottom:1px}
.app-page-header__subtitle{color:#94a3b8;font-size:10px;line-height:1.25}
.app-page-header__env-badge{display:inline-block;font-size:8px;font-weight:700;padding:1px 7px;border-radius:4px;color:#fff;vertical-align:middle;margin-left:6px;letter-spacing:.9px}
.app-page-header__chips{display:flex;gap:6px;justify-content:center;flex-wrap:wrap;margin-top:5px}
.app-page-header__chip{background:#1e293b;border:1px solid #334155;border-radius:4px;padding:2px 8px;font-size:8px;color:#94a3b8}
.app-page-header__chip--live{color:#86efac;border-color:#166534;background:#0f2518}
.app-page-header__chip--warn{color:#fde68a;border-color:#854d0e;background:#2a1a0a}
.app-page-header__chip--offline{color:#fca5a5;border-color:#7f1d1d;background:#2a1220}
.app-page-header__nav{margin-top:5px;display:flex;gap:10px;justify-content:center;flex-wrap:wrap}
.app-page-header__nav button{background:transparent;border:none;padding:0;color:#64748b;font-size:9px;font-weight:600;letter-spacing:.5px;font-family:inherit}
.app-page-header__nav .is-active{color:#c9a84c}
.wealth-hdr{text-align:center;padding:12px 0 10px;margin-bottom:12px;border-bottom:1px solid #1e293b}
.wealth-brand{display:inline-flex;align-items:center;gap:8px;margin-bottom:4px}
.wealth-t1{font-size:15px;font-weight:900;letter-spacing:3px;color:#c9a84c;font-family:Georgia,serif}
.wealth-t2{font-size:7px;font-weight:600;letter-spacing:4px;color:#94a3b8;font-family:Arial,sans-serif;border-top:1px solid #c9a84c40;padding-top:1px}
.wealth-title{font-size:18px;font-weight:600;color:#f8fafc;letter-spacing:1px;margin-bottom:2px}
.wealth-ts{color:#94a3b8;font-size:11px}
.wealth-env-badge{display:inline-block;font-size:9px;font-weight:700;padding:2px 8px;border-radius:4px;color:#fff;vertical-align:middle;margin-left:8px;letter-spacing:1px}
.wealth-top-nav{margin-top:4px;display:flex;gap:12px;justify-content:center;flex-wrap:wrap}
.wealth-top-nav button{background:transparent;border:none;padding:0;color:#64748b;font-size:10px;font-weight:600;letter-spacing:.5px}
.wealth-top-nav .is-active{color:#c9a84c}
.wealth-section{max-width:1200px;margin:20px auto}
.wealth-section-title{font-size:13px;font-weight:700;color:#c9a84c;letter-spacing:.5px;margin-bottom:8px;padding-bottom:4px;border-bottom:1px solid #1e293b}
.wealth-cards{display:flex;gap:10px;justify-content:center;flex-wrap:wrap;margin:14px auto}
.wealth-card{background:#131a2b;border:1px solid #1e293b;border-radius:8px;padding:14px 20px;text-align:center;min-width:130px;flex:1}
.wealth-card-value{font-size:22px;font-weight:800;margin-bottom:2px}
.wealth-card-label{font-size:9px;color:#64748b;text-transform:uppercase;letter-spacing:1px}
.wealth-card-model{min-width:90px;flex:.5;border:1px solid #c9a84c40;background:linear-gradient(135deg,#0f172a,#1a1a2e)}
.wealth-card-model .wealth-card-value{color:#c9a84c;font-size:15px;letter-spacing:1px}
.wealth-card-model .wealth-card-label{color:#e2c87a}
.wealth-info-row{display:flex;gap:8px;margin-top:10px;justify-content:center;flex-wrap:wrap}
.wealth-info-chip{background:#1e293b;border:1px solid #334155;border-radius:4px;padding:4px 10px;font-size:9px;color:#94a3b8}
.wealth-grid-two{display:grid;grid-template-columns:minmax(0,1fr) 160px;gap:16px;align-items:stretch}
.wealth-panel{background:#131a2b;border:1px solid #1e293b;border-radius:8px;padding:14px 18px}
.wealth-progress-head{display:flex;justify-content:space-between;align-items:center;margin-bottom:12px}
.wealth-progress-meta{display:flex;justify-content:space-between;font-size:10px;color:#64748b;margin-bottom:6px}
.wealth-progress-track{background:#0b1120;border-radius:6px;height:14px;position:relative}
.wealth-progress-fill{height:100%;background:linear-gradient(90deg,#f59e0b88,#f59e0b);border-radius:6px}
.wealth-progress-foot{display:flex;justify-content:space-between;font-size:10px;color:#475569;margin-top:12px}
.wealth-ring{position:relative;width:110px;height:110px}
.wealth-ring-center{position:absolute;top:50%;left:50%;transform:translate(-50%,-50%);text-align:center}
.wealth-stage-stats{display:flex;gap:10px;margin-bottom:14px;flex-wrap:wrap}
.wealth-stage-stat{background:#131a2b;border:1px solid #1e293b;border-radius:8px;padding:12px 16px;flex:1;min-width:120px;text-align:center}
.wealth-stage-targets{background:#131a2b;border:1px solid #1e293b;border-radius:8px;padding:14px 18px;margin-bottom:14px}
.wealth-target-row{display:flex;align-items:center;justify-content:center;gap:4px;padding:8px 0;flex-wrap:wrap}
.wealth-target-item{display:inline-flex;align-items:center;gap:6px;margin:0 10px}
.wealth-table-wrap{overflow-x:auto;overflow-y:auto;scrollbar-width:thin;scrollbar-color:#1e293b #0b1120;border:1px solid #1e293b;border-radius:6px}
.wealth-table{width:100%;border-collapse:collapse;min-width:900px}
.wealth-table thead{position:sticky;top:0;background:#0f172a;z-index:1}
.wealth-table th{padding:6px 10px;font-size:9px;font-weight:600;color:#475569;text-transform:uppercase;letter-spacing:.5px;border-bottom:1px solid #1e293b;text-align:right}
.wealth-table th:first-child,.wealth-table td:first-child{text-align:left}
.wealth-table td{padding:6px 10px;font-size:11px;border-bottom:1px solid #141c2e;text-align:right;font-variant-numeric:tabular-nums}
.wealth-row-active{background:linear-gradient(90deg,#1a2236,#0f172a);border-left:3px solid #c9a84c}
.wealth-row-past{opacity:.45}
.wealth-ftr{text-align:center;color:#334155;font-size:9px;margin-top:16px;padding-top:8px;border-top:1px solid #1e293b}
.wealth-note{background:#0b1120;border:1px solid #1e293b;border-radius:6px;padding:10px 14px;margin-top:12px;font-size:9px;color:#475569}
.pulse{animation:pulse 2s ease-in-out infinite}
@keyframes pulse{0%,100%{opacity:1}50%{opacity:.5}}
@media(max-width:900px){.wealth-grid-two{grid-template-columns:1fr}.wealth-cards{flex-direction:column}.wealth-page{padding-bottom:60px}}
`

function num(...values: Array<number | null | undefined>): number {
  for (const value of values) {
    if (typeof value === 'number' && Number.isFinite(value)) return value
  }
  return 0
}

function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value))
}

function formatCurrency(value: number | null | undefined): string {
  const safe = typeof value === 'number' && Number.isFinite(value) ? value : 0
  return `$${safe.toLocaleString('en-US', { minimumFractionDigits: 0, maximumFractionDigits: 0 })}`
}

function formatGeneratedAt(value?: string | null): string {
  if (!value) return 'Waiting for wealth snapshot'
  const date = new Date(value)
  if (Number.isNaN(date.getTime())) return value
  const yyyy = date.getFullYear()
  const mm = String(date.getMonth() + 1).padStart(2, '0')
  const dd = String(date.getDate()).padStart(2, '0')
  const hh = String(date.getHours()).padStart(2, '0')
  const mi = String(date.getMinutes()).padStart(2, '0')
  const ss = String(date.getSeconds()).padStart(2, '0')
  return `${yyyy}-${mm}-${dd} ${hh}:${mi}:${ss}`
}

function getStageProgress(
  wealth: WealthSnapshot,
  currentRow?: WealthPlanRow | null,
  rows?: WealthPlanRow[],
) {
  const tradeStart = num(currentRow?.trade_start, wealth.trade_start, wealth.current_capital)
  const t1 = num(currentRow?.t1, wealth.t1)
  const t2 = num(currentRow?.t2, wealth.t2)
  const t3 = num(currentRow?.t3, wealth.t3)
  const rawCapital = num(wealth.current_capital, tradeStart)

  // ── Capital floor: mirrors real sizer — never deploy below stage's trade_start ──
  // The sizer in wealth_manager.py applies this exact floor (see calculate_contracts).
  // displayCapital is what the user sees in the hero card and what drives pin/target.
  const displayCapital = Math.max(rawCapital, tradeStart)

  const pct = t3 > tradeStart ? clamp(((displayCapital - tradeStart) / (t3 - tradeStart)) * 100, 0, 100) : 0
  const ladder = displayCapital >= t3 ? 'T3' : displayCapital >= t2 ? 'T2' : displayCapital >= t1 ? 'T1' : 'Start'

  // ── Next target: when stage complete (capital >= t3), point to NEXT stage's trade_start ──
  // Avoids misleading "✓ S{n+1} reached" when backend hasn't advanced the week yet.
  const currentWeek = wealth.current_week || 1
  const nextRow = rows?.find(r => r.week === currentWeek + 1)
  const nextTarget =
    displayCapital < t1 ? { label: 'T1', value: t1 } :
    displayCapital < t2 ? { label: 'T2', value: t2 } :
    displayCapital < t3 ? { label: 'T3', value: t3 } :
    nextRow ? { label: `S${currentWeek + 1} Start`, value: num(nextRow.trade_start) } :
    { label: `S${Math.min(currentWeek + 1, 99)}`, value: t3 }

  return {
    tradeStart,
    t1,
    t2,
    t3,
    currentCapital: displayCapital,            // floored value — used by all consumers
    rawCapital,                                // unfloored — for offline/floor-warning badge
    pct,
    ladder,
    nextTarget,
    remaining: Math.max(0, nextTarget.value - displayCapital),
    isFloored: rawCapital < tradeStart,        // true when capital dropped below trade_start
  }
}

function milestoneStates(row: WealthPlanRow, wealth: WealthSnapshot): Array<'done' | 'current' | 'upcoming'> {
  if (row.week < wealth.current_week) return ['done', 'done', 'done']
  if (row.week > wealth.current_week) return ['upcoming', 'upcoming', 'upcoming']

  // Apply capital floor — same rule as getStageProgress (mirrors real sizer)
  const tradeStart = num(row.trade_start)
  const rawCapital = num(wealth.current_capital, tradeStart)
  const currentCapital = Math.max(rawCapital, tradeStart)
  const t1 = num(row.t1)
  const t2 = num(row.t2)
  const t3 = num(row.t3)

  if (currentCapital >= t3) return ['done', 'done', 'done']
  if (currentCapital >= t2) return ['done', 'done', 'current']
  if (currentCapital >= t1) return ['done', 'current', 'upcoming']
  return ['current', 'upcoming', 'upcoming']
}

function milestoneGlyph(state: 'done' | 'current' | 'upcoming') {
  if (state === 'done') return { text: '🏆', color: '#4ade80', className: '' }
  if (state === 'current') return { text: '⚡', color: '#c9a84c', className: 'pulse' }
  return { text: '○', color: '#334155', className: '' }
}

function nextMilestoneKey(states: Array<'done' | 'current' | 'upcoming'>): 't1' | 't2' | 't3' | null {
  const index = states.indexOf('current')
  if (index === 0) return 't1'
  if (index === 1) return 't2'
  if (index === 2) return 't3'
  return null
}

function buildExportHtml(rootHtml: string): string {
  return `<!DOCTYPE html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Intellect — Wealth Model</title><style>${EXPORT_STYLES}</style></head><body>${rootHtml}</body></html>`
}

/** Small chip-style button in the header that navigates to the Wealth Simulator */
function SimLaunchButton() {
  const nav = useAppNavigation()
  if (!nav) return null
  return (
    <button
      type="button"
      data-export-ignore="true"
      onClick={() => {
        sessionStorage.setItem('labs_tab', 'wealth-sim')
        nav.setPage('labs')
      }}
      style={{
        background: 'linear-gradient(135deg,#1a1500,#0f172a)',
        border: '1px solid #c9a84c66',
        borderRadius: 6,
        padding: '3px 10px',
        cursor: 'pointer',
        color: '#c9a84c',
        fontSize: 9,
        fontWeight: 800,
        fontFamily: "'SF Mono','Fira Code','Consolas',monospace",
        letterSpacing: '0.8px',
        display: 'inline-flex',
        alignItems: 'center',
        gap: 4,
        transition: 'all 0.2s',
        marginLeft: 4,
      }}
      title="Open Wealth Journey Simulator"
    >
      🧪 Simulator
    </button>
  )
}

export function WealthPage() {
  const [snapshot, setSnapshot] = useState<WealthFullSnapshot | null>(null)
  const [loading, setLoading] = useState(true)
  const [error, setError] = useState<string | null>(null)
  const [nowMs, setNowMs] = useState(Date.now())
  const [reloadNonce, setReloadNonce] = useState(0)
  const [isRecovering, setIsRecovering] = useState(false)
  const [availableModels, setAvailableModels] = useState<WealthModelInfo[]>([])
  // undefined = no override: the backend's config_wealth.active_model resolution wins
  const [selectedModel, setSelectedModel] = useState<string | undefined>(undefined)
  const [selectedEnv, setSelectedEnv] = useState<string | undefined>(undefined) // undefined = system default
  const selectedEnvRef = useRef<string | undefined>(undefined)
  selectedEnvRef.current = selectedEnv
  const [adjustOpen, setAdjustOpen] = useState(false)
  const [reconciling, setReconciling] = useState(false)
  // Read-only ledger check report; stays until the operator dismisses it.
  const [reconcileResult, setReconcileResult] = useState<{ tone: 'ok' | 'warn' | 'err'; lines: string[] } | null>(null)
  const pageRef = useRef<HTMLDivElement | null>(null)
  const snapshotRef = useRef<WealthFullSnapshot | null>(null)
  // Track whether models have been loaded so model changes don't re-trigger the
  // initial parallel fetch (only user-driven model selection should re-fetch)
  const modelsLoadedRef = useRef(false)

  // The clock and the poll run only while the page is visible (KIRO-06). The
  // clock resumes at its normal 1 s tick, so the badge is never more than one
  // tick behind the real age; /ws/wealth stays subscribed while hidden.
  useActivePageEffect(() => {
    const timer = setInterval(() => setNowMs(Date.now()), 1000)
    return () => clearInterval(timer)
  }, [])

  // ── Real-time wealth WS push ───────────────────────────────────────────
  // Subscribe to /ws/wealth so the page reflects the new wallet immediately
  // after each trade close, instead of waiting up to POLL_INTERVAL_MS for the
  // next poll cycle. The 10s poller below stays as a safety net for missed
  // messages (reconnect, backend restart). The merge is non-destructive:
  // only the `wealth` slice of the snapshot is updated; plan/system/source
  // come from the next poll. seq is monotonic — we ignore stale messages.
  const handleWealthPush = useCallback((msg: WealthWsMessage) => {
    if (!msg?.models) return
    // Pushes carry the engine's runtime-env ladders only; a page viewing the
    // other env must not be overwritten by them.
    const runtimeEnv = snapshotRef.current?.data?.system?.environment
    if (!shouldApplyWealthPush(resolveViewedEnv(selectedEnvRef.current, runtimeEnv), runtimeEnv)) return
    const targetModel = pushTargetModel(selectedModel, snapshotRef.current?.data?.wealth?.model_name)
    if (!targetModel) return
    const incoming = msg.models[targetModel]
    if (!incoming) return
    setSnapshot((prev) => {
      if (!prev) return prev
      // Drop messages older than what we already have (out-of-order delivery)
      const prevSeq = prev.data?.wealth?.seq ?? 0
      if (typeof incoming.seq === 'number' && incoming.seq < prevSeq) {
        return prev
      }
      const next: WealthFullSnapshot = {
        ...prev,
        timestamp: msg.timestamp || prev.timestamp,
        data: {
          ...prev.data,
          wealth: { ...prev.data.wealth, ...incoming } as WealthSnapshot,
        },
      }
      snapshotRef.current = next
      return next
    })
  }, [selectedModel])
  useWealthChannel({ onUpdate: handleWealthPush })

  useActivePageEffect(() => {
    let active = true
    let retryTimer: number | null = null

    const clearRetry = () => {
      if (retryTimer !== null) {
        window.clearTimeout(retryTimer)
        retryTimer = null
      }
    }

    const scheduleRetry = (delayMs: number) => {
      if (!active || retryTimer !== null) return
      retryTimer = window.setTimeout(() => {
        retryTimer = null
        void load()
      }, delayMs)
    }

    const load = async () => {
      try {
        // On first load, fetch models and data in parallel for instant display
        const isFirstLoad = !modelsLoadedRef.current
        const [next, modelsRes] = await Promise.all([
          getWealthFull(selectedModel, selectedEnv),
          isFirstLoad ? getWealthModels().catch(() => null) : Promise.resolve(null),
        ])
        if (!active) return
        clearRetry()
        if (modelsRes) {
          modelsLoadedRef.current = true
          setAvailableModels(modelsRes.models || [])
        }
        snapshotRef.current = next
        setSnapshot(next)
        setLoading(false)
        setError(null)
        setIsRecovering(false)
      } catch (err) {
        if (!active) return
        const message = err instanceof Error ? err.message : String(err)
        setError(message)
        setLoading(false)
        setIsRecovering(true)
        scheduleRetry(snapshotRef.current ? 3_000 : 1_000)
      }
    }

    load()
    const poller = setInterval(load, POLL_INTERVAL_MS)
    return () => {
      active = false
      clearRetry()
      clearInterval(poller)
    }
  }, [reloadNonce, selectedModel, selectedEnv])

  const handleExport = () => {
    if (!pageRef.current) return
    const clone = pageRef.current.cloneNode(true) as HTMLDivElement
    clone.querySelectorAll('[data-export-ignore="true"]').forEach((node) => node.remove())
    const html = buildExportHtml(clone.outerHTML)
    const blob = new Blob([html], { type: 'text/html' })
    const now = new Date()
    const ts = `${now.getFullYear()}${String(now.getMonth() + 1).padStart(2, '0')}${String(now.getDate()).padStart(2, '0')}_${String(now.getHours()).padStart(2, '0')}${String(now.getMinutes()).padStart(2, '0')}`
    const link = document.createElement('a')
    link.href = URL.createObjectURL(blob)
    link.download = `wealth_${ts}.html`
    link.click()
    URL.revokeObjectURL(link.href)
  }

  if (!snapshot) {
    return (
      <div style={{ padding: '8px 14px', color: '#e2e8f0', fontFamily: "'SF Mono', 'Fira Code', 'Consolas', monospace", fontSize: 13 }}>
        <AppPageHeader
          title="Wealth Milestone Tracker"
          subtitle={loading ? 'Loading wealth data…' : 'Reconnecting to wealth services…'}
        />
        {loading && !error ? (
          // Skeleton shimmer — matches the real layout so there's no layout jump
          <div style={{ marginTop: 8 }}>
            {/* Hero cards skeleton */}
            <div style={{ display: 'flex', gap: 8, marginBottom: 10 }}>
              {[1,2,3,4,5].map(i => (
                <div key={i} style={{ flex: 1, height: 72, borderRadius: 8, background: 'linear-gradient(90deg, #131a2b 25%, #1e293b 50%, #131a2b 75%)', backgroundSize: '200% 100%', animation: 'shimmer 1.4s infinite', border: '1px solid #1e293b' }} />
              ))}
              <div style={{ width: 110, height: 110, borderRadius: '50%', background: 'linear-gradient(90deg, #131a2b 25%, #1e293b 50%, #131a2b 75%)', backgroundSize: '200% 100%', animation: 'shimmer 1.4s infinite', flexShrink: 0 }} />
            </div>
            {/* Progress bar skeleton */}
            <div style={{ height: 52, borderRadius: 8, background: 'linear-gradient(90deg, #0b1120 25%, #131a2b 50%, #0b1120 75%)', backgroundSize: '200% 100%', animation: 'shimmer 1.4s infinite', border: '1px solid #1e293b', marginBottom: 10 }} />
            {/* Table skeleton */}
            <div style={{ height: 280, borderRadius: 8, background: 'linear-gradient(90deg, #0b1120 25%, #131a2b 50%, #0b1120 75%)', backgroundSize: '200% 100%', animation: 'shimmer 1.4s infinite', border: '1px solid #1e293b' }} />
            <style>{`@keyframes shimmer{0%{background-position:200% 0}100%{background-position:-200% 0}}`}</style>
          </div>
        ) : (
          <div style={{ marginTop: 24, background: '#131a2b', border: '1px solid #1e293b', borderRadius: 8, padding: '28px 20px', textAlign: 'center' }}>
            <div style={{ fontSize: 16, fontWeight: 700, color: '#c9a84c', marginBottom: 10 }}>Wealth data is reconnecting</div>
            <div style={{ color: '#94a3b8', marginBottom: 16, fontSize: 12 }}>
              {error || 'Wealth services are reconnecting automatically.'}
            </div>
            <button
              type="button"
              onClick={() => { setLoading(true); setReloadNonce((v) => v + 1) }}
              style={{ background: '#1e293b', border: '1px solid #334155', borderRadius: 8, padding: '8px 16px', cursor: 'pointer', color: '#c9a84c', fontSize: 12, fontWeight: 700, fontFamily: 'inherit' }}
            >
              Retry Now
            </button>
          </div>
        )}
      </div>
    )
  }

  const { system, wealth, plan } = snapshot.data
  const rows = plan.rows || []
  const currentRow = plan.current_row || rows.find((row) => row.week === wealth.current_week) || rows[0] || null
  const stage = getStageProgress(wealth, currentRow, rows)
  const overallPct = rows.length > 0 ? clamp((((wealth.current_week - 1) + (stage.pct / 100)) / rows.length) * 100, 0, 100) : 0
  const ringCircumference = 2 * Math.PI * 52
  const ringProgress = (overallPct / 100) * ringCircumference
  const freshness = wealthFreshness(wealth.generated_at, nowMs, snapshot)
  const { bookCapital } = heroCapitals(wealth, stage.tradeStart)
  const runtimeEnv = system.environment
  const viewedEnv = resolveViewedEnv(selectedEnv, runtimeEnv)
  const currentPhase = currentRow?.phase || wealth.phase || 'Foundation'
  const headerModel = wealth.model_name || plan.model_name || ''
  const statusLabel = freshness.label
  // remaining = distance to the NEXT target (T1 → T2 → T3), not always to T1
  const remainingToNext = stage.remaining

  return (
    <>
      <button
        type="button"
        className="wealth-export-btn"
        onClick={handleExport}
        style={{
          position: 'fixed',
          bottom: 14,
          right: 14,
          background: '#1e293b',
          border: '1px solid #334155',
          borderRadius: 8,
          padding: '6px 14px',
          cursor: 'pointer',
          color: '#c9a84c',
          fontSize: 11,
          fontWeight: 600,
          zIndex: 999,
          fontFamily: "'SF Mono', 'Fira Code', 'Consolas', monospace",
        }}
        data-export-ignore="true"
      >
        📥 Export
      </button>

      <div ref={pageRef} className="wealth-page" style={{ padding: '8px 14px', color: '#e2e8f0', fontFamily: "'SF Mono', 'Fira Code', 'Consolas', monospace", fontSize: 13, maxWidth: '100%' }}>
        <AppPageHeader
          title="Wealth Milestone Tracker"
          environment={system.environment}
          subtitle={`Generated ${formatGeneratedAt(wealth.generated_at)} · Model: ${headerModel}`}
        >
          <PageHeaderChip tone={freshness.state === 'live' ? 'live' : freshness.state === 'stale' ? 'warn' : 'offline'}>
            Wealth {statusLabel}
          </PageHeaderChip>
          <PageHeaderChip tone="neutral">
            {`Stage S${wealth.current_week} · ${stage.ladder}`}
          </PageHeaderChip>
          <PageHeaderChip tone="neutral">
            {currentPhase}
          </PageHeaderChip>
          {system.dry_run ? <PageHeaderChip tone="warn">DRY RUN</PageHeaderChip> : null}
          {system.environment?.toLowerCase().startsWith('live') && !system.dry_run ? <PageHeaderChip tone="offline">🔴 LIVE</PageHeaderChip> : null}
          {availableModels.length > 1 && (
            <select
              value={selectedModel || headerModel}
              onChange={(e) => setSelectedModel(e.target.value || undefined)}
              style={{
                background: '#1e293b',
                border: '1px solid #334155',
                borderRadius: 6,
                padding: '4px 8px',
                color: '#c9a84c',
                fontSize: 11,
                fontWeight: 700,
                fontFamily: "'SF Mono', 'Fira Code', 'Consolas', monospace",
                cursor: 'pointer',
                marginLeft: 4,
              }}
              data-export-ignore="true"
            >
              {availableModels.map((m) => (
                <option key={m.name} value={m.name}>
                  {m.name}{m.is_active ? ' ●' : ''}
                </option>
              ))}
            </select>
          )}
          {/* Environment toggle — Paper / Live wealth ladder selector */}
          <div
            data-export-ignore="true"
            style={{
              display: 'inline-flex',
              border: '1px solid #334155',
              borderRadius: 6,
              overflow: 'hidden',
              marginLeft: 6,
              fontSize: 10,
              fontWeight: 700,
              fontFamily: "'SF Mono', 'Fira Code', 'Consolas', monospace",
            }}
          >
            {(['paper', 'live'] as const).map((env) => (
              <button
                key={env}
                type="button"
                onClick={() => setSelectedEnv(env)}
                style={{
                  background: viewedEnv === env ? (env === 'live' ? '#16a34a22' : '#1e293b') : 'transparent',
                  border: 'none',
                  padding: '4px 10px',
                  color: viewedEnv === env ? (env === 'live' ? '#4ade80' : '#c9a84c') : '#64748b',
                  cursor: 'pointer',
                  transition: 'all 0.15s',
                  borderRight: env === 'paper' ? '1px solid #334155' : 'none',
                }}
              >
                {env === 'paper' ? '📄 Paper' : '💰 Live'}
              </button>
            ))}
          </div>
          <SimLaunchButton />
          {/* Wealth Controls — gear icon, opens slide-over panel */}
          <button
            type="button"
            data-export-ignore="true"
            onClick={() => setAdjustOpen(true)}
            style={{
              background: 'transparent',
              border: '1px solid #334155',
              borderRadius: 6, padding: '3px 8px',
              cursor: 'pointer', color: '#475569',
              fontSize: 12, lineHeight: 1,
              marginLeft: 2,
              transition: 'all 0.15s',
            }}
            onMouseEnter={e => { (e.currentTarget as HTMLButtonElement).style.borderColor = '#c9a84c66'; (e.currentTarget as HTMLButtonElement).style.color = '#c9a84c' }}
            onMouseLeave={e => { (e.currentTarget as HTMLButtonElement).style.borderColor = '#334155'; (e.currentTarget as HTMLButtonElement).style.color = '#475569' }}
            title="Wealth Controls — reset or adjust position"
          >⚙</button>
          {/* Verify Ledger — read-only ledger check; changes nothing */}
          <button
            type="button"
            data-export-ignore="true"
            disabled={reconciling}
            onClick={async () => {
              setReconciling(true)
              setReconcileResult(null)
              try {
                const data = await postWealthReconcileCheck(selectedModel, viewedEnv)
                if (data.ok) {
                  const env = (data.environment || '').toUpperCase()
                  const rows = data.models || []
                  const unapplied = data.unapplied_closed_trades || []
                  const lines = rows.map(r => {
                    const drift = r.drift === null || r.drift === undefined ? 'no ledger row' : `$${r.drift.toFixed(2)}`
                    return `${env} · ${r.model} drift ${drift} (${r.trade_rows} P&L rows)`
                  })
                  if (rows.length === 0) lines.push(`${env} · no wealth_state row${selectedModel ? ` for ${selectedModel}` : ''}`)
                  const k = data.unapplied_count ?? unapplied.length
                  if (k > 0) {
                    const ids = unapplied.slice(0, 10).map(t => t.trade_id).join(', ')
                    const more = k > 10 ? ` (+${k - 10} more)` : ''
                    lines.push(`${k} closed trade(s) not applied to any wealth model: ${ids}${more}`)
                  }
                  const clean = rows.length > 0 && rows.every(r => r.drift === 0) && k === 0
                  setReconcileResult({ tone: clean ? 'ok' : 'warn', lines })
                } else {
                  setReconcileResult({ tone: 'err', lines: [data.error || 'Unknown error'] })
                }
              } catch (e: any) {
                setReconcileResult({ tone: 'err', lines: [e?.message || String(e)] })
              } finally {
                setReconciling(false)
              }
            }}
            style={{
              background: reconciling ? '#1e293b' : 'linear-gradient(135deg, #2a1f0a 0%, #1a1505 100%)',
              border: '1px solid #c9a84c55',
              borderRadius: 20,
              padding: '4px 12px',
              cursor: reconciling ? 'not-allowed' : 'pointer',
              color: reconciling ? '#64748b' : '#c9a84c',
              fontSize: 10,
              fontWeight: 700,
              fontFamily: "'SF Mono', 'Fira Code', 'Consolas', monospace",
              letterSpacing: '0.5px',
              lineHeight: 1.4,
              marginLeft: 4,
              transition: 'all 0.2s ease',
              boxShadow: reconciling ? 'none' : '0 0 10px #c9a84c1a',
              opacity: reconciling ? 0.6 : 1,
            }}
            onMouseEnter={e => { if (!reconciling) { (e.currentTarget as HTMLButtonElement).style.borderColor = '#c9a84c'; (e.currentTarget as HTMLButtonElement).style.boxShadow = '0 0 14px #c9a84c44'; (e.currentTarget as HTMLButtonElement).style.color = '#fbbf24' } }}
            onMouseLeave={e => { (e.currentTarget as HTMLButtonElement).style.borderColor = '#c9a84c55'; (e.currentTarget as HTMLButtonElement).style.boxShadow = '0 0 10px #c9a84c1a'; (e.currentTarget as HTMLButtonElement).style.color = '#c9a84c' }}
            title="Read-only: compares each model's capital with its append-only ledger and lists closed real trades never applied to wealth. Changes nothing."
          >{reconciling ? '⟳ Checking…' : '✓ Verify Ledger'}</button>
        </AppPageHeader>

        {/* Ledger check report — persists until dismissed */}
        {reconcileResult && (() => {
          const palette = {
            ok:   { bg: '#064e36', border: '#10b98166', fg: '#10b981' },
            warn: { bg: '#4a3507', border: '#f59e0b66', fg: '#f59e0b' },
            err:  { bg: '#4c1d1d', border: '#ef444466', fg: '#ef4444' },
          }[reconcileResult.tone]
          return (
            <div role="status" style={{
              position: 'fixed',
              top: 12,
              right: 14,
              zIndex: 9999,
              background: palette.bg,
              border: `1px solid ${palette.border}`,
              borderRadius: 8,
              padding: '8px 28px 8px 14px',
              color: palette.fg,
              fontSize: 11,
              fontFamily: "'SF Mono', 'Fira Code', 'Consolas', monospace",
              fontWeight: 600,
              maxWidth: 500,
              boxShadow: '0 4px 20px rgba(0,0,0,0.4)',
              animation: 'fadeIn 0.2s ease',
            }}>
              <button
                type="button"
                aria-label="Dismiss ledger check"
                onClick={() => setReconcileResult(null)}
                style={{
                  position: 'absolute', top: 4, right: 6,
                  background: 'transparent', border: 'none', cursor: 'pointer',
                  color: palette.fg, fontSize: 13, lineHeight: 1, padding: 2,
                }}
              >×</button>
              {reconcileResult.lines.map((line, i) => <div key={i}>{line}</div>)}
            </div>
          )
        })()}

        {/* ── Hero strip ── */}
        <div style={{ display: 'flex', gap: 4, marginBottom: 4, alignItems: 'stretch' }}>

          {/* Capital card */}
          <div style={{ flex: '1.3', background: 'linear-gradient(135deg, #1a1f2e 0%, #0f172a 100%)', border: '1px solid #c9a84c44', borderRadius: 8, padding: '5px 9px', display: 'flex', flexDirection: 'column', justifyContent: 'space-between', boxShadow: '0 0 20px #c9a84c0a' }}>
            <div style={{ fontSize: 8, color: '#c9a84c', fontWeight: 700, letterSpacing: '1.2px', textTransform: 'uppercase', marginBottom: 1 }}>Sizing Capital</div>
            <div style={{ fontSize: 16, fontWeight: 900, color: '#c9a84c', fontFamily: 'ui-monospace, monospace', letterSpacing: '-0.5px' }}>{formatCurrency(stage.currentCapital)}</div>
            <div style={{ fontSize: 8, color: '#64748b', marginTop: 1 }}>
              {headerModel} · {viewedEnv.toUpperCase()}
              {stage.isFloored && (
                <span style={{ color: '#f59e0b', marginLeft: 4 }} title={`Capital was ${formatCurrency(stage.rawCapital)} — floored to stage trade_start ${formatCurrency(stage.tradeStart)}`}>
                  ⚠ floored
                </span>
              )}
            </div>
          </div>

          {/* Stage + Ladder */}
          <div style={{ flex: 1, background: 'linear-gradient(135deg, #131a2b 0%, #0f172a 100%)', border: '1px solid #1e293b', borderRadius: 8, padding: '5px 9px', display: 'flex', flexDirection: 'column', justifyContent: 'space-between' }}>
            <div style={{ fontSize: 8, color: '#64748b', fontWeight: 700, letterSpacing: '1.2px', textTransform: 'uppercase', marginBottom: 1 }}>Stage · Ladder</div>
            <div style={{ fontSize: 14, fontWeight: 800, color: '#e2e8f0', fontFamily: 'ui-monospace, monospace' }}>{`S${wealth.current_week}`} <span style={{ color: '#c9a84c', fontSize: 11 }}>·</span> {stage.ladder}</div>
            <div style={{ fontSize: 8, color: '#475569', marginTop: 1 }}>{currentPhase}</div>
          </div>

          {/* Book Capital — ledger money (sizing credit is an allowance, not money) */}
          <div style={{ flex: 1, background: 'linear-gradient(135deg, #0d1f14 0%, #0f172a 100%)', border: '1px solid #22c55e33', borderRadius: 8, padding: '5px 9px', display: 'flex', flexDirection: 'column', justifyContent: 'space-between' }}>
            <div style={{ fontSize: 8, color: '#4ade80', fontWeight: 700, letterSpacing: '1.2px', textTransform: 'uppercase', marginBottom: 1 }}>Book Capital</div>
            <div style={{ fontSize: 14, fontWeight: 800, color: '#4ade80', fontFamily: 'ui-monospace, monospace' }}>{bookCapital === null ? '—' : formatCurrency(bookCapital)}</div>
            <div style={{ fontSize: 8, color: '#475569', marginTop: 1 }}>Ledger money: capital − sizing credit</div>
          </div>

          {/* Next Target + Remaining */}
          <div style={{ flex: 1, background: 'linear-gradient(135deg, #1a1f2e 0%, #0f172a 100%)', border: '1px solid #c9a84c33', borderRadius: 8, padding: '5px 9px', display: 'flex', flexDirection: 'column', justifyContent: 'space-between' }}>
            <div style={{ fontSize: 8, color: '#c9a84c', fontWeight: 700, letterSpacing: '1.2px', textTransform: 'uppercase', marginBottom: 1 }}>Next Target</div>
            <div style={{ fontSize: 13, fontWeight: 800, color: '#c9a84c', fontFamily: 'ui-monospace, monospace' }}><span style={{ fontSize: 9, opacity: 0.7 }}>{stage.nextTarget.label} </span>{formatCurrency(stage.nextTarget.value)}</div>
            <div style={{ fontSize: 8, color: '#f59e0b', marginTop: 1 }}>↑ {formatCurrency(remainingToNext)} to go</div>
          </div>

          {/* Week Grade card — derived from simulator's elite-grade concept */}
          {(() => {
            const weekPnl = num(wealth.week_realized_pnl)
            const weekTarget = num(wealth.week_target)
            const tradesThisWeek = num(wealth.trades_this_week)
            const weekPct = weekTarget > 0 ? (weekPnl / weekTarget) * 100 : 0
            // Grade: S ≥120%, A ≥100%, B ≥70%, C ≥50%, D ≥30%, F <30%
            const wg = weekPct >= 120 ? { g: 'S', label: 'Elite', c: '#f59e0b', bg: '#2a1f00', border: '#f59e0b' }
              : weekPct >= 100 ? { g: 'A', label: 'On Track', c: '#22d3ee', bg: '#001a20', border: '#22d3ee' }
              : weekPct >= 70  ? { g: 'B', label: 'Close', c: '#4ade80', bg: '#001a0a', border: '#4ade80' }
              : weekPct >= 50  ? { g: 'C', label: 'Mid', c: '#a78bfa', bg: '#1a0a2a', border: '#a78bfa' }
              : weekPct >= 30  ? { g: 'D', label: 'Behind', c: '#fb923c', bg: '#1a0a00', border: '#fb923c' }
              : weekTarget > 0 ? { g: 'F', label: 'Early', c: '#ef4444', bg: '#1a0000', border: '#ef4444' }
              : { g: '—', label: 'No target', c: '#475569', bg: '#0b1120', border: '#1e293b' }
            const barPct = weekTarget > 0 ? Math.min(100, Math.max(0, weekPct)) : 0
            return (
              <div style={{ flex: '1.1', background: `linear-gradient(135deg, ${wg.bg}, #0f172a)`, border: `1px solid ${wg.border}33`, borderRadius: 8, padding: '5px 9px', display: 'flex', flexDirection: 'column', justifyContent: 'space-between' }}>
                <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'flex-start' }}>
                  <div style={{ fontSize: 8, color: wg.c, fontWeight: 700, letterSpacing: '1.2px', textTransform: 'uppercase' }}>Week Grade</div>
                  <div style={{ fontSize: 16, fontWeight: 900, color: wg.c, fontFamily: 'ui-monospace, monospace', lineHeight: 1 }}>{wg.g}</div>
                </div>
                <div>
                  <div style={{ height: 3, background: '#1e293b', borderRadius: 2, margin: '4px 0 3px' }}>
                    <div style={{ height: '100%', width: `${barPct}%`, background: wg.c, borderRadius: 2, transition: 'width 0.5s ease' }} />
                  </div>
                  <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: 7 }}>
                    <span style={{ color: wg.c }}>{weekPnl >= 0 ? '+' : ''}{formatCurrency(weekPnl)}</span>
                    <span style={{ color: '#475569' }}>{tradesThisWeek}t · {weekPct.toFixed(0)}%</span>
                    <span style={{ color: '#475569' }}>/{formatCurrency(weekTarget)}</span>
                  </div>
                </div>
              </div>
            )
          })()}

          {/* Overall donut */}
          <div style={{ flexShrink: 0, display: 'flex', flexDirection: 'column', alignItems: 'center', justifyContent: 'center', background: 'linear-gradient(135deg, #131a2b 0%, #0f172a 100%)', border: '1px solid #1e293b', borderRadius: 8, padding: '5px 8px' }}>
            <div style={{ position: 'relative', width: 50, height: 50 }}>
              <svg viewBox="0 0 120 120" style={{ transform: 'rotate(-90deg)', width: 50, height: 50 }}>
                <circle cx="60" cy="60" r="52" fill="none" stroke="#1e293b" strokeWidth="12" />
                <circle cx="60" cy="60" r="52" fill="none" stroke="url(#ringGrad)" strokeWidth="12"
                  strokeDasharray={`${ringProgress.toFixed(1)} ${(ringCircumference - ringProgress).toFixed(1)}`}
                  strokeLinecap="round" />
                <defs>
                  <linearGradient id="ringGrad" x1="0%" y1="0%" x2="100%" y2="0%">
                    <stop offset="0%" stopColor="#c9a84c" />
                    <stop offset="100%" stopColor="#f59e0b" />
                  </linearGradient>
                </defs>
              </svg>
              <div style={{ position: 'absolute', top: '50%', left: '50%', transform: 'translate(-50%,-50%)', textAlign: 'center' }}>
                <div style={{ fontSize: 10, fontWeight: 900, color: '#f59e0b', lineHeight: 1 }}>{Math.round(overallPct)}%</div>
                <div style={{ fontSize: 5, color: '#64748b', marginTop: 1 }}>S{wealth.current_week}/{Math.max(rows.length, wealth.current_week)}</div>
              </div>
            </div>
            <div style={{ fontSize: 6, color: '#64748b', marginTop: 2, textTransform: 'uppercase', letterSpacing: '1px', fontWeight: 700 }}>Overall</div>
          </div>
        </div>

        {/* ── Stage progress bar ── */}
        <div style={{ background: 'linear-gradient(135deg, #0d1220 0%, #0b1120 100%)', borderRadius: 8, border: '1px solid #1e293b', padding: '5px 9px', marginBottom: 4 }}>
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 5 }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
              <span style={{ color: '#c9a84c', fontSize: 10, fontWeight: 800 }}>{`S${wealth.current_week} · ${currentPhase}`}</span>
              <span style={{ background: '#c9a84c22', border: '1px solid #c9a84c44', borderRadius: 3, padding: '1px 5px', fontSize: 8, color: '#c9a84c', fontWeight: 700 }}>{stage.ladder}</span>
              {num(wealth.week_realized_pnl) !== 0 && (
                <span style={{ fontSize: 8, color: num(wealth.week_realized_pnl) > 0 ? '#4ade80' : '#ef4444', fontFamily: 'ui-monospace, monospace', fontWeight: 700 }}>
                  {num(wealth.week_realized_pnl) > 0 ? '+' : ''}{formatCurrency(num(wealth.week_realized_pnl))} this week
                </span>
              )}
            </div>
            <span style={{ color: '#f59e0b', fontSize: 10, fontWeight: 900, fontFamily: 'ui-monospace, monospace' }}>{Math.round(stage.pct)}%</span>
          </div>
          {(() => {
            const barPct = clamp(stage.pct, 0, 100)
            const range = stage.t3 - stage.tradeStart || 1
            const markers = [
              { label: 'Start', value: stage.tradeStart, pct: 0, color: '#475569' },
              { label: 'T1', value: stage.t1, pct: ((stage.t1 - stage.tradeStart) / range) * 100, color: '#22c55e' },
              { label: 'T2', value: stage.t2, pct: ((stage.t2 - stage.tradeStart) / range) * 100, color: '#3b82f6' },
              { label: 'T3', value: stage.t3, pct: 100, color: '#a78bfa' },
            ]
            const avgProfit = num(currentRow?.profit) / 3
            // next-target label shown below the 🛫 pin
            const pinLabel = remainingToNext > 0
              ? `${formatCurrency(remainingToNext)} to ${stage.nextTarget.label}`
              : `✓ ${stage.nextTarget.label} reached`
            return (
              <div style={{ position: 'relative', height: 8, background: '#1e293b', borderRadius: 4, overflow: 'visible', marginBottom: 36 }}>
                <div style={{ height: '100%', width: `${barPct}%`, background: 'linear-gradient(90deg, #c9a84c, #f59e0b)', borderRadius: 4, transition: 'width 0.6s ease', boxShadow: '0 0 8px #f59e0b44' }} />
                {/* 🛫 pin — moves with capital */}
                <div style={{ position: 'absolute', left: `${barPct}%`, top: -14, transform: 'translateX(-50%)', fontSize: 22, lineHeight: 1, zIndex: 2, filter: 'drop-shadow(0 0 6px #f59e0b88)', transition: 'left 0.6s ease' }}>🛫</div>
                {/* remaining-to-next label below the pin */}
                <div style={{ position: 'absolute', left: `${clamp(barPct, 4, 92)}%`, top: 12, transform: 'translateX(-50%)', fontSize: 8, fontWeight: 700, color: remainingToNext > 0 ? '#f59e0b' : '#4ade80', whiteSpace: 'nowrap', zIndex: 3, background: '#0b1120', padding: '1px 4px', borderRadius: 3, border: `1px solid ${remainingToNext > 0 ? '#f59e0b33' : '#4ade8033'}` }}>
                  {pinLabel}
                </div>
                {/* milestone tick markers */}
                {markers.map((m) => {
                  const reached = stage.currentCapital >= m.value
                  const remaining = m.value - stage.currentCapital
                  const tradesNeeded = !reached && m.label !== 'Start' && avgProfit > 0 ? Math.ceil(remaining / avgProfit) : null
                  return (
                    <div key={m.label} style={{ position: 'absolute', left: `${clamp(m.pct, 0, 100)}%`, transform: 'translateX(-50%)', textAlign: 'center', top: 28, zIndex: 1 }}>
                      <div style={{ width: 1, height: 5, background: reached ? m.color : '#334155', margin: '0 auto 2px' }} />
                      <div style={{ fontSize: 8, fontWeight: 700, color: reached ? m.color : '#475569', whiteSpace: 'nowrap' }}>
                        {reached && m.label !== 'Start' ? '✓ ' : ''}{m.label}
                      </div>
                      <div style={{ fontSize: 7, color: reached ? m.color : '#334155', whiteSpace: 'nowrap' }}>{formatCurrency(m.value)}</div>
                      {tradesNeeded && <div style={{ fontSize: 6, color: '#f59e0b88', marginTop: 1 }}>~{tradesNeeded}t</div>}
                    </div>
                  )
                })}
              </div>
            )
          })()}
        </div>

        {/* ── Main grid: table (left) + right panels ── */}
        <div style={{ display: 'grid', gridTemplateColumns: '1.5fr 1fr', gap: 4, marginBottom: 4, alignItems: 'stretch' }}>

          {/* LEFT — Wealth Growth Plan table */}
          <div style={{ background: 'linear-gradient(135deg, #0d1220 0%, #0b1120 100%)', border: '1px solid #1e293b', borderRadius: 8, padding: '5px 8px', display: 'flex', flexDirection: 'column' }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 6, marginBottom: 4 }}>
              <span style={{ fontSize: 9, fontWeight: 800, color: '#c9a84c', letterSpacing: '1px', textTransform: 'uppercase' }}>💰 Wealth Growth Plan</span>
              <div style={{ flex: 1, height: 1, background: 'linear-gradient(90deg, #c9a84c33, transparent)' }} />
              {(() => {
                let streak = 0
                for (const r of rows) { if (r.week < wealth.current_week) streak++; else break }
                return streak > 0 ? (
                  <span style={{ background: 'linear-gradient(135deg, #1a1500, #0f172a)', border: '1px solid #f59e0b44', borderRadius: 5, padding: '1px 6px', fontSize: 8, color: '#f59e0b', fontWeight: 700 }}>
                    🔥 {streak}w done
                  </span>
                ) : null
              })()}
              <span style={{ fontSize: 8, color: '#475569', fontWeight: 600 }}>{rows.length} stages</span>
            </div>
            <div className="wealth-table-wrap" style={{ maxHeight: 520, flex: 1 }}>
              <table className="wealth-table">
                <thead>
                  <tr>
                    <th style={{ textAlign: 'left' }}>Stage</th>
                    <th style={{ color: '#c9a84c' }}>Start</th>
                    <th style={{ color: '#c9a84c' }}>T1</th>
                    <th style={{ color: '#c9a84c' }}>T2</th>
                    <th style={{ color: '#c9a84c' }}>T3</th>
                    <th>Profit</th>
                    <th>Withdraw</th>
                    <th style={{ color: '#f59e0b' }}>Cum W/D</th>
                    <th style={{ color: '#22d3ee' }}>Total</th>
                    <th style={{ textAlign: 'left' }}>Phase</th>
                    <th>MS</th>
                  </tr>
                </thead>
                <tbody>
                  {rows.map(r => {
                    const isActive = r.week === wealth.current_week
                    const isPast = r.week < wealth.current_week
                    // Apply capital floor — same as hero card and getStageProgress
                    const rCap = isActive
                      ? Math.max(num(wealth.current_capital, r.trade_start), num(r.trade_start))
                      : isPast ? num(r.t3) : 0
                    const ms1 = isPast ? 'done' : isActive && rCap >= num(r.t1) ? 'done' : isActive ? 'current' : 'upcoming'
                    const ms2 = isPast ? 'done' : isActive && rCap >= num(r.t2) ? 'done' : isActive && rCap >= num(r.t1) ? 'current' : 'upcoming'
                    const ms3 = isPast ? 'done' : isActive && rCap >= num(r.t3) ? 'done' : isActive && rCap >= num(r.t2) ? 'current' : 'upcoming'
                    const glyphs = [ms1, ms2, ms3].map(s => s === 'done' ? { t: '🏆', c: '#4ade80', cls: '' } : s === 'current' ? { t: '⚡', c: '#c9a84c', cls: 'pulse' } : { t: '○', c: '#334155', cls: '' })
                    const pc = r.phase?.startsWith('Build') ? '#34d399' : r.phase?.startsWith('Scale') ? '#f472b6' : r.phase?.startsWith('Protect') ? '#60a5fa' : '#a78bfa'
                    const pinCell = isActive ? (rCap >= num(r.t3) ? 't3' : rCap >= num(r.t2) ? 't2' : rCap >= num(r.t1) ? 't1' : 'trade_start') : null
                    const targetCell = isActive ? (pinCell === 'trade_start' ? 't1' : pinCell === 't1' ? 't2' : pinCell === 't2' ? 't3' : null) : null
                    return (
                      <tr key={r.week} className={isActive ? 'wealth-row-active' : isPast ? 'wealth-row-past' : ''}>
                        <td style={isActive ? { color: '#c9a84c', fontWeight: 800 } : undefined}>
                          {isActive ? `⚡ S${r.week}` : isPast ? `S${r.week} ✓` : `S${r.week}`}
                        </td>
                        <td style={isActive ? { color: pinCell === 'trade_start' ? '#4ade80' : '#c9a84c', fontWeight: 800 } : undefined}>
                          {formatCurrency(r.trade_start)}{isActive && pinCell === 'trade_start' ? ' 📌' : ''}
                        </td>
                        <td style={{ color: isPast ? '#4ade80' : isActive && pinCell === 't1' ? '#4ade80' : isActive && targetCell === 't1' ? '#c9a84c' : '#94a3b8' }}>
                          {formatCurrency(r.t1)}{isPast ? ' ✓' : isActive && pinCell === 't1' ? ' 📌' : isActive && targetCell === 't1' ? ' 🎯' : ''}
                        </td>
                        <td style={{ color: isPast ? '#4ade80' : isActive && pinCell === 't2' ? '#4ade80' : isActive && targetCell === 't2' ? '#c9a84c' : '#94a3b8' }}>
                          {formatCurrency(r.t2)}{isPast ? ' ✓' : isActive && pinCell === 't2' ? ' 📌' : isActive && targetCell === 't2' ? ' 🎯' : ''}
                        </td>
                        <td style={{ color: isPast ? '#4ade80' : isActive && pinCell === 't3' ? '#4ade80' : isActive && targetCell === 't3' ? '#c9a84c' : '#94a3b8' }}>
                          {formatCurrency(r.t3)}{isPast ? ' ✓' : isActive && pinCell === 't3' ? ' 📌' : isActive && targetCell === 't3' ? ' 🎯' : ''}
                        </td>
                        <td style={{ color: '#4ade80' }}>{formatCurrency(r.profit)}</td>
                        <td>{formatCurrency(r.withdraw_amt)}</td>
                        <td style={{ color: '#f59e0b' }}>{formatCurrency(r.cum_withdraw)}</td>
                        <td style={{ color: '#22d3ee', fontWeight: 600 }}>{formatCurrency(r.total)}</td>
                        <td style={{ textAlign: 'left', color: pc, fontWeight: 600 }}>{r.phase || '—'}</td>
                        <td style={{ textAlign: 'center', letterSpacing: 2 }}>
                          {glyphs.map((g, i) => (
                            <span key={i} className={g.cls} style={{ color: g.c }}>{g.t} </span>
                          ))}
                        </td>
                      </tr>
                    )
                  })}
                </tbody>
              </table>
            </div>
          </div>

          {/* RIGHT — Week P&L tracker + Phase Breakdown + Plan Summary + Curve */}
          <div style={{ display: 'flex', flexDirection: 'column', gap: 4, minHeight: 0 }}>

            {/* Week P&L Tracker — simulator-inspired progress bar toward week target */}
            {(() => {
              const weekPnl = num(wealth.week_realized_pnl)
              const weekTarget = num(wealth.week_target)
              const tradesThisWeek = num(wealth.trades_this_week)
              const weekPct = weekTarget > 0 ? (weekPnl / weekTarget) * 100 : 0
              const barPct = Math.min(100, Math.max(0, weekPct))
              const wg = weekPct >= 120 ? { g: 'S', label: 'Elite', c: '#f59e0b', bg: '#2a1f00' }
                : weekPct >= 100 ? { g: 'A', label: 'On Track', c: '#22d3ee', bg: '#001a20' }
                : weekPct >= 70  ? { g: 'B', label: 'Close', c: '#4ade80', bg: '#001a0a' }
                : weekPct >= 50  ? { g: 'C', label: 'Mid', c: '#a78bfa', bg: '#1a0a2a' }
                : weekPct >= 30  ? { g: 'D', label: 'Behind', c: '#fb923c', bg: '#1a0a00' }
                : weekTarget > 0 ? { g: 'F', label: 'Early', c: '#ef4444', bg: '#1a0000' }
                : { g: '—', label: 'No target', c: '#475569', bg: '#0b1120' }
              return (
                <div style={{ background: `linear-gradient(135deg, ${wg.bg}, #0b1120)`, border: `1px solid ${wg.c}33`, borderRadius: 8, padding: '7px 10px' }}>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 6, marginBottom: 5 }}>
                    <span style={{ fontSize: 8, color: '#64748b', fontWeight: 700, letterSpacing: '1px', textTransform: 'uppercase' }}>📊 Week P&L Tracker</span>
                    <div style={{ flex: 1, height: 1, background: '#1e293b' }} />
                    <span style={{ fontSize: 15, fontWeight: 900, color: wg.c, fontFamily: 'ui-monospace, monospace', lineHeight: 1 }}>{wg.g}</span>
                    <span style={{ fontSize: 8, color: wg.c, opacity: 0.8 }}>{wg.label}</span>
                  </div>
                  <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'baseline', marginBottom: 5 }}>
                    <span style={{ fontSize: 13, fontWeight: 800, color: weekPnl >= 0 ? '#4ade80' : '#ef4444', fontFamily: 'ui-monospace, monospace' }}>
                      {weekPnl >= 0 ? '+' : ''}{formatCurrency(weekPnl)}
                    </span>
                    <span style={{ fontSize: 8, color: '#64748b' }}>{tradesThisWeek} trade{tradesThisWeek !== 1 ? 's' : ''} · target {formatCurrency(weekTarget)}</span>
                  </div>
                  {/* Progress bar with T1/T2/T3 markers */}
                  <div style={{ position: 'relative', height: 6, background: '#1e293b', borderRadius: 3, marginBottom: 16 }}>
                    <div style={{ height: '100%', width: `${barPct}%`, background: `linear-gradient(90deg, ${wg.c}88, ${wg.c})`, borderRadius: 3, transition: 'width 0.5s ease' }} />
                    {[
                      { label: 'T1', pct: 33, color: '#22c55e' },
                      { label: 'T2', pct: 66, color: '#3b82f6' },
                      { label: 'T3', pct: 100, color: '#a78bfa' },
                    ].map(m => (
                      <div key={m.label}>
                        <div style={{ position: 'absolute', left: `${m.pct}%`, top: -2, transform: 'translateX(-50%)', width: 1, height: 10, background: `${m.color}55` }} />
                        <div style={{ position: 'absolute', left: `${clamp(m.pct, 4, 96)}%`, top: 8, transform: 'translateX(-50%)', fontSize: 6, color: `${m.color}99`, whiteSpace: 'nowrap' }}>{m.label}</div>
                      </div>
                    ))}
                  </div>
                  <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: 8 }}>
                    <span style={{ color: '#475569' }}>Progress: <span style={{ color: wg.c, fontWeight: 700 }}>{weekPct.toFixed(0)}%</span></span>
                    <span style={{ color: '#475569' }}>Remaining: <span style={{ color: '#f59e0b', fontWeight: 700 }}>{formatCurrency(Math.max(0, weekTarget - weekPnl))}</span></span>
                  </div>
                </div>
              )
            })()}

            {/* Phase Breakdown */}
            <div style={{ background: 'linear-gradient(135deg, #0d1220 0%, #0b1120 100%)', border: '1px solid #1e293b', borderRadius: 8, padding: '6px 10px' }}>
              <div style={{ display: 'flex', alignItems: 'center', gap: 6, marginBottom: 5 }}>
                <span style={{ fontSize: 8, color: '#64748b', fontWeight: 700, letterSpacing: '1px', textTransform: 'uppercase' }}>Phase Breakdown</span>
                <div style={{ flex: 1, height: 1, background: '#1e293b' }} />
              </div>
              <table style={{ width: '100%', borderCollapse: 'collapse' }}>
                <thead>
                  <tr style={{ borderBottom: '1px solid #1e293b' }}>
                    {['Phase', 'Stages', 'Start', 'End', 'Profit'].map(h => (
                      <th key={h} style={{ padding: '3px 5px', textAlign: 'left', color: '#475569', fontSize: 7, fontWeight: 700 }}>{h}</th>
                    ))}
                  </tr>
                </thead>
                <tbody>
                  {(() => {
                    const phases: Record<string, { count: number; start: number; end: number; profit: number; color: string; active: boolean }> = {}
                    for (const row of rows) {
                      const p = row.phase || 'Unknown'
                      if (!phases[p]) {
                        const c = p.startsWith('Build') ? '#34d399' : p.startsWith('Scale') ? '#f472b6' : p.startsWith('Protect') ? '#60a5fa' : '#a78bfa'
                        phases[p] = { count: 0, start: num(row.trade_start), end: 0, profit: 0, color: c, active: false }
                      }
                      phases[p].count++
                      phases[p].end = num(row.t3)
                      phases[p].profit += num(row.profit)
                      if (row.week === wealth.current_week) phases[p].active = true
                    }
                    return Object.entries(phases).map(([name, data]) => (
                      <tr key={name} style={{ borderBottom: '1px solid #1e293b22', background: data.active ? `${data.color}08` : 'transparent' }}>
                        <td style={{ padding: '3px 5px', color: data.color, fontWeight: data.active ? 800 : 600, fontSize: 9 }}>{data.active ? '⚡ ' : ''}{name}</td>
                        <td style={{ padding: '3px 5px', color: '#a9b7d4', fontSize: 9 }}>{data.count}</td>
                        <td style={{ padding: '3px 5px', color: '#94a3b8', fontFamily: 'ui-monospace, monospace', fontSize: 8 }}>{formatCurrency(data.start)}</td>
                        <td style={{ padding: '3px 5px', color: '#94a3b8', fontFamily: 'ui-monospace, monospace', fontSize: 8 }}>{formatCurrency(data.end)}</td>
                        <td style={{ padding: '3px 5px', color: '#4ade80', fontWeight: 600, fontFamily: 'ui-monospace, monospace', fontSize: 8 }}>{formatCurrency(data.profit)}</td>
                      </tr>
                    ))
                  })()}
                </tbody>
              </table>
            </div>

            {/* Plan Summary + Curve side by side */}
            <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 4, flex: 1, alignItems: 'stretch' }}>
              {/* Plan Summary */}
              <div style={{ background: 'linear-gradient(135deg, #0d1220 0%, #0b1120 100%)', border: '1px solid #1e293b', borderRadius: 8, padding: '8px 10px', flex: 1, display: 'flex', flexDirection: 'column' }}>
                <div style={{ fontSize: 8, color: '#64748b', fontWeight: 700, letterSpacing: '1px', textTransform: 'uppercase', marginBottom: 7 }}>Plan Summary</div>
                {(() => {
                  const completedStages = rows.filter(r => r.week < wealth.current_week).length
                  const totalProfit = rows.reduce((s, r) => s + num(r.profit), 0)
                  const totalWithdraw = rows.length > 0 ? num(rows[rows.length - 1].cum_withdraw) : 0
                  const finalTotal = rows.length > 0 ? num(rows[rows.length - 1].total) : 0
                  const growthMultiple = stage.tradeStart > 0 ? (finalTotal / stage.tradeStart) : 0
                  const remainingStages = rows.filter(r => r.week >= wealth.current_week).length
                  return (
                    <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 5, flex: 1 }}>
                      {[
                        { label: 'DONE', value: `${completedStages}/${rows.length}`, color: '#4ade80' },
                        { label: 'GROWTH', value: `${growthMultiple.toFixed(1)}x`, color: '#22d3ee' },
                        { label: 'PROFIT', value: formatCurrency(totalProfit), color: '#4ade80' },
                        { label: 'W/D', value: formatCurrency(totalWithdraw), color: '#f59e0b' },
                        { label: 'WEEKS', value: remainingStages > 0 ? `~${remainingStages}w` : '🏁', color: '#a78bfa' },
                        { label: 'FINAL', value: formatCurrency(finalTotal), color: '#22d3ee' },
                      ].map((s, i) => (
                        <div key={i} style={{ background: '#0a0f1a', border: '1px solid #1e293b', borderRadius: 6, padding: '8px 8px', textAlign: 'center', display: 'flex', flexDirection: 'column', justifyContent: 'center' }}>
                          <div style={{ color: s.color, fontSize: 14, fontWeight: 900, fontFamily: 'ui-monospace, monospace', lineHeight: 1.1 }}>{s.value}</div>
                          <div style={{ color: '#475569', fontSize: 7, fontWeight: 700, letterSpacing: '0.5px', marginTop: 3, textTransform: 'uppercase' }}>{s.label}</div>
                        </div>
                      ))}
                    </div>
                  )
                })()}
              </div>
              {/* Wealth Growth Curve — uses EliteWealthChart */}
              <div style={{ background: 'linear-gradient(135deg, #0d1220 0%, #0b1120 100%)', border: '1px solid #1e293b', borderRadius: 8, padding: '8px 10px', flex: 1, display: 'flex', flexDirection: 'column', minHeight: 0 }}>
                <div style={{ fontSize: 8, color: '#64748b', fontWeight: 700, letterSpacing: '1px', textTransform: 'uppercase', marginBottom: 4 }}>Wealth Curve</div>
                {rows.length >= 2 && (() => {
                  const curWeek = wealth.current_week || 1
                  const curCap  = Math.max(num(wealth.current_capital), num(currentRow?.trade_start))
                  // Build ChartTrade array: completed stages at t3 + current position
                  const trades: ChartTrade[] = []
                  rows.forEach(r => {
                    if (r.week < curWeek)        trades.push({ stage: r.week, to: num(r.t3) })
                    else if (r.week === curWeek)  trades.push({ stage: r.week, to: curCap })
                  })
                  return (
                    <div style={{ flex: 1, minHeight: 0, display: 'flex', flexDirection: 'column' }}>
                      <EliteWealthChart
                        rows={rows}
                        trades={[...trades].reverse()}
                        currentStage={curWeek}
                        done={false}
                        uid="real"
                        fillContainer
                      />
                    </div>
                  )
                })()}
              </div>
            </div>

          </div>
        </div>

        {/* ── Stats strip — compact, no-wrap ── */}
        {(() => {
          const completedStages = rows.filter(r => r.week < wealth.current_week).length
          const heldAmt = num(wealth.held_amt)
          const cumWithdraw = num(wealth.cum_withdraw)
          return (
            <div style={{ display: 'flex', gap: 4, marginBottom: 4 }}>
              {[
                { label: 'Stage', value: `S${wealth.current_week}` },
                { label: 'Ladder', value: stage.ladder },
                { label: 'Done', value: `${completedStages}/${rows.length}` },
                { label: 'Held', value: formatCurrency(heldAmt) },
                { label: 'Cum W/D', value: formatCurrency(cumWithdraw) },
                { label: 'Book Capital', value: bookCapital === null ? '—' : formatCurrency(bookCapital), wide: true },
              ].map((s, i) => (
                <div key={i} style={{ flex: (s as any).wide ? 1.4 : 1, background: '#131a2b', border: '1px solid #1e293b', borderRadius: 6, padding: '5px 8px', textAlign: 'center' }}>
                  <div style={{ fontSize: 12, fontWeight: 800, color: '#e2e8f0', fontFamily: 'ui-monospace, monospace' }}>{s.value}</div>
                  <div style={{ fontSize: 7, color: '#475569', textTransform: 'uppercase', letterSpacing: '0.6px', marginTop: 1 }}>{s.label}</div>
                </div>
              ))}
            </div>
          )
        })()}

        <div style={{ textAlign: 'center', color: '#1e293b', fontSize: 9, marginTop: 2, paddingTop: 4, borderTop: '1px solid #1e293b' }}>Intellect Finance Lab — Wealth Milestone Tracker</div>
      </div>

      {/* ── Wealth Adjust / Reset slide-over ── */}
      <WealthAdjustPanel
        open={adjustOpen}
        onClose={() => setAdjustOpen(false)}
        environment={runtimeEnv || 'paper'}
        viewedEnvironment={viewedEnv}
        currentModel={selectedModel || headerModel}
        snapshotModel={headerModel}
        availableModels={availableModels.map(m => m.name)}
        onSelectModel={setSelectedModel}
        currentCapital={num(wealth.current_capital)}
        rows={rows.map(r => ({
          week: r.week,
          trade_start: num(r.trade_start),
          t1: num(r.t1),
          t2: num(r.t2),
          t3: num(r.t3),
          phase: r.phase,
        }))}
        onSuccess={() => {
          setAdjustOpen(false)
          // Delay re-fetch: backend now runs refresh_wealth synchronously before
          // returning success, but give an extra buffer for the response to fully
          // propagate through the RuntimeStore before the UI reads it.
          setTimeout(() => setReloadNonce(n => n + 1), 1500)
        }}
      />
    </>
  )
}
