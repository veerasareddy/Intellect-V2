/**
 * DailySystemReport — Expandable 24h deep system analysis panel.
 * 
 * Sits at the bottom of the Analytics page. Hidden by default (collapsed).
 * Generates report on-demand (or shows last generated if fresh).
 * Covers: health score, trade analysis, strategy grades, scanner health,
 * pipeline flow, system anomalies, and recommendations.
 *
 * @author  Veera Sareddy
 * @product Intellect FinLab
 */
import { useState, useCallback } from 'react'

interface DailyReport {
  generated_at: string
  window_start: string
  window_end: string
  environment: string
  health_score: number
  trade_analysis: TradeEntry[]
  strategy_scorecard: StrategyScore[]
  scanner_health: ScannerEntry[]
  system_anomalies: Anomaly[]
  pipeline_flow: PipelineFlow
  recommendations: Recommendation[]
  log_summary: LogSummary
  execution_quality?: Record<string, number>
  silent_strategies?: { strategy_id: string; name: string; type: string; classification?: string }[]
  session_breakdown?: { eth: SessionData; rth: SessionData }
  error?: string
}

interface SessionData {
  trades: number
  wins: number
  losses: number
  pnl: number
  win_rate: number
}

interface TradeEntry {
  trade_id: string
  strategy_name: string
  scanner_name: string
  direction: string
  entry_price: number | null
  exit_price: number | null
  realized_pnl: number | null
  realized_pnl_pct: number | null
  hold_minutes: number | null
  close_reason: string | null
  contract: string | null
  strike: number | null
  outcome: string
  signal_to_fill_seconds: number | null
  issues: string[]
  vix_at_entry: number | null
  qty: number | null
}

interface StrategyScore {
  strategy_name: string
  total_trades: number
  wins: number
  losses: number
  breakeven: number
  total_pnl: number
  avg_win: number | null
  avg_loss: number | null
  avg_hold_min: number | null
  win_rate: number
  profit_factor: number | null
  grade: string
}

interface ScannerEntry {
  scanner_name: string
  total_signals: number
  filled_trades: number
  profitable: number
  unprofitable: number
  blocked_max_pos: number
  net_pnl: number
  fill_rate_pct: number
  is_noisy: boolean
  win_rate: number
  issues: string[]
}

interface Anomaly {
  severity: string
  type: string
  message: string
  line_preview?: string
}

interface PipelineFlow {
  stages: Record<string, number>
  funnel: { signals: number; strategy_pass: number; strategy_confirmed: number; buy_submitted: number; buy_filled: number; closed: number }
  conversion_pct: number
  issues: string[]
  duplicates: { trade_id: string; stage: string; cnt: number }[]
}

interface LogSummary {
  total_lines: number
  error_count: number
  warning_count: number
  critical_count: number
  top_errors?: [string, number][]
  top_warnings?: [string, number][]
}

interface Recommendation {
  priority: string
  category: string
  target: string
  message: string
}

// ── Styles ──────────────────────────────────────────────────────────────────
const S = {
  panel: { background: '#0c1220', border: '1px solid #1e293b', borderRadius: 12, marginTop: 16, overflow: 'hidden' },
  header: { display: 'flex', alignItems: 'center', justifyContent: 'space-between', padding: '12px 16px', cursor: 'pointer', userSelect: 'none' as const },
  headerLeft: { display: 'flex', alignItems: 'center', gap: 10 },
  title: { fontSize: 14, fontWeight: 800, color: '#edf3ff' },
  subtitle: { fontSize: 10, color: '#64748b' },
  badge: { fontSize: 10, fontWeight: 700, borderRadius: 6, padding: '3px 10px' },
  content: { padding: '0 16px 16px', borderTop: '1px solid #1e293b' },
  section: { marginTop: 14 },
  sectionTitle: { fontSize: 11, fontWeight: 700, color: '#64748b', letterSpacing: '0.5px', marginBottom: 8 },
  table: { width: '100%', borderCollapse: 'collapse' as const, fontSize: '0.78rem' },
  th: { padding: '5px 8px', textAlign: 'left' as const, color: '#64748b', fontWeight: 600, fontSize: '0.7rem', borderBottom: '1px solid #1e293b' },
  td: { padding: '5px 8px', borderBottom: '1px solid #1e293b22' },
  btn: { padding: '6px 16px', borderRadius: 6, border: '1px solid #c9a84c44', background: 'rgba(201,168,76,0.1)', color: '#c9a84c', fontWeight: 600, fontSize: '0.78rem', cursor: 'pointer' },
}

