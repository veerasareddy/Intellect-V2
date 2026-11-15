/**
 * TradeStoryElitePage — Institutional-grade forensic trade dissection.
 *
 * Bloomberg-terminal density. Every fact, every number, every decision.
 * Frame-by-frame replay with visual pipeline flow.
 */

import { useState, useEffect, useCallback } from 'react'

// ── Types ────────────────────────────────────────────────────────────

interface ScannerRule { name: string; passed: boolean; value?: string }

interface EliteStory {
  trade_id: string
  header: {
    trade_id: string; session_trade_num: number | null; direction: string
    underlying_symbol: string; strategy_name: string; scanner_name: string
    environment: string; session_date: string; entry_price: number | null
    exit_price: number | null; realized_pnl: number | null
    realized_pnl_pct: number | null; outcome: string; contracts: number | null
    position_value: number | null; hold_seconds: number | null
    hold_display: string | null; close_reason: string; close_reason_label: string
    wealth_model: string | null; created_at: string; closed_at: string | null
    vix_at_entry: number | null; broker: string
  }
  scanner_signal: {
    scanner_name: string; signal_timestamp: string | null; symbol: string
    direction: string; rules: ScannerRule[]; rules_passed: number
    rules_total: number; signal_log: Record<string, number | null> | null
    target_pct: number | null; stop_pct: number | null; rr_ratio: number | null
  }
  strategy_evaluation: {
    strategy_name: string; decision: string; timestamp: string | null
    elapsed_from_signal_ms: number | null; scanner_rules: ScannerRule[]
    criteria_met: string[]; criteria_failed: string[]
    decision_log_rules: Array<Record<string, unknown>>
  }
  hunter_confirmation: {
    result: string; timestamp: string | null
    elapsed_from_strategy_ms: number | null; engine: string | null
    profile: string | null; mode: string | null; pattern: string | null
    is_bypass: boolean; score: number | null
    rules: Array<Record<string, unknown>>
    gates_met?: string[]; gates_failed?: string[]
  }
  option_gateway: {
    outcome: 'GO' | 'NO_GO' | 'BYPASSED' | 'INSUFFICIENT_DATA' | 'NOT_RUN'
    reason: string | null
    failed_checks: string[]
    bar_count: number | null
    ema8: number | null; ema21: number | null
    ha_direction: string | null; sma18_value: number | null
    check_sma18: string | null
    check_ema_8_vs_21: string | null
    check_moxy_mom: string | null
    check_ha: string | null
    timestamp: string | null
    elapsed_from_strategy_ms: number | null
  }
  option_selection: {
    timestamp: string | null; elapsed_from_hunter_ms: number | null
    contract_symbol: string | null; strike: number | null; right: string | null
    expiry: string | null; selection_method: string | null
    delta_target: number | null; delta_actual: number | null; delta_error: number | null
    greeks: Record<string, number | null>
    pricing: { bid: number | null; ask: number | null; mid: number | null; spread: number | null }
    spread_limit: number | null
  }
  pre_trade_calculations: {
    timestamp: string | null; wealth_model: string | null; wealth_stage: string | null
    available_capital: number | null; capital_allocated: number | null
    contracts: number | null; entry_price_used: number | null; multiplier: number
    position_value: number | null; target_pct: number | null; stop_loss_pct: number | null
    target_price: number | null; stop_price: number | null
    max_contracts_config: number | null; affordability: string | null
  }
  order_execution: {
    order_id: number | null; submitted_timestamp: string | null
    filled_timestamp: string | null; fill_latency_ms: number | null
    submitted_price: number | null; fill_price: number | null
    slippage: number | null; slippage_pct: number | null
    quantity_requested: number | null; quantity_filled: number | null
    commission: number | null; broker: string; signal_to_fill_ms: number | null
  }
  position_monitoring: {
    mfe: { price: number | null; pct: number | null; time_to_max: string | null } | null
    mae: { price: number | null; pct: number | null } | null
    target_price: number | null; stop_price: number | null
    target_pct: number | null; stop_loss_pct: number | null
    shield_events: Array<{ timestamp: string; stage: string; details: Record<string, unknown> }>
  }
  exit: {
    close_reason: string; close_reason_label: string; exit_order_id: number | null
    sell_submitted_timestamp: string | null; sell_filled_timestamp: string | null
    sell_fill_latency_ms: number | null; sell_fill_price: number | null
    commission: number | null; entry_price: number | null; exit_price: number | null
    realized_pnl: number | null; realized_pnl_pct: number | null
    vs_target_pct: number | null; left_on_table_pct: number | null
    exited_too_early: boolean | null
  }
  post_trade_analytics: {
    entry_quality_grade: string | null; confirmation_grade: string | null
    execution_grade: string | null; classification: string
    strategy_stats: { total_trades: number; wins: number; win_rate: number; expectancy: number; avg_win: number | null; avg_loss: number | null } | null
    this_trade_vs_avg: { pnl_vs_expectancy: number | null; assessment: string | null }
    issues: Array<{ type: string; message: string }>
  }
  raw_data: Record<string, unknown>
  data_completeness: Record<string, boolean>
}