function pnlColor(v: number | null): string {
  if (v == null) return '#64748b'
  return v > 0 ? '#22c55e' : v < 0 ? '#ef4444' : '#a9b7d4'
}

function gradeColor(g: string): string {
  if (g === 'A') return '#22c55e'
  if (g === 'B') return '#4ade80'
  if (g === 'C') return '#f59e0b'
  if (g === 'D') return '#fb923c'
  if (g === 'F') return '#ef4444'
  return '#64748b'
}

function healthColor(score: number): string {
  if (score >= 90) return '#22c55e'
  if (score >= 75) return '#4ade80'
  if (score >= 60) return '#f59e0b'
  return '#ef4444'
}

function priorityColor(p: string): string {
  if (p === 'HIGH') return '#ef4444'
  if (p === 'MEDIUM') return '#f59e0b'
  return '#64748b'
}

// ── Component ───────────────────────────────────────────────────────────────
export function DailySystemReport() {
  const [expanded, setExpanded] = useState(false)
  const [report, setReport] = useState<DailyReport | null>(null)
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState<string | null>(null)

  const fetchReport = useCallback(async () => {
    try {
      const res = await fetch('/api/daily-report', { cache: 'no-store' })
      if (!res.ok) throw new Error(`HTTP ${res.status}`)
      const json = await res.json()
      if (json.data) setReport(json.data)
    } catch (e) {
      // Silently fail on load — report may not exist yet
    }
  }, [])

  const generateReport = useCallback(async () => {
    setLoading(true)
    setError(null)
    try {
      const res = await fetch('/api/daily-report/generate', { method: 'POST' })
      if (!res.ok) throw new Error(`HTTP ${res.status}`)
      const json = await res.json()
      if (json.data) setReport(json.data)
    } catch (e) {
      setError(e instanceof Error ? e.message : 'Generation failed')
    } finally {
      setLoading(false)
    }
  }, [])

  const handleToggle = () => {
    if (!expanded && !report) fetchReport()
    setExpanded(!expanded)
  }

  const downloadReport = useCallback(() => {
    if (!report) return
    const dateStr = report.window_end?.slice(0, 10) || 'unknown'
    const blob = new Blob([JSON.stringify(report, null, 2)], { type: 'application/json' })
    const url = URL.createObjectURL(blob)
    const a = document.createElement('a')
    a.href = url
    a.download = `daily_report_${dateStr}.json`
    a.click()
    URL.revokeObjectURL(url)
  }, [report])

  const downloadHTML = useCallback(() => {
    if (!report) return
    const dateStr = report.window_end?.slice(0, 10) || 'unknown'
    // Find the report content section and export it
    const el = document.getElementById('daily-report-content')
    if (!el) return
    const styles = `<style>body{background:#0c1220;color:#edf3ff;font-family:system-ui,-apple-system,sans-serif;padding:20px}table{border-collapse:collapse;width:100%}th,td{padding:5px 8px;text-align:left;border-bottom:1px solid #1e293b}th{color:#64748b;font-size:11px}</style>`
    const html = `<!DOCTYPE html><html><head><meta charset="utf-8"><title>Daily Report ${dateStr}</title>${styles}</head><body><h1>Daily System Report — ${dateStr}</h1><p>Generated: ${new Date(report.generated_at).toLocaleString()} | Health: ${report.health_score}/100 | Trades: ${report.trade_analysis.length}</p>${el.innerHTML}</body></html>`
    const blob = new Blob([html], { type: 'text/html' })
    const url = URL.createObjectURL(blob)
    const a = document.createElement('a')
    a.href = url
    a.download = `daily_report_${dateStr}.html`
    a.click()
    URL.revokeObjectURL(url)
  }, [report])

  const genTime = report?.generated_at
    ? new Date(report.generated_at).toLocaleString([], { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit', second: '2-digit' })
    : null

  return (
    <div style={S.panel}>
      {/* Header — always visible */}
      <div style={S.header} onClick={handleToggle}>
        <div style={S.headerLeft}>
          <span style={{ fontSize: 16 }}>📊</span>
          <div>
            <div style={S.title}>Daily System Report (24h Deep Analysis)</div>
            <div style={S.subtitle}>
              {genTime ? `Last generated: ${genTime}` : 'Click to expand · Generate on-demand'}
            </div>
          </div>
        </div>
        <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
          {report && (
            <span style={{ ...S.badge, color: healthColor(report.health_score), background: healthColor(report.health_score) + '18', border: `1px solid ${healthColor(report.health_score)}44` }}>
              Health: {report.health_score}/100
            </span>
          )}
          <span style={{ color: '#64748b', fontSize: 14 }}>{expanded ? '▼' : '▶'}</span>
        </div>
      </div>

      {/* Content — expandable */}
      {expanded && (
        <div style={S.content}>
          {/* Generate + Download Buttons */}
          <div style={{ display: 'flex', alignItems: 'center', gap: 12, marginTop: 12, marginBottom: 8, flexWrap: 'wrap' }}>
            <button type="button" style={S.btn} onClick={generateReport} disabled={loading}>
              {loading ? '⏳ Generating...' : '🔄 Generate Report (Last 24h)'}
            </button>
            {report && (
              <>
                <button type="button" style={{ ...S.btn, background: 'rgba(34,197,94,0.08)', borderColor: '#22c55e44', color: '#22c55e' }} onClick={downloadHTML}>
                  📥 Download HTML
                </button>
                <button type="button" style={{ ...S.btn, background: 'rgba(167,139,250,0.08)', borderColor: '#a78bfa44', color: '#a78bfa' }} onClick={downloadReport}>
                  💾 Download JSON
                </button>
              </>
            )}
            {error && <span style={{ color: '#ef4444', fontSize: 11 }}>{error}</span>}
            {report && <span style={{ color: '#64748b', fontSize: 10 }}>Window: {report.window_start?.slice(0, 19)} → {report.window_end?.slice(0, 19)}</span>}
          </div>

          {report && (
            <div id="daily-report-content">
              {/* ── Health Score Banner ────────────────────── */}
              <div style={{ display: 'flex', alignItems: 'center', gap: 16, padding: '10px 14px', background: healthColor(report.health_score) + '08', border: `1px solid ${healthColor(report.health_score)}22`, borderRadius: 8, marginBottom: 12 }}>
                <div style={{ fontSize: 28, fontWeight: 900, color: healthColor(report.health_score), fontFamily: 'ui-monospace, monospace' }}>
                  {report.health_score}
                </div>
                <div>
                  <div style={{ fontSize: 12, fontWeight: 700, color: '#edf3ff' }}>System Health Score</div>
                  <div style={{ fontSize: 10, color: '#64748b' }}>
                    {report.health_score >= 90 ? 'Excellent — system operating cleanly' :
                     report.health_score >= 75 ? 'Good — minor issues to review' :
                     report.health_score >= 60 ? 'Degraded — action needed' : 'Critical — immediate attention required'}
                  </div>
                </div>
                <div style={{ marginLeft: 'auto', display: 'flex', gap: 16, fontSize: 11, color: '#a9b7d4' }}>
                  <span>Trades: {report.trade_analysis.length}</span>
                  <span>Errors: {report.log_summary?.error_count ?? 0}</span>
                  <span>Anomalies: {report.system_anomalies.length}</span>
                </div>
              </div>

              {/* ── Recommendations (Top Priority) ────────── */}
              {report.recommendations.length > 0 && (
                <div style={S.section}>
                  <div style={S.sectionTitle}>🎯 RECOMMENDATIONS & ACTION ITEMS</div>
                  <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                    {report.recommendations.map((r, i) => (
                      <div key={i} style={{ display: 'flex', alignItems: 'flex-start', gap: 8, padding: '6px 10px', background: '#131b2e', borderRadius: 6, border: '1px solid #1e293b' }}>
                        <span style={{ ...S.badge, color: priorityColor(r.priority), background: priorityColor(r.priority) + '15', border: `1px solid ${priorityColor(r.priority)}33`, minWidth: 48, textAlign: 'center' as const }}>
                          {r.priority}
                        </span>
                        <span style={{ fontSize: 11, color: '#a9b7d4', flex: 1 }}>{r.message}</span>
                        <span style={{ fontSize: 9, color: '#475569', fontFamily: 'ui-monospace, monospace' }}>{r.category}</span>
                      </div>
                    ))}
                  </div>
                </div>
              )}

              {/* ── Strategy Scorecard ────────────────────── */}
              {report.strategy_scorecard.length > 0 && (
                <div style={S.section}>
                  <div style={S.sectionTitle}>📈 STRATEGY SCORECARD</div>
                  <div style={{ overflowX: 'auto' }}>
                    <table style={S.table}>
                      <thead>
                        <tr>
                          {['Strategy', 'Grade', 'Trades', 'W/L', 'Win %', 'PF', 'Avg Win', 'Avg Loss', 'Total P/L', 'Avg Hold'].map(h => (
                            <th key={h} style={S.th}>{h}</th>
                          ))}
                        </tr>
                      </thead>
                      <tbody>
                        {report.strategy_scorecard.map(s => (
                          <tr key={s.strategy_name}>
                            <td style={{ ...S.td, color: '#edf3ff', fontWeight: 600 }}>{s.strategy_name}</td>
                            <td style={{ ...S.td, color: gradeColor(s.grade), fontWeight: 800, fontSize: 13 }}>{s.grade}</td>
                            <td style={{ ...S.td, color: '#a9b7d4' }}>{s.total_trades}</td>
                            <td style={{ ...S.td, color: '#a9b7d4' }}>{s.wins}/{s.losses}</td>
                            <td style={{ ...S.td, color: s.win_rate >= 60 ? '#22c55e' : s.win_rate >= 45 ? '#f59e0b' : '#ef4444', fontWeight: 600 }}>{s.win_rate}%</td>
                            <td style={{ ...S.td, color: '#c9a84c' }}>{s.profit_factor ?? '—'}</td>
                            <td style={{ ...S.td, color: '#22c55e', fontFamily: 'ui-monospace, monospace' }}>{s.avg_win != null ? `+$${s.avg_win.toFixed(0)}` : '—'}</td>
                            <td style={{ ...S.td, color: '#ef4444', fontFamily: 'ui-monospace, monospace' }}>{s.avg_loss != null ? `$${s.avg_loss.toFixed(0)}` : '—'}</td>
                            <td style={{ ...S.td, color: pnlColor(s.total_pnl), fontWeight: 700, fontFamily: 'ui-monospace, monospace' }}>
                              {(s.total_pnl ?? 0) >= 0 ? '+' : ''}{(s.total_pnl ?? 0).toFixed(0)}
                            </td>
                            <td style={{ ...S.td, color: '#64748b' }}>{s.avg_hold_min != null ? `${s.avg_hold_min.toFixed(0)}m` : '—'}</td>
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  </div>
                </div>
              )}

              {/* ── Trade-by-Trade Analysis ────────────────── */}
              {report.trade_analysis.length > 0 && (
                <div style={S.section}>
                  <div style={S.sectionTitle}>🔍 TRADE-BY-TRADE ANALYSIS ({report.trade_analysis.length} trades)</div>
                  <div style={{ overflowX: 'auto' }}>
                    <table style={S.table}>
                      <thead>
                        <tr>
                          {['#', 'Contract', 'Dir', 'Qty', 'Entry', 'Exit', 'P/L', '%', 'Hold', 'Fill Lag', 'Exit Reason', 'Issues'].map(h => (
                            <th key={h} style={S.th}>{h}</th>
                          ))}
                        </tr>
                      </thead>
                      <tbody>
                        {report.trade_analysis.map((t, i) => {
                          const icon = t.outcome === 'WIN' ? '🟢' : t.outcome === 'LOSS' ? '🔴' : '⚪'
                          return (
                            <tr key={t.trade_id || i}>
                              <td style={{ ...S.td, color: '#64748b', fontSize: 10 }}>{icon} {t.trade_id?.slice(-5)}</td>
                              <td style={{ ...S.td, color: '#7dd3fc', fontFamily: 'ui-monospace, monospace', fontWeight: 600, fontSize: 11 }}>{t.contract || '—'}</td>
                              <td style={{ ...S.td, color: t.direction === 'bullish' ? '#22c55e' : '#ef4444', fontWeight: 600 }}>{t.direction === 'bullish' ? 'CALL' : 'PUT'}</td>
                              <td style={{ ...S.td, color: '#a9b7d4', fontFamily: 'ui-monospace, monospace' }}>{t.qty ?? '—'}</td>
                              <td style={{ ...S.td, color: '#a9b7d4', fontFamily: 'ui-monospace, monospace' }}>{t.entry_price?.toFixed(2) ?? '—'}</td>
                              <td style={{ ...S.td, color: '#a9b7d4', fontFamily: 'ui-monospace, monospace' }}>{t.exit_price?.toFixed(2) ?? '—'}</td>
                              <td style={{ ...S.td, color: pnlColor(t.realized_pnl), fontWeight: 700, fontFamily: 'ui-monospace, monospace' }}>
                                {t.realized_pnl != null ? `${t.realized_pnl >= 0 ? '+' : ''}$${t.realized_pnl.toFixed(0)}` : '—'}
                              </td>
                              <td style={{ ...S.td, color: pnlColor(t.realized_pnl_pct) }}>
                                {t.realized_pnl_pct != null ? `${t.realized_pnl_pct > 0 ? '+' : ''}${t.realized_pnl_pct.toFixed(1)}%` : ''}
                              </td>
                              <td style={{ ...S.td, color: (t.hold_minutes || 0) > 15 ? '#f59e0b' : '#64748b' }}>
                                {t.hold_minutes != null ? `${t.hold_minutes.toFixed(0)}m` : '—'}
                              </td>
                              <td style={{ ...S.td, color: (t.signal_to_fill_seconds || 0) > 60 ? '#f59e0b' : '#64748b', fontSize: 10 }}>
                                {t.signal_to_fill_seconds != null ? `${t.signal_to_fill_seconds.toFixed(0)}s` : '—'}
                              </td>
                              <td style={{ ...S.td, color: '#a9b7d4', fontSize: 10 }}>{t.close_reason || '—'}</td>
                              <td style={{ ...S.td, maxWidth: 200 }}>
                                {t.issues.length > 0 ? (
                                  <div style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
                                    {t.issues.map((iss, j) => (
                                      <span key={j} style={{ fontSize: 9, color: '#f59e0b', lineHeight: 1.3 }}>⚠️ {iss}</span>
                                    ))}
                                  </div>
                                ) : <span style={{ fontSize: 9, color: '#22c55e' }}>✓ Clean</span>}
                              </td>
                            </tr>
                          )
                        })}
                      </tbody>
                    </table>
                  </div>
                </div>
              )}

              {/* ── Scanner Health ─────────────────────────── */}
              {report.scanner_health.length > 0 && (
                <div style={S.section}>
                  <div style={S.sectionTitle}>📡 SCANNER HEALTH</div>
                  <div style={{ overflowX: 'auto' }}>
                    <table style={S.table}>
                      <thead>
                        <tr>
                          {['Scanner', 'Signals', 'Fills', 'Fill %', 'Win %', 'Net P/L', 'Blocked', 'Noisy?', 'Issues'].map(h => (
                            <th key={h} style={S.th}>{h}</th>
                          ))}
                        </tr>
                      </thead>
                      <tbody>
                        {report.scanner_health.map(s => (
                          <tr key={s.scanner_name}>
                            <td style={{ ...S.td, color: '#edf3ff', fontWeight: 600, fontSize: 11 }}>{s.scanner_name}</td>
                            <td style={{ ...S.td, color: s.total_signals > 20 ? '#f59e0b' : '#a9b7d4' }}>{s.total_signals}</td>
                            <td style={{ ...S.td, color: '#a9b7d4' }}>{s.filled_trades}</td>
                            <td style={{ ...S.td, color: s.fill_rate_pct < 10 ? '#ef4444' : '#a9b7d4' }}>{s.fill_rate_pct}%</td>
                            <td style={{ ...S.td, color: s.win_rate >= 50 ? '#22c55e' : s.win_rate > 0 ? '#ef4444' : '#64748b' }}>{s.win_rate}%</td>
                            <td style={{ ...S.td, color: pnlColor(s.net_pnl), fontWeight: 600, fontFamily: 'ui-monospace, monospace' }}>
                              {(s.net_pnl ?? 0) >= 0 ? '+' : ''}{(s.net_pnl ?? 0).toFixed(0)}
                            </td>
                            <td style={{ ...S.td, color: '#64748b' }}>{s.blocked_max_pos}</td>
                            <td style={{ ...S.td, color: s.is_noisy ? '#ef4444' : '#22c55e', fontWeight: 700 }}>{s.is_noisy ? '🔴 YES' : '✓'}</td>
                            <td style={{ ...S.td, maxWidth: 180 }}>
                              {s.issues.length > 0 ? (
                                <span style={{ fontSize: 9, color: '#f59e0b' }}>{s.issues[0]}</span>
                              ) : <span style={{ fontSize: 9, color: '#22c55e' }}>OK</span>}
                            </td>
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  </div>
                </div>
              )}

              {/* ── Pipeline Flow ─────────────────────────── */}
              {report.pipeline_flow?.funnel && (
                <div style={S.section}>
                  <div style={S.sectionTitle}>🔧 PIPELINE FLOW (Signal → Close)</div>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 4, padding: '8px 12px', background: '#131b2e', borderRadius: 8 }}>
                    {[
                      { label: 'Signals', count: report.pipeline_flow.funnel.signals, color: '#a78bfa' },
                      { label: 'Passed', count: report.pipeline_flow.funnel.strategy_pass, color: '#8b5cf6' },
                      { label: 'Confirmed', count: report.pipeline_flow.funnel.strategy_confirmed, color: '#22c55e' },
                      { label: 'Submitted', count: report.pipeline_flow.funnel.buy_submitted, color: '#c9a84c' },
                      { label: 'Filled', count: report.pipeline_flow.funnel.buy_filled, color: '#22c55e' },
                      { label: 'Closed', count: report.pipeline_flow.funnel.closed, color: '#10b981' },
                    ].map((stage, idx) => {
                      const maxVal = Math.max(report.pipeline_flow.funnel.signals, 1)
                      const pct = Math.round((stage.count / maxVal) * 100)
                      return (
                        <div key={stage.label} style={{ flex: 1, display: 'flex', flexDirection: 'column', alignItems: 'center', gap: 2 }}>
                          <div style={{ fontSize: 9, color: '#475569', fontWeight: 600 }}>{stage.label}</div>
                          <div style={{ width: '100%', height: 20, background: '#0a0f18', borderRadius: 4, overflow: 'hidden', position: 'relative', border: '1px solid #1e293b' }}>
                            <div style={{ position: 'absolute', left: 0, top: 0, bottom: 0, width: `${pct}%`, background: stage.color, opacity: 0.7, borderRadius: 3 }} />
                            <div style={{ position: 'relative', display: 'flex', alignItems: 'center', justifyContent: 'center', height: '100%', fontSize: 11, fontWeight: 800, color: '#f8fafc' }}>
                              {stage.count}
                            </div>
                          </div>
                          {idx > 0 && stage.count < ([report.pipeline_flow.funnel.signals, report.pipeline_flow.funnel.strategy_pass, report.pipeline_flow.funnel.strategy_confirmed, report.pipeline_flow.funnel.buy_submitted, report.pipeline_flow.funnel.buy_filled, report.pipeline_flow.funnel.closed][idx - 1] || 0) && (
                            <div style={{ fontSize: 8, color: '#ef4444' }}>
                              -{([report.pipeline_flow.funnel.signals, report.pipeline_flow.funnel.strategy_pass, report.pipeline_flow.funnel.strategy_confirmed, report.pipeline_flow.funnel.buy_submitted, report.pipeline_flow.funnel.buy_filled, report.pipeline_flow.funnel.closed][idx - 1] || 0) - stage.count}
                            </div>
                          )}
                        </div>
                      )
                    })}
                  </div>
                  <div style={{ marginTop: 6, fontSize: 10, color: '#64748b' }}>
                    Overall conversion: <span style={{ color: '#c9a84c', fontWeight: 700 }}>{report.pipeline_flow.conversion_pct}%</span> signal-to-fill
                  </div>
                  {report.pipeline_flow.issues.length > 0 && (
                    <div style={{ marginTop: 6, display: 'flex', flexDirection: 'column', gap: 3 }}>
                      {report.pipeline_flow.issues.map((iss, i) => (
                        <span key={i} style={{ fontSize: 10, color: '#ef4444' }}>⚠️ {iss}</span>
                      ))}
                    </div>
                  )}
                </div>
              )}

              {/* ── System Anomalies ──────────────────────── */}
              {report.system_anomalies.length > 0 && (
                <div style={S.section}>
                  <div style={S.sectionTitle}>⚠️ SYSTEM ANOMALIES ({report.system_anomalies.length})</div>
                  <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
                    {report.system_anomalies.map((a, i) => (
                      <div key={i} style={{ display: 'flex', alignItems: 'flex-start', gap: 8, padding: '5px 10px', background: a.severity === 'CRITICAL' ? 'rgba(239,68,68,0.05)' : 'rgba(245,158,11,0.04)', borderRadius: 6, border: `1px solid ${a.severity === 'CRITICAL' ? '#ef444422' : '#f59e0b22'}` }}>
                        <span style={{ fontSize: 9, fontWeight: 700, color: a.severity === 'CRITICAL' ? '#ef4444' : '#f59e0b', minWidth: 55 }}>{a.severity}</span>
                        <div style={{ flex: 1 }}>
                          <div style={{ fontSize: 11, color: '#a9b7d4' }}>{a.message}</div>
                          {a.line_preview && <div style={{ fontSize: 9, color: '#475569', fontFamily: 'ui-monospace, monospace', marginTop: 2 }}>{a.line_preview}</div>}
                        </div>
                        <span style={{ fontSize: 9, color: '#475569' }}>{a.type}</span>
                      </div>
                    ))}
                  </div>
                </div>
              )}

              {/* ── Log Summary ────────────────────────────── */}
              {report.log_summary && (
                <div style={S.section}>
                  <div style={S.sectionTitle}>📋 LOG SUMMARY</div>
                  <div style={{ display: 'flex', gap: 16, flexWrap: 'wrap', fontSize: 11 }}>
                    <span style={{ color: '#a9b7d4' }}>Total lines: <b style={{ color: '#edf3ff' }}>{(report.log_summary.total_lines || 0).toLocaleString()}</b></span>
                    <span style={{ color: '#a9b7d4' }}>Errors: <b style={{ color: report.log_summary.error_count > 0 ? '#ef4444' : '#22c55e' }}>{report.log_summary.error_count}</b></span>
                    <span style={{ color: '#a9b7d4' }}>Warnings: <b style={{ color: report.log_summary.warning_count > 10 ? '#f59e0b' : '#a9b7d4' }}>{report.log_summary.warning_count}</b></span>
                    <span style={{ color: '#a9b7d4' }}>Critical: <b style={{ color: (report.log_summary.critical_count || 0) > 0 ? '#ef4444' : '#22c55e' }}>{report.log_summary.critical_count || 0}</b></span>
                  </div>
                  {report.log_summary.top_errors && report.log_summary.top_errors.length > 0 && (
                    <div style={{ marginTop: 8 }}>
                      <div style={{ fontSize: 10, color: '#64748b', fontWeight: 600, marginBottom: 4 }}>Top Errors:</div>
                      {report.log_summary.top_errors.slice(0, 5).map(([msg, cnt], i) => (
                        <div key={i} style={{ fontSize: 10, color: '#ef4444', fontFamily: 'ui-monospace, monospace', marginBottom: 2 }}>
                          [{cnt}x] {msg}
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              )}

              {/* ── Execution Quality ─────────────────────── */}
              {report.execution_quality && (report.execution_quality as any).total_fills > 0 && (
                <div style={S.section}>
                  <div style={S.sectionTitle}>⚡ EXECUTION QUALITY</div>
                  <div style={{ display: 'flex', gap: 20, flexWrap: 'wrap', padding: '8px 12px', background: '#131b2e', borderRadius: 8 }}>
                    {[
                      { label: 'Total Fills', value: (report.execution_quality as any).total_fills, color: '#edf3ff' },
                      { label: 'Avg Slippage', value: `${(report.execution_quality as any).avg_slippage_pct?.toFixed(2) ?? 0}%`, color: (report.execution_quality as any).avg_slippage_pct > 1 ? '#f59e0b' : '#22c55e' },
                      { label: 'Avg Fill Speed', value: `${(report.execution_quality as any).avg_fill_latency_sec?.toFixed(0) ?? 0}s`, color: (report.execution_quality as any).avg_fill_latency_sec > 60 ? '#f59e0b' : '#22c55e' },
                      { label: 'Max Fill Speed', value: `${(report.execution_quality as any).max_fill_latency_sec?.toFixed(0) ?? 0}s`, color: (report.execution_quality as any).max_fill_latency_sec > 120 ? '#ef4444' : '#a9b7d4' },
                      { label: 'Fast Fills (<30s)', value: `${(report.execution_quality as any).fast_fills_pct?.toFixed(0) ?? 0}%`, color: (report.execution_quality as any).fast_fills_pct >= 80 ? '#22c55e' : '#f59e0b' },
                    ].map((m, i) => (
                      <div key={i} style={{ textAlign: 'center' }}>
                        <div style={{ fontSize: 9, color: '#475569', fontWeight: 600 }}>{m.label}</div>
                        <div style={{ fontSize: 14, fontWeight: 800, color: m.color, fontFamily: 'ui-monospace, monospace' }}>{m.value}</div>
                      </div>
                    ))}
                  </div>
                </div>
              )}

              {/* ── Session Breakdown (ETH vs RTH) ───────── */}
              {report.session_breakdown && ((report.session_breakdown as any).eth?.trades > 0 || (report.session_breakdown as any).rth?.trades > 0) && (
                <div style={S.section}>
                  <div style={S.sectionTitle}>🕐 SESSION BREAKDOWN (ETH vs RTH)</div>
                  <div style={{ display: 'flex', gap: 12 }}>
                    {[
                      { label: 'ETH (Extended Hours)', data: (report.session_breakdown as any).eth, icon: '🌙' },
                      { label: 'RTH (Regular Hours)', data: (report.session_breakdown as any).rth, icon: '☀️' },
                    ].filter(s => s.data?.trades > 0).map((session, i) => (
                      <div key={i} style={{ flex: 1, padding: '10px 14px', background: '#131b2e', borderRadius: 8, border: '1px solid #1e293b' }}>
                        <div style={{ fontSize: 11, fontWeight: 700, color: '#a9b7d4', marginBottom: 6 }}>{session.icon} {session.label}</div>
                        <div style={{ display: 'flex', gap: 16, fontSize: 11 }}>
                          <span style={{ color: '#a9b7d4' }}>Trades: <b style={{ color: '#edf3ff' }}>{session.data.trades}</b></span>
                          <span style={{ color: '#a9b7d4' }}>W/L: <b style={{ color: '#edf3ff' }}>{session.data.wins}/{session.data.losses}</b></span>
                          <span style={{ color: '#a9b7d4' }}>WR: <b style={{ color: session.data.win_rate >= 60 ? '#22c55e' : session.data.win_rate >= 45 ? '#f59e0b' : '#ef4444' }}>{session.data.win_rate}%</b></span>
                          <span style={{ color: '#a9b7d4' }}>P/L: <b style={{ color: pnlColor(session.data.pnl), fontFamily: 'ui-monospace, monospace' }}>{(session.data.pnl ?? 0) >= 0 ? '+' : ''}{(session.data.pnl ?? 0).toFixed(0)}</b></span>
                        </div>
                      </div>
                    ))}
                  </div>
                </div>
              )}

              {/* ── Silent Strategies ─────────────────────── */}
              {report.silent_strategies && (report.silent_strategies as any[]).length > 0 && (
                <div style={S.section}>
                  <div style={S.sectionTitle}>🔇 SILENT STRATEGIES (Enabled but not firing)</div>
                  <div style={{ display: 'flex', flexWrap: 'wrap', gap: 6 }}>
                    {(report.silent_strategies as any[]).map((s: any, i: number) => {
                      const cls = s.classification || 'regime_dormant'
                      const colorMap: Record<string, { bg: string; border: string; text: string; icon: string }> = {
                        broken: { bg: 'rgba(239,68,68,0.08)', border: '#ef444422', text: '#ef4444', icon: '🔴' },
                        disable_candidate: { bg: 'rgba(107,114,128,0.08)', border: '#6b728022', text: '#6b7280', icon: '⚫' },
                        regime_dormant: { bg: 'rgba(245,158,11,0.08)', border: '#f59e0b22', text: '#f59e0b', icon: '🟡' },
                      }
                      const c = colorMap[cls] || colorMap.regime_dormant
                      return (
                        <span key={i} style={{ fontSize: 10, padding: '3px 8px', borderRadius: 4, background: c.bg, border: `1px solid ${c.border}`, color: c.text }} title={`Classification: ${cls}`}>
                          {c.icon} {s.name || s.strategy_id}
                        </span>
                      )
                    })}
                  </div>
                  <div style={{ marginTop: 4, fontSize: 9, color: '#475569' }}>
                    <span style={{ color: '#ef4444' }}>🔴 Broken</span> = scanner pattern mismatch &nbsp;
                    <span style={{ color: '#f59e0b' }}>🟡 Dormant</span> = regime conditions not met &nbsp;
                    <span style={{ color: '#6b7280' }}>⚫ Disable?</span> = no patterns configured
                  </div>
                </div>
              )}

              <div style={{ marginTop: 16, textAlign: 'center', fontSize: 9, color: '#475569' }}>
                Report generated at {report.generated_at ? new Date(report.generated_at).toLocaleString([], { year: 'numeric', month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit', second: '2-digit' }) : 'N/A'} · Environment: {report.environment}
              </div>
            </div>
          )}

          {!report && !loading && (
            <div style={{ padding: '20px 0', textAlign: 'center', color: '#64748b', fontSize: 12 }}>
              No report generated yet. Click "Generate Report" to analyze the last 24 hours.
            </div>
          )}
        </div>
      )}
    </div>
  )
}