// ── Design tokens ────────────────────────────────────────────────────
const M = "'SF Mono', ui-monospace, SFMono-Regular, monospace"
const G = '#22c55e'  // green
const R = '#ef4444'  // red
const Au = '#c9a84c' // gold
const Sl = '#94a3b8' // slate
const D = '#475569'  // dim
const Bg = '#0a0e17' // deep bg

function formatMs(ms: number | null | undefined): string {
  if (ms == null) return '—'
  if (ms < 1000) return `${ms.toFixed(0)}ms`
  return `${(ms / 1000).toFixed(2)}s`
}
function formatET(ts: string | null | undefined): string {
  if (!ts) return '—'
  try { return new Date(ts).toLocaleTimeString('en-US', { hour: '2-digit', minute: '2-digit', second: '2-digit', hour12: false, timeZone: 'America/New_York' }) + ' ET' }
  catch { return ts.slice(11, 19) + ' ET' }
}
function pnlStr(v: number | null | undefined): string {
  if (v == null) return '—'
  return `${v >= 0 ? '+' : ''}$${v.toLocaleString(undefined, { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`
}

// ── Micro components ─────────────────────────────────────────────────

function Pip({ label, value, color, big }: { label: string; value: string | number | null | undefined; color?: string; big?: boolean }) {
  if (value == null || value === '') return null
  return (
    <div style={{ minWidth: big ? 100 : 60 }}>
      <div style={{ fontSize: 8, color: D, fontWeight: 700, letterSpacing: '0.8px', textTransform: 'uppercase', marginBottom: 1 }}>{label}</div>
      <div style={{ fontSize: big ? 14 : 11, fontWeight: big ? 900 : 700, color: color || '#e2e8f0', fontFamily: M, lineHeight: 1.2 }}>{value}</div>
    </div>
  )
}

function Stage({ num, icon, title, time, elapsed, children, accent }: {
  num: number; icon: string; title: string; time?: string | null; elapsed?: string | null; children: React.ReactNode; accent?: string
}) {
  const c = accent || Au
  return (
    <div style={{ display: 'flex', gap: 0 }}>
      {/* Pipeline rail */}
      <div style={{ width: 32, display: 'flex', flexDirection: 'column', alignItems: 'center', flexShrink: 0 }}>
        <div style={{ width: 24, height: 24, borderRadius: '50%', background: `${c}18`, border: `2px solid ${c}55`, display: 'flex', alignItems: 'center', justifyContent: 'center', fontSize: 11 }}>{icon}</div>
        <div style={{ flex: 1, width: 2, background: `${c}22`, minHeight: 20 }} />
      </div>
      {/* Content */}
      <div style={{ flex: 1, paddingBottom: 8, paddingLeft: 8 }}>
        <div style={{ display: 'flex', alignItems: 'baseline', gap: 8, marginBottom: 6 }}>
          <span style={{ fontSize: 8, color: D, fontWeight: 800 }}>STAGE {num}</span>
          <span style={{ fontSize: 10, color: c, fontWeight: 800, letterSpacing: '0.5px', textTransform: 'uppercase' }}>{title}</span>
          {time && <span style={{ fontSize: 9, color: Sl, fontFamily: M }}>{time}</span>}
          {elapsed && <span style={{ fontSize: 8, color: D, background: `${c}11`, padding: '1px 6px', borderRadius: 3, fontFamily: M }}>+{elapsed}</span>}
        </div>
        <div style={{ padding: '8px 10px', borderRadius: 8, background: 'rgba(15,23,42,0.6)', border: '1px solid rgba(148,163,184,0.07)' }}>
          {children}
        </div>
      </div>
    </div>
  )
}

function RuleChip({ rule }: { rule: ScannerRule }) {
  const ok = rule.passed
  return (
    <div style={{ display: 'flex', alignItems: 'flex-start', gap: 6, padding: '4px 8px', borderRadius: 5, background: ok ? 'rgba(34,197,94,0.05)' : 'rgba(239,68,68,0.05)', border: `1px solid ${ok ? G : R}18`, marginBottom: 3 }}>
      <span style={{ fontSize: 9, flexShrink: 0, marginTop: 1 }}>{ok ? '✓' : '✗'}</span>
      <div style={{ flex: 1 }}>
        <span style={{ fontSize: 9, fontWeight: 700, color: ok ? G : R }}>{rule.name}</span>
        {rule.value && <div style={{ fontSize: 8, color: Sl, fontFamily: M, marginTop: 1, wordBreak: 'break-all' }}>{rule.value}</div>}
      </div>
    </div>
  )
}

// ── Main component ───────────────────────────────────────────────────

export function TradeStoryEliteView({ tradeId }: { tradeId: string }) {
  const [story, setStory] = useState<EliteStory | null>(null)
  const [loading, setLoading] = useState(true)
  const [error, setError] = useState<string | null>(null)
  const [showRaw, setShowRaw] = useState(false)

  const fetchStory = useCallback(async () => {
    if (!tradeId) return
    setLoading(true); setError(null)
    try {
      const res = await fetch(`/api/trades/${encodeURIComponent(tradeId)}/story-elite`)
      if (!res.ok) throw new Error(`HTTP ${res.status}`)
      setStory(await res.json())
    } catch (e) { setError(e instanceof Error ? e.message : 'Failed') }
    finally { setLoading(false) }
  }, [tradeId])

  useEffect(() => { fetchStory() }, [fetchStory])

  if (loading) return <div style={{ color: D, padding: 20, fontSize: 11 }}>Loading elite dissection...</div>
  if (error) return <div style={{ color: R, padding: 20, fontSize: 11 }}>Error: {error}</div>
  if (!story) return null

  const { header: h, scanner_signal: ss, strategy_evaluation: se, hunter_confirmation: hc, option_gateway: gw, option_selection: os, pre_trade_calculations: sz, order_execution: oe, position_monitoring: mon, exit: ex, post_trade_analytics: pt } = story
  const win = (h.realized_pnl || 0) >= 0
  const pC = win ? G : R
  const dC = h.direction.toLowerCase().includes('bull') || h.direction.toLowerCase() === 'call' ? G : R

  return (
    <div style={{ background: Bg, borderRadius: 12, padding: '16px 14px', border: '1px solid rgba(148,163,184,0.08)' }}>

      {/* ══════════ HERO HEADER ══════════ */}
      <div style={{ display: 'grid', gridTemplateColumns: '1fr auto', gap: 12, padding: '14px 16px', borderRadius: 10, background: `linear-gradient(135deg, ${pC}08 0%, ${Bg} 60%)`, border: `1px solid ${pC}22`, marginBottom: 14 }}>
        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 16, alignItems: 'center' }}>
          <div>
            <div style={{ fontSize: 8, color: D, fontWeight: 700 }}>TRADE</div>
            <div style={{ fontSize: 26, fontWeight: 900, color: Au, fontFamily: M, lineHeight: 1 }}>#{h.session_trade_num || '—'}</div>
          </div>
          <div style={{ width: 1, height: 36, background: `${Au}22` }} />
          <div>
            <div style={{ fontSize: 8, color: D, fontWeight: 700 }}>DIRECTION</div>
            <div style={{ fontSize: 14, fontWeight: 900, color: dC }}>{h.direction.toUpperCase()}</div>
            <div style={{ fontSize: 9, color: Sl }}>{h.underlying_symbol}</div>
          </div>
          <div>
            <div style={{ fontSize: 8, color: D, fontWeight: 700 }}>ENTRY → EXIT</div>
            <div style={{ fontSize: 12, fontWeight: 800, color: '#e2e8f0', fontFamily: M }}>${h.entry_price ?? '—'} → ${h.exit_price ?? '—'}</div>
          </div>
          <div>
            <div style={{ fontSize: 8, color: D, fontWeight: 700 }}>REALIZED P&L</div>
            <div style={{ fontSize: 18, fontWeight: 900, color: pC, fontFamily: M }}>{pnlStr(h.realized_pnl)}</div>
            <div style={{ fontSize: 10, color: pC, fontFamily: M }}>{h.realized_pnl_pct != null ? `${h.realized_pnl_pct.toFixed(1)}%` : ''}</div>
          </div>
          <div>
            <div style={{ fontSize: 8, color: D, fontWeight: 700 }}>HOLD</div>
            <div style={{ fontSize: 12, fontWeight: 800, color: '#e2e8f0', fontFamily: M }}>{h.hold_display || '—'}</div>
          </div>
          <div>
            <div style={{ fontSize: 8, color: D, fontWeight: 700 }}>CLOSE</div>
            <div style={{ fontSize: 10, fontWeight: 700, color: pC }}>{h.close_reason_label}</div>
          </div>
        </div>
        <div style={{ display: 'flex', flexDirection: 'column', alignItems: 'center', justifyContent: 'center' }}>
          <div style={{ padding: '6px 14px', borderRadius: 6, background: `${pC}15`, border: `1px solid ${pC}44`, fontSize: 13, fontWeight: 900, color: pC, letterSpacing: '1px' }}>{h.outcome}</div>
          <div style={{ fontSize: 8, color: D, marginTop: 4 }}>{h.strategy_name}</div>
          <div style={{ fontSize: 8, color: D }}>{h.wealth_model || ''} · {h.broker.toUpperCase()}</div>
        </div>
      </div>

      {/* ══════════ PIPELINE STAGES ══════════ */}

      {/* Stage 1: Scanner Signal */}
      <Stage num={1} icon="📡" title="Scanner Signal" time={formatET(ss.signal_timestamp)} accent={G}>
        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 12, marginBottom: 8 }}>
          <Pip label="Scanner" value={ss.scanner_name} />
          <Pip label="Direction" value={ss.direction} color={dC} />
          <Pip label="Target" value={ss.target_pct != null ? `${ss.target_pct}%` : null} color={G} />
          <Pip label="Stop" value={ss.stop_pct != null ? `${ss.stop_pct}%` : null} color={R} />
          <Pip label="R:R" value={ss.rr_ratio != null ? `${ss.rr_ratio}:1` : null} color={Au} big />
          {ss.signal_log?.vix_level != null && <Pip label="VIX" value={ss.signal_log.vix_level.toFixed(1)} />}
          {ss.signal_log?.spx_price != null && <Pip label="SPX" value={`$${ss.signal_log.spx_price.toFixed(2)}`} />}
        </div>
        <div style={{ fontSize: 8, color: D, fontWeight: 700, marginBottom: 4 }}>RULES {ss.rules_passed}/{ss.rules_total}</div>
        <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fill, minmax(280px, 1fr))', gap: 2 }}>
          {ss.rules.map((r, i) => <RuleChip key={i} rule={r} />)}
        </div>
      </Stage>

      {/* Stage 2: Strategy */}
      <Stage num={2} icon="✅" title="Strategy Pass" time={formatET(se.timestamp)} elapsed={formatMs(se.elapsed_from_signal_ms)}>
        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 12, alignItems: 'center' }}>
          <Pip label="Strategy" value={se.strategy_name} />
          <Pip label="Decision" value={se.decision} color={se.decision === 'PASS' ? G : se.decision === 'MANUAL' ? Au : R} big />
          {se.decision !== 'MANUAL' && <Pip label="Latency" value={formatMs(se.elapsed_from_signal_ms)} />}
          {se.criteria_met.length > 0 && <Pip label="Gates OK" value={se.criteria_met.length.toString()} color={G} />}
          {se.criteria_failed.length > 0 && <Pip label="Gates Failed" value={se.criteria_failed.join(', ')} color={R} />}
        </div>
      </Stage>

      {/* Stage 3: Strategy Confirmed (formerly Hunter — instant pass after HunterLoop retirement) */}
      {hc.result !== 'MANUAL_BYPASS' && hc.result !== 'NO_DATA' && (
        <Stage num={3} icon="✅" title="Strategy Confirmed" time={formatET(hc.timestamp)} elapsed={formatMs(hc.elapsed_from_strategy_ms)}>
          <div style={{ display: 'flex', flexWrap: 'wrap', gap: 12, alignItems: 'center' }}>
            <Pip label="Result" value="CONFIRMED" color={G} big />
            {hc.engine && hc.engine !== 'strategy_confirmed' && <Pip label="Engine" value={hc.engine} />}
            {(hc.gates_met?.length ?? 0) > 0 && <Pip label="Gates OK" value={String(hc.gates_met!.length)} color={G} />}
            {(hc.gates_failed?.length ?? 0) > 0 && <Pip label="Gates Failed" value={hc.gates_failed!.join(', ')} color={R} />}
          </div>
          {(hc.gates_met?.length ?? 0) > 0 && (
            <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4, marginTop: 6 }}>
              {hc.gates_met!.map((g, i) => (
                <span key={i} style={{ fontSize: 8, color: G, background: `${G}11`, border: `1px solid ${G}33`, borderRadius: 4, padding: '2px 6px' }}>✓ {g}</span>
              ))}
            </div>
          )}
        </Stage>
      )}

      {/* Stage 3b / 4: Option Gateway — Chart Confirmation */}
      {(() => {
        if (!gw || gw.outcome === 'NOT_RUN') return null
        const gwColor = gw.outcome === 'GO' ? G : gw.outcome === 'NO_GO' ? R : gw.outcome === 'INSUFFICIENT_DATA' ? Au : '#94a3b8'
        const CHECKS = [
          { key: 'check_sma18',       label: 'Price > SMA 18',     icon: '📊' },
          { key: 'check_ema_8_vs_21', label: 'EMA 8 > EMA 21',     icon: '📈' },
          { key: 'check_moxy_mom',    label: 'Moxy MOM = BULL',     icon: '🟢' },
          { key: 'check_ha',          label: 'HA bar bullish',      icon: '🕯' },
        ] as const
        return (
          <Stage num={hc.result !== 'MANUAL_BYPASS' && hc.result !== 'NO_DATA' ? 4 : 3} icon="🎯" title="Veera Option Gate" time={formatET(gw.timestamp)} elapsed={formatMs(gw.elapsed_from_strategy_ms)} accent={gwColor}>
            <div style={{ display: 'flex', flexWrap: 'wrap', gap: 12, alignItems: 'center', marginBottom: 8 }}>
              <Pip label="Outcome" value={gw.outcome} color={gwColor} big />
              {gw.bar_count != null && <Pip label="Bars" value={`${gw.bar_count} / 18`} color={gw.bar_count >= 18 ? G : Au} />}
              {gw.ema8 != null && <Pip label="EMA 8" value={gw.ema8.toFixed(4)} />}
              {gw.ema21 != null && <Pip label="EMA 21" value={gw.ema21.toFixed(4)} />}
              {gw.ha_direction && <Pip label="HA" value={gw.ha_direction} color={gw.ha_direction === 'BULLISH' ? G : R} />}
              {gw.sma18_value != null && <Pip label="SMA 18" value={gw.sma18_value.toFixed(4)} />}
            </div>
            <div style={{ display: 'grid', gridTemplateColumns: 'repeat(4,1fr)', gap: 6 }}>
              {CHECKS.map(c => {
                const val = (gw as any)[c.key] as string | null
                const passed = val === 'PASS' || (gw.outcome === 'GO')
                const failed = val === 'FAIL' || (gw.outcome === 'NO_GO' && gw.failed_checks.some(fc => fc.includes(c.key.replace('check_', ''))))
                const color = passed && !failed ? G : failed ? R : '#64748b'
                return (
                  <div key={c.key} style={{ background: `${color}11`, border: `1px solid ${color}33`, borderRadius: 6, padding: '6px 8px', textAlign: 'center' }}>
                    <div style={{ fontSize: 14 }}>{c.icon}</div>
                    <div style={{ fontSize: 8, fontWeight: 700, color, marginTop: 3, letterSpacing: '0.3px' }}>
                      {failed ? '✗ FAIL' : passed ? '✓ PASS' : '—'}
                    </div>
                    <div style={{ fontSize: 8, color: '#64748b', marginTop: 2 }}>{c.label}</div>
                  </div>
                )
              })}
            </div>
            {gw.outcome === 'NO_GO' && gw.failed_checks.length > 0 && (
              <div style={{ marginTop: 8, padding: '6px 10px', background: 'rgba(239,68,68,0.06)', border: '1px solid rgba(239,68,68,0.20)', borderRadius: 6 }}>
                <span style={{ fontSize: 9, fontWeight: 800, color: R }}>FAILED: </span>
                <span style={{ fontSize: 9, color: '#fca5a5' }}>{gw.failed_checks.map(c => c.replace(/_/g, ' ')).join(' · ')}</span>
              </div>
            )}
            {gw.outcome === 'INSUFFICIENT_DATA' && gw.reason && (
              <div style={{ marginTop: 8, padding: '6px 10px', background: 'rgba(251,191,36,0.06)', border: '1px solid rgba(251,191,36,0.20)', borderRadius: 6 }}>
                <span style={{ fontSize: 9, color: Au }}>{gw.reason} · Proceeding (insufficient_action=BYPASS)</span>
              </div>
            )}
          </Stage>
        )
      })()}

      {/* Stage 4/5: Option Selection */}
      <Stage num={gw && gw.outcome !== 'NOT_RUN' ? (hc.result !== 'MANUAL_BYPASS' && hc.result !== 'NO_DATA' ? 5 : 4) : 4} icon="🎯" title="Option Selection" time={formatET(os.timestamp)} elapsed={formatMs(os.elapsed_from_hunter_ms)}>
        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 12, marginBottom: 6 }}>
          <Pip label="Contract" value={os.contract_symbol} />
          <Pip label="Strike" value={os.strike != null ? `$${os.strike}` : null} big />
          <Pip label="Right" value={os.right?.toUpperCase()} color={os.right?.toLowerCase() === 'call' ? G : R} />
          <Pip label="Method" value={os.selection_method} />
        </div>
        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 12 }}>
          <Pip label="Δ Target" value={os.delta_target?.toFixed(4)} />
          <Pip label="Δ Actual" value={os.delta_actual?.toFixed(4)} />
          <Pip label="Δ Error" value={os.delta_error?.toFixed(4)} color={os.delta_error != null && os.delta_error > 0.05 ? R : G} />
          <Pip label="Bid" value={os.pricing.bid != null ? `$${os.pricing.bid}` : null} />
          <Pip label="Ask" value={os.pricing.ask != null ? `$${os.pricing.ask}` : null} />
          <Pip label="Spread" value={os.pricing.bid != null && os.pricing.ask != null ? `$${(os.pricing.ask - os.pricing.bid).toFixed(2)}` : null} />
          {os.greeks.iv != null && <Pip label="IV" value={`${(os.greeks.iv * 100).toFixed(1)}%`} />}
        </div>
      </Stage>

      {/* Stage 5: Sizing */}
      <Stage num={5} icon="💰" title="Position Sizing" time={formatET(sz.timestamp)}>
        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 12 }}>
          <Pip label="Model" value={sz.wealth_model} color={Au} />
          <Pip label="Stage" value={sz.wealth_stage} />
          <Pip label="Available" value={sz.available_capital != null ? `$${sz.available_capital.toLocaleString()}` : null} big />
          <Pip label="Allocated" value={sz.capital_allocated != null ? `$${sz.capital_allocated.toLocaleString()}` : null} />
          <Pip label="Contracts" value={sz.contracts} big />
          <Pip label="Entry $" value={sz.entry_price_used != null ? `$${sz.entry_price_used}` : null} />
          <Pip label="Position" value={sz.position_value != null ? `$${sz.position_value.toLocaleString()}` : null} color={Au} big />
          <Pip label="Target" value={sz.target_pct != null ? `${sz.target_pct}%` : null} color={G} />
          <Pip label="Stop" value={sz.stop_loss_pct != null ? `${sz.stop_loss_pct}%` : null} color={R} />
        </div>
      </Stage>

      {/* Stage 6: Order Execution */}
      <Stage num={6} icon="⚡" title="Order Fill" time={formatET(oe.filled_timestamp)} accent={G}>
        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 12 }}>
          <Pip label="Order #" value={oe.order_id} />
          <Pip label="Limit $" value={oe.submitted_price != null ? `$${oe.submitted_price}` : null} />
          <Pip label="Fill $" value={oe.fill_price != null ? `$${oe.fill_price}` : null} big />
          <Pip label="Slippage" value={oe.slippage != null ? `$${oe.slippage.toFixed(4)}` : null} color={oe.slippage != null && oe.slippage > 0 ? R : G} />
          <Pip label="Qty" value={oe.quantity_filled || oe.quantity_requested} />
          <Pip label="Fill Latency" value={formatMs(oe.fill_latency_ms)} color={oe.fill_latency_ms != null && oe.fill_latency_ms > 2000 ? R : G} />
          <Pip label="Signal→Fill" value={formatMs(oe.signal_to_fill_ms)} color={Au} big />
          <Pip label="Broker" value={oe.broker?.toUpperCase()} />
          {oe.commission != null && <Pip label="Commission" value={`$${oe.commission.toFixed(2)}`} />}
        </div>
      </Stage>

      {/* Stage 7: Monitoring (MFE/MAE) */}
      <Stage num={7} icon="📊" title="Position Monitoring" accent={Sl}>
        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 16 }}>
          {mon.mfe ? (
            <div style={{ padding: '6px 10px', borderRadius: 6, background: `${G}08`, border: `1px solid ${G}18` }}>
              <div style={{ fontSize: 8, color: G, fontWeight: 800, marginBottom: 3 }}>MFE (Peak)</div>
              <div style={{ display: 'flex', gap: 10 }}>
                <Pip label="Price" value={mon.mfe.price != null ? `$${mon.mfe.price}` : '—'} color={G} />
                <Pip label="%" value={mon.mfe.pct != null ? `+${mon.mfe.pct.toFixed(1)}%` : '—'} color={G} big />
              </div>
            </div>
          ) : null}
          {mon.mae ? (
            <div style={{ padding: '6px 10px', borderRadius: 6, background: `${R}08`, border: `1px solid ${R}18` }}>
              <div style={{ fontSize: 8, color: R, fontWeight: 800, marginBottom: 3 }}>MAE (Trough)</div>
              <div style={{ display: 'flex', gap: 10 }}>
                <Pip label="Price" value={mon.mae.price != null ? `$${mon.mae.price}` : '—'} color={R} />
                <Pip label="%" value={mon.mae.pct != null ? `-${mon.mae.pct.toFixed(1)}%` : '—'} color={R} big />
              </div>
            </div>
          ) : null}
          {!mon.mfe && !mon.mae && <div style={{ fontSize: 9, color: D }}>No MFE/MAE recorded</div>}
          <div style={{ display: 'flex', gap: 10, alignItems: 'flex-end' }}>
            <Pip label="Target $" value={mon.target_price != null ? `$${mon.target_price}` : null} color={G} />
            <Pip label="Stop $" value={mon.stop_price != null ? `$${mon.stop_price}` : null} color={R} />
          </div>
        </div>
      </Stage>

      {/* Stage 8: Exit */}
      <Stage num={8} icon="🏁" title="Exit" time={formatET(ex.sell_filled_timestamp)} accent={pC}>
        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 12, alignItems: 'center' }}>
          <Pip label="Reason" value={ex.close_reason_label} color={pC} big />
          <Pip label="Entry" value={ex.entry_price != null ? `$${ex.entry_price}` : null} />
          <Pip label="Exit" value={ex.exit_price != null ? `$${ex.exit_price}` : null} />
          <Pip label="P&L" value={pnlStr(ex.realized_pnl)} color={pC} big />
          <Pip label="P&L %" value={ex.realized_pnl_pct != null ? `${ex.realized_pnl_pct.toFixed(1)}%` : null} color={pC} />
          <Pip label="Sell Latency" value={formatMs(ex.sell_fill_latency_ms)} />
          {ex.vs_target_pct != null && <Pip label="vs Target" value={`${ex.vs_target_pct.toFixed(0)}% achieved`} color={Au} />}
          {ex.left_on_table_pct != null && ex.left_on_table_pct > 0 && <Pip label="Left on Table" value={`${ex.left_on_table_pct.toFixed(1)}%`} color={D} />}
          {ex.commission != null && <Pip label="Commission" value={`$${ex.commission.toFixed(2)}`} />}
        </div>
      </Stage>

      {/* Stage 9: Post-Trade Analytics */}
      <Stage num={9} icon="🧠" title="Post-Trade Analysis" accent={Au}>
        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 12, marginBottom: pt.strategy_stats ? 8 : 0 }}>
          <Pip label="Classification" value={pt.classification} color={pt.classification === 'Clean Win' ? G : pt.classification.includes('Loss') || pt.classification.includes('Stop') ? R : Sl} big />
          {pt.entry_quality_grade && <Pip label="Entry Grade" value={pt.entry_quality_grade} color={Au} big />}
          {pt.confirmation_grade && <Pip label="Confirm" value={pt.confirmation_grade} />}
          {pt.execution_grade && <Pip label="Execution" value={pt.execution_grade} />}
        </div>
        {pt.strategy_stats && (
          <div style={{ display: 'flex', flexWrap: 'wrap', gap: 12, padding: '6px 8px', borderRadius: 5, background: `${Au}06`, border: `1px solid ${Au}12` }}>
            <Pip label={`${pt.strategy_stats.total_trades} trades`} value={`${pt.strategy_stats.win_rate}% WR`} />
            <Pip label="Expectancy" value={`$${pt.strategy_stats.expectancy}`} />
            {pt.strategy_stats.avg_win != null && <Pip label="Avg Win" value={`$${pt.strategy_stats.avg_win}`} color={G} />}
            {pt.strategy_stats.avg_loss != null && <Pip label="Avg Loss" value={`$${pt.strategy_stats.avg_loss}`} color={R} />}
            {pt.this_trade_vs_avg.assessment && (
              <Pip label="vs Avg" value={pt.this_trade_vs_avg.assessment.toUpperCase()} color={pt.this_trade_vs_avg.assessment === 'better' ? G : pt.this_trade_vs_avg.assessment === 'worse' ? R : Sl} big />
            )}
          </div>
        )}
        {pt.issues.length > 0 && (
          <div style={{ marginTop: 6 }}>
            {pt.issues.map((iss, i) => (
              <div key={i} style={{ fontSize: 9, color: R, padding: '3px 6px', background: `${R}08`, borderRadius: 3, marginBottom: 2 }}>⚠ {iss.message}</div>
            ))}
          </div>
        )}
      </Stage>

      {/* Raw Data Toggle */}
      <div style={{ marginLeft: 40, marginTop: 4 }}>
        <button type="button" onClick={() => setShowRaw(!showRaw)} style={{ background: 'none', border: `1px solid ${D}44`, borderRadius: 5, padding: '4px 10px', color: D, fontSize: 9, fontWeight: 700, cursor: 'pointer' }}>
          {showRaw ? '▼ Hide Raw Data' : '▶ Raw Data & Evidence'}
        </button>
        {showRaw && (
          <div style={{ marginTop: 8 }}>
            <div style={{ display: 'flex', gap: 4, flexWrap: 'wrap', marginBottom: 8 }}>
              {Object.entries(story.data_completeness).map(([k, v]) => (
                <span key={k} style={{ fontSize: 8, fontWeight: 700, padding: '1px 6px', borderRadius: 3, color: v ? G : D, background: v ? `${G}0a` : 'transparent', border: `1px solid ${v ? G : D}22` }}>
                  {v ? '✓' : '○'} {k.replace(/_/g, ' ')}
                </span>
              ))}
            </div>
            <pre style={{ fontSize: 8, color: Sl, fontFamily: M, background: '#020510', padding: 10, borderRadius: 6, overflow: 'auto', maxHeight: 300, whiteSpace: 'pre-wrap', border: '1px solid #1e293b' }}>
              {JSON.stringify(story.raw_data, null, 2)}
            </pre>
          </div>
        )}
      </div>

    </div>
  )
}
