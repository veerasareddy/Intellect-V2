/**
 * ReviewPage — operator review and analytics.
 *
 * Operator summary, date range filter, strategy performance table,
 * conversion funnel, blocker analysis, per-trade learning.
 * Sparse data: "Insufficient sample (< 5 trades)" when below threshold.
 * Infinity profit factor: "∞ (no losses)".
 *
 * Validates: Requirements 10.1–10.7
 */

import { useEffect, useState, useCallback } from 'react'
import { TradeRefBadge } from '../components/TradeRefBadge'
import { EmptyState } from '../components/common/EmptyState'
import { AppPageHeader } from '../components/layout/AppPageHeader'
import { AccountGrowthChart } from '../components/common/AccountGrowthChart'
import { AiPostmortemModal } from '../components/trading/AiPostmortemModal'
import { DailySystemReport } from '../components/DailySystemReport'
import { ExcursionPanel } from '../components/analytics/ExcursionPanel'
import { brokerBadge } from '../utils/brokerBadge'
import { useActivePageEffect } from '../hooks/usePageActive'

type RangeKey = 'today' | '7d' | '30d' | 'all'

interface OperatorSummary {
  top_positive_pattern: string | null
  top_negative_pattern: string | null
  top_blocker: string | null
  sufficient_sample: boolean
  closed_trade_count: number
  range: string
}

interface StrategyPerf {
  strategy_name: string
  closed_trades: number
  wins: number
  losses: number
  win_rate: number
  avg_pnl: number
  avg_winner: number
  avg_loser: number
  profit_factor: number | null
  total_realized_pnl: number
  sufficient_sample: boolean
}

interface Funnel {
  signals: number
  passes: number
  confirmations: number
  submitted: number
  filled: number
  profitable: number
}

interface Blocker {
  reason: string
  count: number
  percentage: number
  display: string
}

interface TradeLearning {
  trade_id?: string | null
  session_trade_num?: number | null
  strategy_name?: string | null
  direction?: string | null
  underlying_symbol?: string | null
  contract?: string | null
  contracts?: number | null
  entry_price?: number | null
  exit_price?: number | null
  realized_pnl?: number | null
  realized_pnl_pct?: number | null
  target_pct?: number | null
  close_reason?: string | null
  exit_type?: string | null
  hold_seconds?: number | null
  entry_time?: string | null
  environment?: string | null
  // P&L attribution fields (GAP 9)
  vix_at_entry?: number | null
  hour_et?: number | null
  hunter_delay_bars?: number | null
  regime_at_entry?: string | null
  pattern_addon?: number | null
  broker?: string | null
  // The broker filter reads this as a fallback (line ~1240) but it was never
  // declared, so `tsc` failed on it and `npm run build` (tsc && vite build)
  // could not complete. Declared rather than deleted because the API may carry
  // either spelling depending on the projection.
  execution_broker?: string | null
}

interface StrategyHourRow {
  strategy_name: string
  entry_hour: number
  label: string
  is_rth?: boolean
  closed_trades: number
  wins: number
  losses: number
  realized_pnl: number
  expectancy: number
  win_rate: number
}

interface HoldExtremeRow {
  trade_id: string
  session_trade_num: number | null
  strategy_name: string
  hold_seconds: number
  hold_display: string
  realized_pnl: number
  direction: string
  entry_time: string | null
}

interface HoldExtremes {
  shortest: HoldExtremeRow[]
  longest: HoldExtremeRow[]
}

interface AccountSnapshot {
  net_liq?: number
  cash?: number
  buying_power?: number
  wealth_model?: string
  wealth_week?: number
  wealth_phase?: string
  wealth_seed?: number
  withdrawn?: number
  goal_capital?: number
  goal_pct?: number
  source?: string
}

interface WealthContext {
  seed?: number | null
  net_liq?: number | null
  week?: number | null
  phase?: string | null
  trade_start?: number | null
  week_target?: number | null
  t1?: number | null
  t2?: number | null
  t3?: number | null
  goal_capital?: number | null
  goal_pct?: number | null
  withdrawn?: number | null
  realized_total?: number | null
  week_realized?: number | null
  capital_efficiency?: number | null
  drawdown_from_peak?: number | null
  equity_peak?: number | null
  week_progress_pct?: number | null
  reconcile_drift?: number | null
}

interface ReviewResponse {
  status: string
  generated_at: string
  data_source: string
  data: {
    operator_summary: OperatorSummary
    account?: AccountSnapshot
    wealth_context?: WealthContext
    strategy_performance: StrategyPerf[]
    strategy_hours: StrategyHourRow[]
    hold_extremes: HoldExtremes
    conversion_funnel: Funnel
    blocker_analysis: Blocker[]
    trade_learning: TradeLearning[]
    attribution_breakdown?: AttributionBreakdown
  }
}

interface AttributionBucket {
  bucket: string
  trades: number
  wins: number
  win_rate: number
  avg_pnl: number
  sufficient: boolean
}

interface AttributionBreakdown {
  by_vix: AttributionBucket[]
  by_hour: AttributionBucket[]
  by_regime: AttributionBucket[]
  has_data: boolean
  trades_with_attribution: number
}

function fmtPnl(val: number | null | undefined): string {
  if (val == null) return '—'
  const sign = val >= 0 ? '+' : ''
  return `${sign}$${val.toFixed(2)}`
}

function pnlColor(val: number | null | undefined): string {
  if (val == null) return '#a9b7d4'
  return val >= 0 ? '#22c55e' : '#ef4444'
}

function fmtProfitFactor(val: number | null): string {
  if (val === null) return '∞ (no losses)'
  return val.toFixed(2)
}

function fmtHold(seconds: number | null | undefined): string {
  // Mirror the canonical `format_hold` (backend/app/services/hold_time.py).
  // Always shows minutes-and-seconds for sub-hour durations.
  if (seconds == null || seconds < 0) return '—'
  const total = Math.round(seconds)
  const h = Math.floor(total / 3600)
  const m = Math.floor((total % 3600) / 60)
  const s = total % 60
  if (h > 0) return `${h}h ${m}m ${s}s`
  return `${m}m ${s}s`
}

function humanize(val?: string | null): string {
  if (!val) return '—'
  return val.replace(/_/g, ' ').replace(/\b\w/g, (c) => c.toUpperCase()).trim()
}

// ── Donut Chart ──

function DonutChart({ segments, size = 100, label }: {
  segments: Array<{ value: number; color: string; label: string }>
  size?: number
  label: string
}) {
  const total = segments.reduce((s, seg) => s + seg.value, 0)
  if (total === 0) return null
  const r = 36, cx = 50, cy = 50, stroke = 12
  const circumference = 2 * Math.PI * r
  let offset = 0

  return (
    <div style={{ textAlign: 'center' }}>
      <div style={{ color: '#64748b', fontSize: '0.65rem', fontWeight: 700, letterSpacing: '0.5px', marginBottom: 6 }}>{label}</div>
      <svg width={size} height={size} viewBox="0 0 100 100">
        <circle cx={cx} cy={cy} r={r} fill="none" stroke="#1e293b" strokeWidth={stroke} />
        {segments.filter(s => s.value > 0).map((seg, i) => {
          const pct = seg.value / total
          const dash = pct * circumference
          const gap = circumference - dash
          const currentOffset = offset
          offset += pct * circumference
          return (
            <circle
              key={i}
              cx={cx} cy={cy} r={r}
              fill="none"
              stroke={seg.color}
              strokeWidth={stroke}
              strokeDasharray={`${dash} ${gap}`}
              strokeDashoffset={-currentOffset}
              strokeLinecap="round"
              style={{ transform: 'rotate(-90deg)', transformOrigin: '50% 50%' }}
            />
          )
        })}
        <text x={cx} y={cy - 2} textAnchor="middle" fill="#edf3ff" fontSize="12" fontWeight="800" fontFamily="ui-monospace, monospace">{total}</text>
        <text x={cx} y={cy + 8} textAnchor="middle" fill="#64748b" fontSize="6" fontWeight="600">TRADES</text>
      </svg>
      <div style={{ display: 'flex', flexDirection: 'column', gap: 2, marginTop: 4 }}>
        {segments.filter(s => s.value > 0).map((seg, i) => (
          <div key={i} style={{ display: 'flex', alignItems: 'center', gap: 4, justifyContent: 'center', fontSize: '0.68rem' }}>
            <span style={{ width: 6, height: 6, borderRadius: '50%', background: seg.color, flexShrink: 0 }} />
            <span style={{ color: '#a9b7d4' }}>{seg.label}</span>
            <span style={{ color: seg.color, fontWeight: 700 }}>{seg.value}</span>
            <span style={{ color: '#475569' }}>({Math.round((seg.value / total) * 100)}%)</span>
          </div>
        ))}
      </div>
    </div>
  )
}

const RANGE_OPTIONS: { key: RangeKey; label: string }[] = [
  { key: 'today', label: 'Today' },
  { key: '7d', label: '7 Days' },
  { key: '30d', label: '30 Days' },
  { key: 'all', label: 'All Time' },
]

const RANGE_BTN_BASE: React.CSSProperties = {
  padding: '5px 14px', border: '1px solid #1e293b', borderRadius: 6,
  background: 'transparent', color: '#64748b', cursor: 'pointer', fontSize: '0.82rem', fontWeight: 600,
}
const RANGE_BTN_ACTIVE: React.CSSProperties = {
  ...RANGE_BTN_BASE, background: 'rgba(201,168,76,0.12)', color: '#c9a84c', borderColor: '#c9a84c44',
}

function FunnelStage({ label, count, max, prevCount, icon, color }: {
  label: string; count: number; max: number; prevCount?: number; icon: string; color: string
}) {
  const pct = max > 0 ? (count / max) * 100 : 0
  const convRate = prevCount && prevCount > 0 ? Math.round((count / prevCount) * 100) : null
  const dropoff = prevCount ? prevCount - count : 0

  return (
    <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 4 }}>
      <span style={{ width: 14, textAlign: 'center', fontSize: '0.8rem' }}>{icon}</span>
      <span style={{ width: 85, color: '#a9b7d4', fontSize: '0.78rem', fontWeight: 600 }}>{label}</span>
      <div style={{ flex: 1, height: 22, background: '#1e293b', borderRadius: 6, overflow: 'hidden', position: 'relative' }}>
        <div style={{
          width: `${pct}%`, height: '100%',
          background: `linear-gradient(90deg, ${color}cc, ${color}88)`,
          borderRadius: 6, transition: 'width 0.3s',
          display: 'flex', alignItems: 'center', paddingLeft: 8,
        }}>
          {pct > 15 && <span style={{ color: '#fff', fontSize: '0.68rem', fontWeight: 700 }}>{count}</span>}
        </div>
        {pct <= 15 && <span style={{ position: 'absolute', left: 8, top: 4, color: '#edf3ff', fontSize: '0.68rem', fontWeight: 700 }}>{count}</span>}
      </div>
      <span style={{ width: 50, color: '#edf3ff', fontSize: '0.78rem', fontWeight: 700, textAlign: 'right' }}>
        {convRate != null ? `${convRate}%` : ''}
      </span>
      {dropoff > 0 && (
        <span style={{ width: 55, color: '#ef4444', fontSize: '0.7rem', textAlign: 'right' }}>
          -{dropoff}
        </span>
      )}
    </div>
  )
}

// ── Strategy Timing Intelligence ──

function wrColor(rate: number, trades: number): string {
  if (trades === 0) return '#0b1120'
  if (rate >= 80) return '#166534'
  if (rate >= 65) return '#15803d'
  if (rate >= 50) return '#1e6e3e'
  if (rate >= 40) return '#854d0e'
  if (rate >= 25) return '#9a3412'
  return '#991b1b'
}

interface TimingSlot { hour: number; label: string; row: StrategyHourRow }

function classifyStrategyHours(hourMap: Map<number, StrategyHourRow> | undefined) {
  const golden: TimingSlot[] = []
  const strong: TimingSlot[] = []
  const caution: TimingSlot[] = []
  const avoid: TimingSlot[] = []
  if (!hourMap) return { golden, strong, caution, avoid, bestWindow: '—' }

  for (const [hour, row] of hourMap.entries()) {
    if (row.closed_trades === 0) continue
    const slot: TimingSlot = { hour, label: row.label, row }
    if (row.win_rate >= 80 && row.closed_trades >= 2) golden.push(slot)
    else if (row.win_rate >= 65) strong.push(slot)
    else if (row.win_rate >= 40) caution.push(slot)
    else if (row.closed_trades >= 2) avoid.push(slot)
  }
  golden.sort((a, b) => b.row.closed_trades - a.row.closed_trades)
  avoid.sort((a, b) => a.row.win_rate - b.row.win_rate)

  const safeHours = [...golden, ...strong].map(s => s.hour).sort((a, b) => a - b)
  let bestWindow = '—'
  if (safeHours.length >= 2) {
    let bStart = safeHours[0], bLen = 1, cStart = safeHours[0], cLen = 1
    for (let i = 1; i < safeHours.length; i++) {
      if (safeHours[i] - safeHours[i - 1] <= 1) cLen++
      else { cStart = safeHours[i]; cLen = 1 }
      if (cLen > bLen) { bLen = cLen; bStart = cStart }
    }
    bestWindow = `${String(bStart).padStart(2, '0')}:00 – ${String(bStart + bLen).padStart(2, '0')}:00`
  } else if (safeHours.length === 1) {
    bestWindow = `${String(safeHours[0]).padStart(2, '0')}:00`
  }
  return { golden, strong, caution, avoid, bestWindow }
}

function TimingIntelSection({ strategyHours, strategies, holdExtremes }: { strategyHours: StrategyHourRow[]; strategies: StrategyPerf[]; holdExtremes: HoldExtremes | null }) {
  const [selected, setSelected] = useState('all')
  const [expanded, setExpanded] = useState(false)
  const strategyNames = Array.from(new Set(strategies.map(s => s.strategy_name).filter(Boolean)))

  const lookup = new Map<string, Map<number, StrategyHourRow>>()
  for (const row of strategyHours) {
    if (!lookup.has(row.strategy_name)) lookup.set(row.strategy_name, new Map())
    lookup.get(row.strategy_name)!.set(row.entry_hour, row)
  }

  const visible = selected === 'all' ? strategyNames : strategyNames.filter(s => s === selected)
  const activeHours = new Set<number>()
  for (const s of visible) {
    const m = lookup.get(s)
    if (m) for (const h of m.keys()) activeHours.add(h)
  }
  const hours = Array.from(activeHours).sort((a, b) => a - b)

  if (strategyHours.length === 0 && !holdExtremes) return null

  const hasHoldData = holdExtremes && (holdExtremes.shortest?.length > 0 || holdExtremes.longest?.length > 0)

  return (
    <div style={{ marginBottom: 12 }}>
      <div
        style={{ display: 'flex', alignItems: 'center', gap: 10, marginBottom: expanded ? 8 : 0, cursor: 'pointer', userSelect: 'none', padding: '6px 10px', borderRadius: 6, background: expanded ? 'transparent' : '#131b2e', border: expanded ? 'none' : '1px solid #1e293b' }}
        onClick={() => setExpanded(e => !e)}
      >
        <span style={{ color: expanded ? '#64748b' : '#a9b7d4', fontSize: '0.78rem', fontWeight: 600 }}>STRATEGY TIMING INTELLIGENCE</span>
        <span style={{ color: '#475569', fontSize: '0.62rem', fontWeight: 600, letterSpacing: '0.04em' }}>HOURS IN ET · 🟩 = RTH (9:30–16:00)</span>
        <span style={{ color: '#475569', fontSize: '0.65rem', marginLeft: 'auto', transition: 'transform 0.2s', transform: expanded ? 'rotate(180deg)' : 'rotate(0deg)' }}>▼</span>
        {!expanded && (
          <>
            <span style={{ fontSize: '0.62rem', color: '#c9a84c', background: '#c9a84c18', border: '1px solid #c9a84c33', borderRadius: 4, padding: '2px 6px', fontWeight: 600 }}>Click to expand</span>
            <select
              value={selected}
              onChange={e => { e.stopPropagation(); setSelected(e.target.value) }}
              onClick={e => e.stopPropagation()}
              style={{ background: '#0f172a', border: '1px solid #1e293b', borderRadius: 6, color: '#a9b7d4', fontSize: '0.78rem', padding: '3px 8px' }}
            >
              <option value="all">All strategies</option>
              {strategyNames.map(s => <option key={s} value={s}>{s}</option>)}
            </select>
          </>
        )}
      </div>

      {expanded && (
        <>
        <div style={{ display: 'flex', alignItems: 'center', gap: 10, marginBottom: 8 }}>
        <select
          value={selected}
          onChange={e => setSelected(e.target.value)}
          style={{ background: '#0f172a', border: '1px solid #1e293b', borderRadius: 6, color: '#a9b7d4', fontSize: '0.78rem', padding: '3px 8px' }}
        >
          <option value="all">All strategies</option>
          {strategyNames.map(s => <option key={s} value={s}>{s}</option>)}
        </select>
        </div>

      {/* Heatmap */}
      <div style={{
        background: 'linear-gradient(135deg, #131b2e 0%, #0f172a 100%)',
        border: '1px solid #1e293b', borderRadius: 10, padding: '12px 14px',
      }}>
        <div style={{
          display: 'grid',
          gridTemplateColumns: `120px repeat(${hours.length}, 1fr)`,
          gap: 3,
        }}>
          <div />
          {hours.map(h => {
            const isRth = h >= 9 && h < 16
            return (
              <div key={h} style={{ textAlign: 'center', fontSize: '0.62rem', fontWeight: 600, color: isRth ? '#cbd5e1' : '#64748b', padding: '3px 0' }}>
                {String(h).padStart(2, '0')}:00
              </div>
            )
          })}
          {visible.map(strat => {
            const hm = lookup.get(strat)
            return (
              <div key={strat} style={{ display: 'contents' }}>
                <div style={{ fontSize: '0.72rem', fontWeight: 600, color: '#e2e8f0', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', display: 'flex', alignItems: 'center' }} title={strat}>{strat}</div>
                {hours.map(h => {
                  const cell = hm?.get(h)
                  const wr = cell?.win_rate ?? 0
                  const trades = cell?.closed_trades ?? 0
                  return (
                    <div
                      key={h}
                      title={trades > 0 ? `${strat} @ ${h}:00 ET — ${wr}% win (${cell!.wins}W/${cell!.losses}L) · $${(cell!.realized_pnl ?? 0).toFixed(0)} P/L` : 'No trades'}
                      style={{
                        background: wrColor(wr, trades),
                        color: trades > 0 ? '#f8fafc' : '#334155',
                        borderRadius: 4, padding: '5px 2px', textAlign: 'center',
                        display: 'flex', flexDirection: 'column', alignItems: 'center', justifyContent: 'center',
                        minHeight: 36, border: '1px solid #1e293b', cursor: 'default',
                      }}
                    >
                      {trades > 0 ? (
                        <>
                          <span style={{ fontSize: '0.75rem', fontWeight: 800, lineHeight: 1.2 }}>{wr.toFixed(0)}%</span>
                          <span style={{ fontSize: '0.55rem', opacity: 0.7 }}>{trades}t</span>
                        </>
                      ) : (
                        <span style={{ fontSize: '0.65rem', opacity: 0.3 }}>—</span>
                      )}
                    </div>
                  )
                })}
              </div>
            )
          })}
        </div>

        {/* Legend */}
        <div style={{ display: 'flex', alignItems: 'center', gap: 10, marginTop: 10, paddingTop: 8, borderTop: '1px solid #1e293b' }}>
          <span style={{ fontSize: '0.62rem', color: '#64748b', fontWeight: 600 }}>WIN RATE:</span>
          {[
            { label: '80%+', color: '#166534' },
            { label: '65–79%', color: '#15803d' },
            { label: '50–64%', color: '#1e6e3e' },
            { label: '40–49%', color: '#854d0e' },
            { label: '25–39%', color: '#9a3412' },
            { label: '<25%', color: '#991b1b' },
          ].map(item => (
            <span key={item.label} style={{ display: 'flex', alignItems: 'center', gap: 3, fontSize: '0.62rem', color: '#94a3b8' }}>
              <span style={{ width: 8, height: 8, borderRadius: 2, background: item.color, border: '1px solid #1e293b' }} />
              {item.label}
            </span>
          ))}
        </div>

        {/* Per-strategy intelligence cards */}
        {visible.map(strat => {
          const hm = lookup.get(strat)
          const { golden, strong, caution, avoid, bestWindow } = classifyStrategyHours(hm)
          const totalTrades = [...(hm?.values() ?? [])].reduce((s, r) => s + r.closed_trades, 0)
          const totalPnl = [...(hm?.values() ?? [])].reduce((s, r) => s + r.realized_pnl, 0)
          if (totalTrades === 0) return null

          return (
            <div key={strat} style={{ marginTop: 10, background: '#0d1525', border: '1px solid #1e293b', borderRadius: 6, padding: '10px 12px' }}>
              <div style={{ display: 'flex', alignItems: 'baseline', gap: 10, marginBottom: 8, paddingBottom: 6, borderBottom: '1px solid #1e293b' }}>
                <span style={{ fontSize: '0.78rem', fontWeight: 700, color: '#e2e8f0' }}>{strat}</span>
                <span style={{ fontSize: '0.65rem', color: '#64748b' }}>{totalTrades} trades · {totalPnl >= 0 ? '+' : ''}{fmtPnl(totalPnl)} total P/L</span>
              </div>

              {golden.length > 0 && (
                <div style={{ display: 'flex', alignItems: 'flex-start', gap: 6, padding: '4px 0' }}>
                  <span style={{ fontSize: '0.72rem' }}>🎯</span>
                  <span style={{ width: 90, fontSize: '0.72rem', fontWeight: 700, color: '#22c55e' }}>Golden Hours</span>
                  <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4 }}>
                    {golden.map(b => (
                      <span key={b.hour} style={{ fontSize: '0.65rem', padding: '2px 6px', borderRadius: 3, background: '#16653422', border: '1px solid #22c55e44', color: '#4ade80' }}>
                        {b.label} — {b.row.win_rate.toFixed(0)}% ({b.row.wins}W/{b.row.losses}L) {b.row.realized_pnl >= 0 ? '+' : ''}{fmtPnl(b.row.realized_pnl)}
                      </span>
                    ))}
                  </div>
                </div>
              )}

              {strong.length > 0 && (
                <div style={{ display: 'flex', alignItems: 'flex-start', gap: 6, padding: '4px 0' }}>
                  <span style={{ fontSize: '0.72rem' }}>✅</span>
                  <span style={{ width: 90, fontSize: '0.72rem', fontWeight: 700, color: '#4ade80' }}>Strong Hours</span>
                  <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4 }}>
                    {strong.map(b => (
                      <span key={b.hour} style={{ fontSize: '0.65rem', padding: '2px 6px', borderRadius: 3, background: '#15803d18', border: '1px solid #4ade8033', color: '#86efac' }}>
                        {b.label} — {b.row.win_rate.toFixed(0)}% ({b.row.wins}W/{b.row.losses}L) {b.row.realized_pnl >= 0 ? '+' : ''}{fmtPnl(b.row.realized_pnl)}
                      </span>
                    ))}
                  </div>
                </div>
              )}

              {caution.length > 0 && (
                <div style={{ display: 'flex', alignItems: 'flex-start', gap: 6, padding: '4px 0' }}>
                  <span style={{ fontSize: '0.72rem' }}>⚠️</span>
                  <span style={{ width: 90, fontSize: '0.72rem', fontWeight: 700, color: '#eab308' }}>Caution</span>
                  <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4 }}>
                    {caution.map(b => (
                      <span key={b.hour} style={{ fontSize: '0.65rem', padding: '2px 6px', borderRadius: 3, background: '#854d0e18', border: '1px solid #eab30833', color: '#fde047' }}>
                        {b.label} — {b.row.win_rate.toFixed(0)}% ({b.row.wins}W/{b.row.losses}L) {b.row.realized_pnl >= 0 ? '+' : ''}{fmtPnl(b.row.realized_pnl)}
                      </span>
                    ))}
                  </div>
                </div>
              )}

              {avoid.length > 0 && (
                <div style={{ display: 'flex', alignItems: 'flex-start', gap: 6, padding: '4px 0' }}>
                  <span style={{ fontSize: '0.72rem' }}>🚫</span>
                  <span style={{ width: 90, fontSize: '0.72rem', fontWeight: 700, color: '#ef4444' }}>Avoid</span>
                  <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4 }}>
                    {avoid.map(b => (
                      <span key={b.hour} style={{ fontSize: '0.65rem', padding: '2px 6px', borderRadius: 3, background: '#991b1b18', border: '1px solid #ef444433', color: '#fca5a5' }}>
                        {b.label} — {b.row.win_rate.toFixed(0)}% ({b.row.wins}W/{b.row.losses}L) {b.row.realized_pnl >= 0 ? '+' : ''}{fmtPnl(b.row.realized_pnl)}
                      </span>
                    ))}
                  </div>
                </div>
              )}

              <div style={{ marginTop: 8, paddingTop: 6, borderTop: '1px solid #1e293b', fontSize: '0.72rem', display: 'flex', alignItems: 'baseline', gap: 6 }}>
                <span style={{ fontWeight: 700, color: '#c9a84c', fontSize: '0.65rem', letterSpacing: '0.3px' }}>BEST WINDOW:</span>
                <span style={{ fontWeight: 800, color: '#22c55e', fontSize: '0.78rem' }}>{bestWindow}</span>
                {golden.length > 0 && (
                  <span style={{ color: '#64748b', fontSize: '0.65rem' }}>
                    — safest entry at {golden[0].label} ({golden[0].row.win_rate.toFixed(0)}% over {golden[0].row.closed_trades} trades)
                  </span>
                )}
              </div>
            </div>
          )
        })}
      </div>

      {/* Hold Time Extremes */}
      {hasHoldData && (
        <div style={{
          display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 10, marginTop: 12,
        }}>
          {/* Shortest holds */}
          <div style={{ background: '#0d1525', border: '1px solid #1e293b', borderRadius: 6, padding: '10px 12px' }}>
            <div style={{ fontSize: '0.72rem', fontWeight: 700, color: '#22c55e', marginBottom: 8, display: 'flex', alignItems: 'center', gap: 6 }}>
              <span>⚡</span> Fastest Closes (Top 3)
            </div>
            {holdExtremes!.shortest.map((t, i) => (
              <div key={t.trade_id || i} style={{ display: 'flex', alignItems: 'center', gap: 8, padding: '4px 0', borderBottom: i < holdExtremes!.shortest.length - 1 ? '1px solid #1e293b33' : 'none' }}>
                <span style={{ fontSize: '0.82rem', fontWeight: 800, color: '#c9a84c', width: 18 }}>#{i + 1}</span>
                <span style={{ fontSize: '0.82rem', fontWeight: 800, color: '#22c55e', width: 60 }}>{t.hold_display}</span>
                <span style={{ fontSize: '0.72rem', color: '#e2e8f0', fontWeight: 600, flex: 1, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>{t.strategy_name}</span>
                <span style={{ fontSize: '0.72rem', color: pnlColor(t.realized_pnl), fontWeight: 700, fontFamily: 'ui-monospace, monospace' }}>{fmtPnl(t.realized_pnl)}</span>
                <span style={{ fontSize: '0.62rem', color: '#64748b' }}>
                  {t.entry_time ? new Date(t.entry_time).toLocaleString([], { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' }) : ''}
                </span>
              </div>
            ))}
          </div>

          {/* Longest holds */}
          <div style={{ background: '#0d1525', border: '1px solid #1e293b', borderRadius: 6, padding: '10px 12px' }}>
            <div style={{ fontSize: '0.72rem', fontWeight: 700, color: '#f59e0b', marginBottom: 8, display: 'flex', alignItems: 'center', gap: 6 }}>
              <span>🐢</span> Longest Holds (Top 3)
            </div>
            {holdExtremes!.longest.map((t, i) => (
              <div key={t.trade_id || i} style={{ display: 'flex', alignItems: 'center', gap: 8, padding: '4px 0', borderBottom: i < holdExtremes!.longest.length - 1 ? '1px solid #1e293b33' : 'none' }}>
                <span style={{ fontSize: '0.82rem', fontWeight: 800, color: '#c9a84c', width: 18 }}>#{i + 1}</span>
                <span style={{ fontSize: '0.82rem', fontWeight: 800, color: '#f59e0b', width: 60 }}>{t.hold_display}</span>
                <span style={{ fontSize: '0.72rem', color: '#e2e8f0', fontWeight: 600, flex: 1, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>{t.strategy_name}</span>
                <span style={{ fontSize: '0.72rem', color: pnlColor(t.realized_pnl), fontWeight: 700, fontFamily: 'ui-monospace, monospace' }}>{fmtPnl(t.realized_pnl)}</span>
                <span style={{ fontSize: '0.62rem', color: '#64748b' }}>
                  {t.entry_time ? new Date(t.entry_time).toLocaleString([], { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' }) : ''}
                </span>
              </div>
            ))}
          </div>
        </div>
      )}
        </>
      )}
    </div>
  )
}

// ─── Attribution Breakdown Panel ─────────────────────────────────────────────
const T_ATTR = {
  bgPanel: '#131a2b', border: '#1e293b', gold: '#c9a84c',
  green: '#4ade80', red: '#f87171', amber: '#f59e0b', cyan: '#22d3ee',
  muted: '#94a3b8', dim: '#64748b', txt: '#e2e8f0',
  font: "'SF Mono','Fira Code','Consolas',monospace",
}

function AttributionBucketRow({ b, isLast }: { b: AttributionBucket; isLast: boolean }) {
  const wr = b.win_rate ?? 0
  const color = wr >= 65 ? T_ATTR.green : wr >= 50 ? T_ATTR.amber : T_ATTR.red
  return (
    <div style={{
      display: 'grid', gridTemplateColumns: '1fr 50px 50px 60px 70px',
      gap: 8, padding: '6px 0',
      borderBottom: isLast ? 'none' : `1px solid ${T_ATTR.border}44`,
      alignItems: 'center',
    }}>
      <span style={{ fontSize: 11, color: T_ATTR.txt, fontFamily: T_ATTR.font }}>{b.bucket}</span>
      <span style={{ fontSize: 10, color: T_ATTR.dim, textAlign: 'right' }}>{b.trades}</span>
      <span style={{ fontSize: 10, color: T_ATTR.dim, textAlign: 'right' }}>{b.wins}W</span>
      <span style={{ fontSize: 11, fontWeight: 700, color, textAlign: 'right', fontFamily: T_ATTR.font }}>
        {b.sufficient ? `${wr.toFixed(0)}%` : `~${wr.toFixed(0)}%`}
      </span>
      <span style={{ fontSize: 10, color: (b.avg_pnl ?? 0) >= 0 ? T_ATTR.green : T_ATTR.red, textAlign: 'right' }}>
        {(b.avg_pnl ?? 0) >= 0 ? '+' : ''}${(b.avg_pnl ?? 0).toFixed(0)}
      </span>
    </div>
  )
}

function AttributionSection({ title, buckets, icon }: { title: string; buckets: AttributionBucket[]; icon: string }) {
  if (!buckets || buckets.length === 0) return null

  // Sort hour buckets chronologically (12am=0, 1am=1, ..., 11pm=23)
  const sorted = title.toLowerCase().includes('hour')
    ? [...buckets].sort((a, b) => {
        const toHour = (s: string) => {
          const m = s.match(/^(\d+)(am|pm)$/)
          if (!m) return 99
          let h = parseInt(m[1])
          const period = m[2]
          if (period === 'am') return h === 12 ? 0 : h
          return h === 12 ? 12 : h + 12
        }
        return toHour(a.bucket) - toHour(b.bucket)
      })
    : buckets
  return (
    <div style={{ marginBottom: 16 }}>
      <div style={{ fontSize: 10, fontWeight: 700, color: T_ATTR.gold, letterSpacing: '0.8px', marginBottom: 6 }}>
        {icon} {title.toUpperCase()}
      </div>
      <div style={{
        display: 'grid', gridTemplateColumns: '1fr 50px 50px 60px 70px',
        gap: 8, padding: '4px 0', borderBottom: `1px solid ${T_ATTR.border}`,
        marginBottom: 4,
      }}>
        {['Bucket', 'Trades', 'Wins', 'WR', 'Avg P&L'].map(h => (
          <span key={h} style={{ fontSize: 9, color: T_ATTR.dim, textAlign: h === 'Bucket' ? 'left' : 'right', fontWeight: 700 }}>{h}</span>
        ))}
      </div>
      {sorted.map((b, i) => <AttributionBucketRow key={b.bucket} b={b} isLast={i === sorted.length - 1} />)}
    </div>
  )
}

function AttributionBreakdownPanel({ breakdown }: { breakdown: AttributionBreakdown | undefined }) {
  if (!breakdown) {
    return (
      <div style={{ padding: '24px 16px', textAlign: 'center', color: T_ATTR.dim, fontSize: 11 }}>
        Attribution data will appear here after trades are recorded with the new system.
        <br />
        <span style={{ fontSize: 10, color: T_ATTR.dim, marginTop: 8, display: 'block' }}>
          Each new trade captures: VIX at entry, hour ET, market regime, pattern score addon.
        </span>
      </div>
    )
  }

  if (!breakdown.has_data) {
    return (
      <div style={{ padding: '24px 16px', textAlign: 'center', color: T_ATTR.dim, fontSize: 11 }}>
        No attribution data yet — {breakdown.trades_with_attribution} of your trades have attribution fields.
        <br />
        <span style={{ fontSize: 10, color: T_ATTR.dim, marginTop: 8, display: 'block' }}>
          New trades will automatically capture VIX, regime, and timing context.
        </span>
      </div>
    )
  }

  return (
    <div style={{ padding: '0 4px' }}>
      <div style={{ fontSize: 10, color: T_ATTR.dim, marginBottom: 12 }}>
        {breakdown.trades_with_attribution} trades with attribution data.
        Win rate and avg P&L by market context at entry.
        <span style={{ color: T_ATTR.amber }}> ~WR = fewer than 5 trades (noisy).</span>
      </div>
      <AttributionSection title="By VIX Level" buckets={breakdown.by_vix} icon="📊" />
      <AttributionSection title="By Hour ET" buckets={breakdown.by_hour} icon="🕐" />
      <AttributionSection title="By Market Regime" buckets={breakdown.by_regime} icon="🌊" />
    </div>
  )
}

// ── Wealth Context Panel ──────────────────────────────────────────────────────
// Elite-grade wealth-factored metrics. Single source of truth: lifecycle DB
// realized P&L + wealth_state plan. No broker data here — pure ledger truth.

function WealthContextPanel({ wc, trades }: { wc: WealthContext; trades: TradeLearning[] }) {
  const seed = wc.seed ?? 0
  const netLiq = wc.net_liq ?? seed
  const totalGain = netLiq - seed
  const capEff = wc.capital_efficiency ?? (seed > 0 ? (totalGain / seed) * 100 : 0)
  const weekRealized = wc.week_realized ?? 0
  const weekTarget = wc.week_target ?? 0
  const weekPct = wc.week_progress_pct ?? (weekTarget > 0 ? (weekRealized / weekTarget) * 100 : 0)
  const drawdown = wc.drawdown_from_peak ?? 0
  const goalPct = wc.goal_pct ?? 0
  const hasMilestones = wc.t1 != null || wc.t2 != null || wc.t3 != null

  // Milestone progress
  const milestones = [
    { label: 'T1', value: wc.t1, color: '#22c55e' },
    { label: 'T2', value: wc.t2, color: '#c9a84c' },
    { label: 'T3', value: wc.t3, color: '#a78bfa' },
  ].filter(m => m.value != null) as Array<{ label: string; value: number; color: string }>

  const hitMilestone = milestones.filter(m => netLiq >= m.value)
  const nextMilestone = milestones.find(m => netLiq < m.value)

  const phaseColor = (phase?: string | null) => {
    if (!phase) return '#64748b'
    const p = phase.toUpperCase()
    if (p.includes('GROWTH')) return '#22c55e'
    if (p.includes('HARVEST')) return '#c9a84c'
    if (p.includes('COMPOUND')) return '#a78bfa'
    return '#64748b'
  }

  return (
    <div style={{
      background: 'linear-gradient(135deg, #0d1525 0%, #0a1020 100%)',
      border: '1px solid #1e293b',
      borderRadius: 12,
      padding: '16px 18px',
      marginBottom: 16,
      position: 'relative',
      overflow: 'hidden',
    }}>
      {/* Gold accent bar */}
      <div style={{ position: 'absolute', top: 0, left: 0, right: 0, height: 2, background: 'linear-gradient(90deg, #c9a84c44, #c9a84c, #c9a84c44)' }} />

      {/* Header */}
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 14 }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
          <span style={{ fontSize: '0.72rem', fontWeight: 800, color: '#c9a84c', letterSpacing: '0.8px' }}>WEALTH JOURNEY</span>
          {wc.week != null && (
            <span style={{ fontSize: '0.65rem', color: '#64748b', background: '#1e293b', borderRadius: 4, padding: '2px 6px' }}>
              Week {wc.week}
            </span>
          )}
          {wc.phase && (
            <span style={{ fontSize: '0.65rem', fontWeight: 700, color: phaseColor(wc.phase), background: phaseColor(wc.phase) + '18', border: `1px solid ${phaseColor(wc.phase)}33`, borderRadius: 4, padding: '2px 6px' }}>
              {wc.phase}
            </span>
          )}
        </div>
        {/* Goal progress pill */}
        {goalPct > 0 && (
          <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
            <span style={{ fontSize: '0.65rem', color: '#64748b' }}>Goal</span>
            <div style={{ width: 80, height: 6, background: '#1e293b', borderRadius: 3, overflow: 'hidden' }}>
              <div style={{ width: `${Math.min(goalPct, 100)}%`, height: '100%', background: 'linear-gradient(90deg, #c9a84c, #e8c96a)', borderRadius: 3 }} />
            </div>
            <span style={{ fontSize: '0.72rem', fontWeight: 700, color: '#c9a84c' }}>{goalPct.toFixed(1)}%</span>
          </div>
        )}
      </div>

      {/* Main metrics grid */}
      <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(130px, 1fr))', gap: 10, marginBottom: 14 }}>
        {/* Capital */}
        <div style={{ background: '#131b2e', border: '1px solid #1e293b', borderRadius: 8, padding: '10px 12px' }}>
          <div style={{ color: '#64748b', fontSize: '0.62rem', fontWeight: 600, marginBottom: 3 }}>CURRENT CAPITAL</div>
          <div style={{ color: '#edf3ff', fontSize: '1.05rem', fontWeight: 800, fontFamily: 'ui-monospace, monospace' }}>
            ${Math.round(netLiq).toLocaleString()}
          </div>
          {seed > 0 && (
            <div style={{ color: totalGain >= 0 ? '#22c55e' : '#ef4444', fontSize: '0.68rem', fontWeight: 600, marginTop: 2 }}>
              {totalGain >= 0 ? '+' : ''}${Math.round(totalGain).toLocaleString()} from seed
            </div>
          )}
        </div>

        {/* Capital Efficiency (ROI on seed) */}
        <div style={{ background: '#131b2e', border: '1px solid #1e293b', borderRadius: 8, padding: '10px 12px' }}>
          <div style={{ color: '#64748b', fontSize: '0.62rem', fontWeight: 600, marginBottom: 3 }}>CAPITAL EFFICIENCY</div>
          <div style={{ color: capEff >= 0 ? '#22c55e' : '#ef4444', fontSize: '1.05rem', fontWeight: 800, fontFamily: 'ui-monospace, monospace' }}>
            {capEff >= 0 ? '+' : ''}{capEff.toFixed(1)}%
          </div>
          <div style={{ color: '#64748b', fontSize: '0.62rem', marginTop: 2 }}>ROI on ${Math.round(seed).toLocaleString()} seed</div>
        </div>

        {/* This week */}
        <div style={{ background: '#131b2e', border: '1px solid #1e293b', borderRadius: 8, padding: '10px 12px' }}>
          <div style={{ color: '#64748b', fontSize: '0.62rem', fontWeight: 600, marginBottom: 3 }}>THIS WEEK</div>
          <div style={{ color: weekRealized >= 0 ? '#22c55e' : '#ef4444', fontSize: '1.05rem', fontWeight: 800, fontFamily: 'ui-monospace, monospace' }}>
            {weekRealized >= 0 ? '+' : ''}${Math.round(weekRealized).toLocaleString()}
          </div>
          {weekTarget > 0 && (
            <div style={{ marginTop: 4 }}>
              <div style={{ display: 'flex', justifyContent: 'space-between', marginBottom: 2 }}>
                <span style={{ color: '#64748b', fontSize: '0.6rem' }}>vs target ${Math.round(weekTarget).toLocaleString()}</span>
                <span style={{ color: weekPct >= 100 ? '#22c55e' : '#c9a84c', fontSize: '0.6rem', fontWeight: 700 }}>{weekPct.toFixed(0)}%</span>
              </div>
              <div style={{ height: 4, background: '#1e293b', borderRadius: 2, overflow: 'hidden' }}>
                <div style={{ width: `${Math.min(weekPct, 100)}%`, height: '100%', background: weekPct >= 100 ? '#22c55e' : '#c9a84c', borderRadius: 2 }} />
              </div>
            </div>
          )}
        </div>

        {/* Drawdown */}
        <div style={{ background: '#131b2e', border: '1px solid #1e293b', borderRadius: 8, padding: '10px 12px' }}>
          <div style={{ color: '#64748b', fontSize: '0.62rem', fontWeight: 600, marginBottom: 3 }}>MAX DRAWDOWN</div>
          <div style={{ color: drawdown < 0 ? '#ef4444' : '#22c55e', fontSize: '1.05rem', fontWeight: 800, fontFamily: 'ui-monospace, monospace' }}>
            {drawdown < 0 ? '-' : ''}${Math.round(Math.abs(drawdown)).toLocaleString()}
          </div>
          {wc.equity_peak != null && wc.equity_peak > 0 && (
            <div style={{ color: '#64748b', fontSize: '0.62rem', marginTop: 2 }}>
              Peak ${Math.round(wc.equity_peak).toLocaleString()}
            </div>
          )}
        </div>

        {/* Withdrawn */}
        {(wc.withdrawn ?? 0) > 0 && (
          <div style={{ background: '#131b2e', border: '1px solid #1e293b', borderRadius: 8, padding: '10px 12px' }}>
            <div style={{ color: '#64748b', fontSize: '0.62rem', fontWeight: 600, marginBottom: 3 }}>WITHDRAWN</div>
            <div style={{ color: '#a78bfa', fontSize: '1.05rem', fontWeight: 800, fontFamily: 'ui-monospace, monospace' }}>
              ${Math.round(wc.withdrawn ?? 0).toLocaleString()}
            </div>
            <div style={{ color: '#64748b', fontSize: '0.62rem', marginTop: 2 }}>cumulative</div>
          </div>
        )}
      </div>

      {/* Milestone progress bar */}
      {hasMilestones && seed > 0 && (
        <div style={{ marginBottom: 10 }}>
          <div style={{ display: 'flex', justifyContent: 'space-between', marginBottom: 4 }}>
            <span style={{ color: '#64748b', fontSize: '0.62rem', fontWeight: 600 }}>WEEK MILESTONES</span>
            <span style={{ color: '#64748b', fontSize: '0.62rem' }}>
              {hitMilestone.length > 0 ? `✅ ${hitMilestone.map(m => m.label).join(', ')} hit` : 'None hit yet'}
              {nextMilestone ? ` · Next: ${nextMilestone.label} $${Math.round(nextMilestone.value).toLocaleString()}` : ''}
            </span>
          </div>
          <div style={{ position: 'relative', height: 8, background: '#1e293b', borderRadius: 4, overflow: 'visible' }}>
            {/* Progress fill */}
            {wc.t3 != null && wc.trade_start != null && (
              <div style={{
                position: 'absolute', left: 0, top: 0, height: '100%',
                width: `${Math.min(Math.max(((netLiq - (wc.trade_start ?? seed)) / ((wc.t3 ?? netLiq) - (wc.trade_start ?? seed))) * 100, 0), 100)}%`,
                background: 'linear-gradient(90deg, #22c55e, #c9a84c)',
                borderRadius: 4,
              }} />
            )}
            {/* Milestone tick marks */}
            {milestones.map(m => {
              const base = wc.trade_start ?? seed
              const top = wc.t3 ?? m.value
              const pct = top > base ? Math.min(((m.value - base) / (top - base)) * 100, 100) : 0
              return (
                <div key={m.label} style={{ position: 'absolute', left: `${pct}%`, top: -3, transform: 'translateX(-50%)' }}>
                  <div style={{ width: 2, height: 14, background: m.color, borderRadius: 1 }} />
                  <div style={{ position: 'absolute', top: 15, left: '50%', transform: 'translateX(-50%)', fontSize: '0.55rem', color: m.color, fontWeight: 700, whiteSpace: 'nowrap' }}>
                    {m.label}
                  </div>
                </div>
              )
            })}
          </div>
          <div style={{ display: 'flex', justifyContent: 'space-between', marginTop: 14, fontSize: '0.6rem', color: '#475569' }}>
            <span>${Math.round(wc.trade_start ?? seed).toLocaleString()}</span>
            {milestones.map(m => (
              <span key={m.label} style={{ color: netLiq >= m.value ? m.color : '#475569' }}>
                {m.label}: ${Math.round(m.value).toLocaleString()}
              </span>
            ))}
          </div>
        </div>
      )}

      {/* Reconcile drift warning */}
      {wc.reconcile_drift != null && Math.abs(wc.reconcile_drift) >= 1 && (
        <div style={{
          fontSize: '0.62rem', color: '#fbbf24',
          background: 'rgba(251,191,36,0.06)', border: '1px solid rgba(251,191,36,0.2)',
          borderRadius: 4, padding: '4px 8px', marginTop: 6,
        }}>
          ⚠ Ladder drift {wc.reconcile_drift >= 0 ? '+' : ''}${Math.round(wc.reconcile_drift).toLocaleString()} — displayed capital is reconciled from trade ledger (authoritative)
        </div>
      )}
    </div>
  )
}

export function ReviewPage() {
  const [range, setRange] = useState<RangeKey>('all')
  const [data, setData] = useState<ReviewResponse['data'] | null>(null)
  const [loading, setLoading] = useState(true)
  const [error, setError] = useState<string | null>(null)
  const [tradePage, setTradePage] = useState(0)
  const [postmortemTrade, setPostmortemTrade] = useState<{ tradeId: string; label: string } | null>(null)

  // ── Trade History Filters ──────────────────────────────────────────────
  const [filterStrategy, setFilterStrategy] = useState('')
  const [filterDateFrom, setFilterDateFrom] = useState('')
  const [filterDateTo, setFilterDateTo] = useState('')
  const [filterExitType, setFilterExitType] = useState<string>('')
  const [filterDirection, setFilterDirection] = useState<string>('')
  const [filterInstrument, setFilterInstrument] = useState<string>('')
  const [filterHeldMin, setFilterHeldMin] = useState('')
  const [filterHeldMax, setFilterHeldMax] = useState('')
  const [filterEnv, setFilterEnv] = useState<string>('')
  const [filterBroker, setFilterBroker] = useState<string>('')
  const [pageSize, setPageSize] = useState<number>(20)

  const fetchData = useCallback(async () => {
    try {
      const res = await fetch(`/api/views/review?range=${range}`, { cache: 'no-store' })
      if (!res.ok) throw new Error(`HTTP ${res.status}`)
      const json: ReviewResponse = await res.json()
      setData(json.data)
      setError(null)
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to load')
    } finally {
      setLoading(false)
    }
  }, [range])

  useEffect(() => {
    setLoading(true)
    setTradePage(0)
  }, [fetchData])

  // Polls only while the page is visible; refetches at once on return (KIRO-06).
  useActivePageEffect(() => {
    fetchData()
    const timer = setInterval(fetchData, 5000)
    return () => clearInterval(timer)
  }, [fetchData])

  const summary = data?.operator_summary
  const funnel = data?.conversion_funnel
  const funnelMax = funnel ? Math.max(funnel.signals, 1) : 1

  return (
    <div style={{ padding: '0', color: '#edf3ff' }}>
      <AppPageHeader title="Analytics" environment="" />

      <div style={{ padding: '8px 14px' }}>
      <div style={{ display: 'flex', alignItems: 'center', gap: 16, marginBottom: 16, flexWrap: 'wrap' }}>
        <div style={{ display: 'flex', gap: 6 }}>
          {RANGE_OPTIONS.map((r) => (
            <button key={r.key} type="button" style={range === r.key ? RANGE_BTN_ACTIVE : RANGE_BTN_BASE} onClick={() => setRange(r.key)}>
              {r.label}
            </button>
          ))}
        </div>
      </div>

      {error && <div style={{ color: '#ef4444', fontSize: '0.9rem', marginBottom: 12 }}>Data unavailable — {error}</div>}
      {loading && !error && <div style={{ color: '#64748b', fontSize: '0.9rem' }}>Loading...</div>}

      {data && !loading && (
        <>
          {/* Wealth Context Panel — lifecycle DB truth, wealth-factored */}
          {data.wealth_context && Object.keys(data.wealth_context).length > 0 && (
            <WealthContextPanel wc={data.wealth_context} trades={data.trade_learning || []} />
          )}

          {/* Operator Summary */}
          {summary && (
            <div style={{ background: '#131b2e', border: '1px solid #1e293b', borderRadius: 8, padding: '8px 14px', marginBottom: 12 }}>
              {!summary.sufficient_sample ? (
                <div style={{ color: '#f59e0b', fontSize: '0.82rem' }}>
                  Insufficient sample ({'<'} 5 trades) — {summary.closed_trade_count} closed trades in range
                </div>
              ) : (
                <div style={{ display: 'flex', gap: 24, flexWrap: 'wrap', fontSize: '0.82rem' }}>
                  <span style={{ color: '#a9b7d4' }}>Top pattern: <span style={{ color: '#22c55e', fontWeight: 600 }}>{humanize(summary.top_positive_pattern)}</span></span>
                  <span style={{ color: '#a9b7d4' }}>Worst pattern: <span style={{ color: '#ef4444', fontWeight: 600 }}>{humanize(summary.top_negative_pattern)}</span></span>
                  <span style={{ color: '#a9b7d4' }}>Top blocker: <span style={{ color: '#f59e0b', fontWeight: 600 }}>{humanize(summary.top_blocker)}</span></span>
                </div>
              )}
            </div>
          )}

          {/* Today's Strategy P/L — market hours only */}
          {(() => {
            const trades = data.trade_learning || []
            const now = new Date()
            const h = now.getHours(), m = now.getMinutes()
            const beforeOpen = h < 9 || (h === 9 && m < 30)
            const target = new Date(now)
            if (beforeOpen) target.setDate(target.getDate() - 1)
            const dow = target.getDay()
            if (dow === 0) target.setDate(target.getDate() - 2)
            if (dow === 6) target.setDate(target.getDate() - 1)
            const dateStr = `${target.getFullYear()}-${String(target.getMonth() + 1).padStart(2, '0')}-${String(target.getDate()).padStart(2, '0')}`

            const marketTrades = trades.filter(t => {
              if (!t.entry_time || t.realized_pnl == null) return false
              const entryDt = new Date(t.entry_time)
              if (Number.isNaN(entryDt.getTime())) return false
              const entryDate = `${entryDt.getFullYear()}-${String(entryDt.getMonth() + 1).padStart(2, '0')}-${String(entryDt.getDate()).padStart(2, '0')}`
              if (entryDate !== dateStr) return false
              const mins = entryDt.getHours() * 60 + entryDt.getMinutes()
              return mins >= 570 && mins <= 960
            })
            if (!marketTrades.length) return null

            const byStrat: Record<string, { wins: number; losses: number; pnl: number; trades: number }> = {}
            for (const t of marketTrades) {
              const name = t.strategy_name || 'unknown'
              if (!byStrat[name]) byStrat[name] = { wins: 0, losses: 0, pnl: 0, trades: 0 }
              byStrat[name].trades++
              byStrat[name].pnl += Number(t.realized_pnl || 0)
              if (Number(t.realized_pnl || 0) > 0) byStrat[name].wins++
              else if (Number(t.realized_pnl || 0) < 0) byStrat[name].losses++
            }
            const sorted = Object.entries(byStrat).sort((a, b) => b[1].pnl - a[1].pnl)
            const totalPnl = sorted.reduce((s, [, v]) => s + v.pnl, 0)

            return (
              <div style={{ background: 'linear-gradient(135deg, #131b2e 0%, #0f172a 100%)', border: '1px solid #1e293b', borderRadius: 10, padding: '10px 14px', marginBottom: 12 }}>
                <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 10 }}>
                  <div>
                    <div style={{ color: '#e2e8f0', fontSize: '0.85rem', fontWeight: 700 }}>Today's Strategy P/L</div>
                    <div style={{ color: '#64748b', fontSize: '0.7rem' }}>Market hours · {dateStr} · {marketTrades.length} trades</div>
                  </div>
                  <div style={{ fontSize: '1.1rem', fontWeight: 700, color: totalPnl >= 0 ? '#4ade80' : '#f87171' }}>
                    {totalPnl >= 0 ? '+' : ''}{totalPnl.toFixed(2)}
                  </div>
                </div>
                <div style={{ display: 'flex', flexWrap: 'wrap', gap: 8 }}>
                  {sorted.map(([name, d]) => {
                    const wr = d.trades > 0 ? Math.round((d.wins / d.trades) * 100) : 0
                    return (
                      <div key={name} style={{
                        flex: '1 1 auto', minWidth: 150, maxWidth: 260,
                        padding: '8px 12px', borderRadius: 8,
                        background: d.pnl >= 0 ? 'rgba(34,197,94,0.06)' : 'rgba(248,113,113,0.06)',
                        border: `1px solid ${d.pnl >= 0 ? 'rgba(34,197,94,0.15)' : 'rgba(248,113,113,0.15)'}`,
                      }}>
                        <div style={{ fontSize: '0.72rem', color: '#94a3b8', fontWeight: 600 }}>{name}</div>
                        <div style={{ fontSize: '0.95rem', fontWeight: 700, color: d.pnl >= 0 ? '#4ade80' : '#f87171' }}>
                          {d.pnl >= 0 ? '+' : ''}{d.pnl.toFixed(2)}
                        </div>
                        <div style={{ fontSize: '0.65rem', color: '#64748b' }}>
                          {d.trades} trades · {wr}% · {d.wins}W {d.losses}L
                        </div>
                      </div>
                    )
                  })}
                </div>
              </div>
            )
          })()}

          {/* Strategy Performance Table */}
          <div style={{ marginBottom: 12 }}>
            <div style={{ color: '#64748b', fontSize: '0.78rem', fontWeight: 600, marginBottom: 8 }}>STRATEGY PERFORMANCE</div>
            {data.strategy_performance.length === 0 ? (
              <EmptyState message="No closed trades in range" />
            ) : (
              <div style={{ overflowX: 'auto' }}>
                <table style={{ width: '100%', borderCollapse: 'collapse', fontSize: '0.82rem' }}>
                  <thead>
                    <tr style={{ borderBottom: '1px solid #1e293b' }}>
                      {['Strategy', 'Trades', 'Win Rate', 'Avg P/L', 'Avg Win', 'Avg Loss', 'PF', 'Total P/L'].map((h) => (
                        <th key={h} style={{ padding: '6px 8px', textAlign: 'left', color: '#64748b', fontWeight: 600, fontSize: '0.72rem' }}>{h}</th>
                      ))}
                    </tr>
                  </thead>
                  <tbody>
                    {data.strategy_performance.map((s) => (
                      <tr key={s.strategy_name} style={{ borderBottom: '1px solid #1e293b22' }}>
                        <td style={{ padding: '6px 8px', color: '#edf3ff', fontWeight: 600 }}>{humanize(s.strategy_name)}</td>
                        <td style={{ padding: '6px 8px', color: '#a9b7d4' }}>{s.closed_trades}</td>
                        <td style={{ padding: '6px 8px', color: s.sufficient_sample ? '#edf3ff' : '#64748b' }}>
                          {s.sufficient_sample ? `${s.win_rate}%` : `${s.win_rate}%*`}
                        </td>
                        <td style={{ padding: '6px 8px', color: pnlColor(s.avg_pnl) }}>{fmtPnl(s.avg_pnl)}</td>
                        <td style={{ padding: '6px 8px', color: '#22c55e' }}>{fmtPnl(s.avg_winner)}</td>
                        <td style={{ padding: '6px 8px', color: '#ef4444' }}>{fmtPnl(s.avg_loser)}</td>
                        <td style={{ padding: '6px 8px', color: '#c9a84c' }}>{fmtProfitFactor(s.profit_factor)}</td>
                        <td style={{ padding: '6px 8px', color: pnlColor(s.total_realized_pnl), fontWeight: 600 }}>{fmtPnl(s.total_realized_pnl)}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
          </div>

          {/* Strategy Timing Intelligence */}
          <TimingIntelSection
            strategyHours={data.strategy_hours || []}
            strategies={data.strategy_performance}
            holdExtremes={data.hold_extremes || null}
          />

          {/* Conversion Funnel */}
          {funnel && (
            <div style={{ marginBottom: 12 }}>
              <div style={{ display: 'flex', alignItems: 'center', gap: 10, marginBottom: 8 }}>
                <span style={{ color: '#64748b', fontSize: '0.78rem', fontWeight: 600 }}>CONVERSION FUNNEL</span>
                <span style={{ color: '#475569', fontSize: '0.7rem' }}>
                  {funnel.signals > 0 ? `${Math.round((funnel.profitable / funnel.signals) * 100)}% signal-to-profit` : ''}
                </span>
              </div>
              <div style={{ background: 'linear-gradient(135deg, #131b2e 0%, #0f172a 100%)', border: '1px solid #1e293b', borderRadius: 10, padding: '10px 14px' }}>
                {/* Compact horizontal funnel */}
                <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
                  {[
                    { icon: '📡', label: 'Signals', count: funnel.signals, color: '#a78bfa' },
                    { icon: '🧠', label: 'Passes', count: funnel.passes, color: '#8b5cf6' },
                    { icon: '🔍', label: 'Confirmed', count: funnel.confirmations, color: '#fbbf24' },
                    { icon: '🚀', label: 'Submitted', count: funnel.submitted, color: '#c9a84c' },
                    { icon: '✅', label: 'Filled', count: funnel.filled, color: '#22c55e' },
                    { icon: '💰', label: 'Profitable', count: funnel.profitable, color: '#10b981' },
                  ].map((stage, i, arr) => {
                    const pct = funnelMax > 0 ? Math.round((stage.count / funnelMax) * 100) : 0
                    const drop = i > 0 ? arr[i - 1].count - stage.count : 0
                    return (
                      <div key={stage.label} style={{ flex: 1, display: 'flex', flexDirection: 'column', alignItems: 'center', gap: 2 }}>
                        <div style={{ fontSize: '0.6rem', color: '#475569', fontWeight: 600 }}>{stage.label}</div>
                        <div style={{ width: '100%', height: 22, background: '#0a0f18', borderRadius: 4, overflow: 'hidden', position: 'relative', border: '1px solid #1e293b' }}>
                          <div style={{ position: 'absolute', left: 0, top: 0, bottom: 0, width: `${pct}%`, background: stage.color, opacity: 0.7, borderRadius: 3 }} />
                          <div style={{ position: 'relative', display: 'flex', alignItems: 'center', justifyContent: 'center', height: '100%', fontSize: '0.72rem', fontWeight: 800, color: '#f8fafc' }}>
                            {stage.count}
                          </div>
                        </div>
                        {drop > 0 && (
                          <div style={{ fontSize: '0.55rem', color: '#ef4444', fontWeight: 600 }}>-{drop}</div>
                        )}
                      </div>
                    )
                  })}
                </div>
              </div>
            </div>
          )}

          {/* Blocker Analysis */}
          {data.blocker_analysis.length > 0 && (
            <div style={{ marginBottom: 12 }}>
              <div style={{ color: '#64748b', fontSize: '0.78rem', fontWeight: 600, marginBottom: 8 }}>BLOCKER ANALYSIS</div>
              <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                {data.blocker_analysis.map((b) => (
                  <div key={b.reason} style={{ display: 'flex', alignItems: 'center', gap: 10, fontSize: '0.84rem' }}>
                    <span style={{ color: '#f59e0b', fontWeight: 600, minWidth: 80 }}>{b.display}</span>
                    <span style={{ color: '#a9b7d4' }}>{b.reason}</span>
                  </div>
                ))}
              </div>
            </div>
          )}

          {/* Trade Learning */}
          {data.trade_learning.length > 0 && (() => {
            const trades = data.trade_learning
            const wins = trades.filter(t => t.realized_pnl != null && t.realized_pnl > 0).length
            const losses = trades.filter(t => t.realized_pnl != null && t.realized_pnl < 0).length
            const breakeven = trades.length - wins - losses

            const targetExits = trades.filter(t => t.exit_type === 'Target').length
            const stopExits = trades.filter(t => t.exit_type === 'Stop Loss').length
            const manualExits = trades.filter(t => t.exit_type === 'Manual Exit').length
            const otherExits = trades.length - targetExits - stopExits - manualExits

            const callTrades = trades.filter(t => t.direction === 'CALL').length
            const putTrades = trades.filter(t => t.direction === 'PUT').length

            return (
            <div>
              <div style={{ display: 'flex', gap: 16 }}>
                {/* Table — 65% */}
                <div style={{ flex: '0 0 65%', overflowX: 'auto' }}>
                {(() => {
                  // ── Apply filters ──────────────────────────────────────
                  const filteredTrades = trades.filter(t => {
                    // Environment filter (paper/live)
                    if (filterEnv) {
                      if ((t.environment || '').toLowerCase() !== filterEnv.toLowerCase()) return false
                    }
                    if (filterBroker) {
                      const tradeBroker = (t.broker || t.execution_broker || '').toUpperCase()
                      if (tradeBroker !== filterBroker) return false
                    }
                    // Strategy name search (case-insensitive, matches raw name, humanized name, or any field)
                    if (filterStrategy) {
                      const q = filterStrategy.toLowerCase()
                      const rawName = (t.strategy_name || '').toLowerCase()
                      const humanName = rawName.replace(/_/g, ' ')
                      // Search across strategy name, contract, trade_id, direction, exit_type
                      const searchable = [
                        rawName,
                        humanName,
                        (t.contract || '').toLowerCase(),
                        (t.trade_id || '').toLowerCase(),
                        (t.direction || '').toLowerCase(),
                        (t.exit_type || '').toLowerCase(),
                        (t.underlying_symbol || '').toLowerCase(),
                        String(t.session_trade_num || ''),
                      ].join(' ')
                      if (!searchable.includes(q)) return false
                    }
                    // Date filters — convert UTC entry_time to ET (America/New_York)
                    // so a 9:45 PM ET Aug-25 trade (stored as 2026-08-26T01:45Z) is
                    // correctly treated as Aug 25, not Aug 26.
                    if (filterDateFrom || filterDateTo) {
                      const entryDate = t.entry_time
                        ? new Date(t.entry_time).toLocaleDateString('en-CA', { timeZone: 'America/New_York' })
                        : ''
                      if (filterDateFrom && entryDate < filterDateFrom) return false
                      if (filterDateTo && entryDate > filterDateTo) return false
                    }
                    // Exit type filter
                    if (filterExitType) {
                      if ((t.exit_type || '') !== filterExitType) return false
                    }
                    // Direction filter
                    if (filterDirection) {
                      const dir = (t.direction || '').toUpperCase()
                      if (dir !== filterDirection) return false
                    }
                    // Instrument filter
                    if (filterInstrument) {
                      const sym = (t.underlying_symbol || '').toUpperCase()
                      if (sym !== filterInstrument) return false
                    }
                    // Held time min (seconds) — guard against NaN and negative input
                    if (filterHeldMin) {
                      const minSec = parseFloat(filterHeldMin) * 60
                      if (!isNaN(minSec) && minSec >= 0 && (t.hold_seconds == null || t.hold_seconds < minSec)) return false
                    }
                    // Held time max (seconds) — guard against NaN and negative input
                    if (filterHeldMax) {
                      const maxSec = parseFloat(filterHeldMax) * 60
                      if (!isNaN(maxSec) && maxSec >= 0 && (t.hold_seconds == null || t.hold_seconds > maxSec)) return false
                    }
                    return true
                  })

                  const showAll = pageSize === -1
                  const totalPages = showAll ? 1 : Math.ceil(filteredTrades.length / pageSize)
                  const safePage = Math.min(tradePage, Math.max(totalPages - 1, 0))
                  const pageTrades = showAll ? filteredTrades : filteredTrades.slice(safePage * pageSize, (safePage + 1) * pageSize)

                  // Collect unique exit types for dropdown
                  const exitTypes = [...new Set(trades.map(t => t.exit_type).filter(Boolean) as string[])]

                  // Collect unique instruments for dropdown (sorted, normalised to uppercase)
                  const instruments = [...new Set(trades.map(t => (t.underlying_symbol || '').toUpperCase()).filter(Boolean))].sort()

                  const hasAnyFilter = !!(filterStrategy || filterDateFrom || filterDateTo || filterExitType || filterDirection || filterInstrument || filterEnv || filterBroker || filterHeldMin || filterHeldMax)

                  return (<>
                {/* ── Elite Filter Bar ─────────────────────────────────────── */}
                <div style={{
                  display: 'flex', flexWrap: 'wrap', alignItems: 'center', gap: 6,
                  marginBottom: 12, padding: '7px 12px',
                  background: 'linear-gradient(135deg, rgba(15,23,42,0.85) 0%, rgba(30,41,59,0.5) 100%)',
                  borderRadius: 10,
                  border: hasAnyFilter ? '1px solid rgba(201,168,76,0.25)' : '1px solid rgba(30,41,59,0.8)',
                  boxShadow: hasAnyFilter ? '0 0 12px rgba(201,168,76,0.06)' : 'none',
                  transition: 'border-color 0.2s, box-shadow 0.2s',
                }}>
                  {/* ── Search icon + Strategy ── */}
                  <div style={{ display: 'flex', alignItems: 'center', gap: 4, position: 'relative' }}>
                    <span style={{ color: '#475569', fontSize: '0.72rem', position: 'absolute', left: 7, pointerEvents: 'none' }}>⌕</span>
                    <input
                      type="text"
                      placeholder="Search strategy, contract, ID…"
                      value={filterStrategy}
                      onChange={e => { setFilterStrategy(e.target.value); setTradePage(0) }}
                      style={{
                        padding: '5px 8px 5px 22px', fontSize: '0.73rem', borderRadius: 6,
                        border: filterStrategy ? '1px solid rgba(201,168,76,0.4)' : '1px solid #1e293b',
                        background: 'rgba(2,6,23,0.7)', color: '#e2e8f0',
                        width: 190, outline: 'none',
                        transition: 'border-color 0.15s',
                      }}
                    />
                  </div>

                  {/* ── Separator ── */}
                  <div style={{ width: 1, height: 20, background: '#1e293b', margin: '0 2px' }} />

                  {/* ── Date range group ── */}
                  <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
                    <span style={{ color: '#94a3b8', fontSize: '0.65rem', fontWeight: 600, letterSpacing: '0.3px' }}>FROM</span>
                    <input
                      type="date"
                      value={filterDateFrom}
                      onChange={e => { setFilterDateFrom(e.target.value); setTradePage(0) }}
                      style={{
                        padding: '5px 8px', fontSize: '0.72rem', borderRadius: 6,
                        border: filterDateFrom ? '1px solid rgba(201,168,76,0.4)' : '1px solid #334155',
                        background: 'rgba(15,23,42,0.9)', color: filterDateFrom ? '#e2e8f0' : '#94a3b8',
                        outline: 'none', transition: 'border-color 0.15s',
                        colorScheme: 'dark',
                        minWidth: 120,
                      }}
                    />
                    <span style={{ color: '#64748b', fontSize: '0.75rem', fontWeight: 700 }}>–</span>
                    <span style={{ color: '#94a3b8', fontSize: '0.65rem', fontWeight: 600, letterSpacing: '0.3px' }}>TO</span>
                    <input
                      type="date"
                      value={filterDateTo}
                      onChange={e => { setFilterDateTo(e.target.value); setTradePage(0) }}
                      style={{
                        padding: '5px 8px', fontSize: '0.72rem', borderRadius: 6,
                        border: filterDateTo ? '1px solid rgba(201,168,76,0.4)' : '1px solid #334155',
                        background: 'rgba(15,23,42,0.9)', color: filterDateTo ? '#e2e8f0' : '#94a3b8',
                        outline: 'none', transition: 'border-color 0.15s',
                        colorScheme: 'dark',
                        minWidth: 120,
                      }}
                    />
                  </div>

                  {/* ── Separator ── */}
                  <div style={{ width: 1, height: 20, background: '#1e293b', margin: '0 2px' }} />

                  {/* ── Instrument ── */}
                  <select
                    value={filterInstrument}
                    onChange={e => { setFilterInstrument(e.target.value); setTradePage(0) }}
                    style={{
                      padding: '5px 8px', fontSize: '0.71rem', borderRadius: 6,
                      border: filterInstrument ? '1px solid rgba(99,179,237,0.5)' : '1px solid #1e293b',
                      background: 'rgba(2,6,23,0.7)',
                      color: filterInstrument ? '#63b3ed' : '#64748b',
                      outline: 'none', cursor: 'pointer',
                      transition: 'border-color 0.15s',
                      minWidth: 90,
                    }}
                  >
                    <option value="">Instrument ▾</option>
                    {instruments.map(sym => <option key={sym} value={sym}>{sym}</option>)}
                  </select>

                  {/* ── Exit type ── */}
                  <select
                    value={filterExitType}
                    onChange={e => { setFilterExitType(e.target.value); setTradePage(0) }}
                    style={{
                      padding: '5px 8px', fontSize: '0.71rem', borderRadius: 6,
                      border: filterExitType ? '1px solid rgba(201,168,76,0.4)' : '1px solid #1e293b',
                      background: 'rgba(2,6,23,0.7)',
                      color: filterExitType ? '#e2e8f0' : '#64748b',
                      outline: 'none', cursor: 'pointer',
                      transition: 'border-color 0.15s',
                    }}
                  >
                    <option value="">Exit Type ▾</option>
                    {exitTypes.map(et => <option key={et} value={et}>{et}</option>)}
                  </select>

                  {/* ── Direction (toggle buttons) ── */}
                  <div style={{ display: 'flex', alignItems: 'center', gap: 0, borderRadius: 6, overflow: 'hidden', border: filterDirection ? '1px solid rgba(201,168,76,0.3)' : '1px solid #334155' }}>
                    <button
                      type="button"
                      onClick={() => { setFilterDirection(filterDirection === 'CALL' ? '' : 'CALL'); setTradePage(0) }}
                      style={{
                        padding: '5px 10px', fontSize: '0.70rem', fontWeight: 600,
                        border: 'none', cursor: 'pointer',
                        background: filterDirection === 'CALL' ? 'rgba(34,197,94,0.15)' : 'rgba(2,6,23,0.7)',
                        color: filterDirection === 'CALL' ? '#22c55e' : '#64748b',
                        transition: 'all 0.15s',
                      }}
                    >↑ Call</button>
                    <div style={{ width: 1, background: '#334155', alignSelf: 'stretch' }} />
                    <button
                      type="button"
                      onClick={() => { setFilterDirection(filterDirection === 'PUT' ? '' : 'PUT'); setTradePage(0) }}
                      style={{
                        padding: '5px 10px', fontSize: '0.70rem', fontWeight: 600,
                        border: 'none', cursor: 'pointer',
                        background: filterDirection === 'PUT' ? 'rgba(239,68,68,0.15)' : 'rgba(2,6,23,0.7)',
                        color: filterDirection === 'PUT' ? '#ef4444' : '#64748b',
                        transition: 'all 0.15s',
                      }}
                    >↓ Put</button>
                  </div>

                  {/* ── Environment (toggle buttons) ── */}
                  <div style={{ display: 'flex', alignItems: 'center', gap: 0, borderRadius: 6, overflow: 'hidden', border: filterEnv ? '1px solid rgba(201,168,76,0.3)' : '1px solid #334155' }}>
                    <button
                      type="button"
                      onClick={() => { setFilterEnv(filterEnv === 'paper' ? '' : 'paper'); setTradePage(0) }}
                      style={{
                        padding: '5px 10px', fontSize: '0.70rem', fontWeight: 600,
                        border: 'none', cursor: 'pointer',
                        background: filterEnv === 'paper' ? 'rgba(201,168,76,0.2)' : 'rgba(2,6,23,0.7)',
                        color: filterEnv === 'paper' ? '#c9a84c' : '#64748b',
                        transition: 'all 0.15s',
                      }}
                    >📋 Paper</button>
                    <div style={{ width: 1, background: '#334155', alignSelf: 'stretch' }} />
                    <button
                      type="button"
                      onClick={() => { setFilterEnv(filterEnv === 'live' ? '' : 'live'); setTradePage(0) }}
                      style={{
                        padding: '5px 10px', fontSize: '0.70rem', fontWeight: 600,
                        border: 'none', cursor: 'pointer',
                        background: filterEnv === 'live' ? 'rgba(34,197,94,0.15)' : 'rgba(2,6,23,0.7)',
                        color: filterEnv === 'live' ? '#22c55e' : '#64748b',
                        transition: 'all 0.15s',
                      }}
                    >🟢 Live</button>
                  </div>

                  {/* ── Separator ── */}
                  <div style={{ width: 1, height: 20, background: '#1e293b', margin: '0 2px' }} />

                  {/* ── Broker filter (toggle buttons) ── */}
                  <div style={{ display: 'flex', alignItems: 'center', gap: 0, borderRadius: 6, overflow: 'hidden', border: filterBroker ? '1px solid rgba(99,179,237,0.35)' : '1px solid #334155' }}>
                    {(['IBKR', 'TASTYTRADE', 'SCHWAB', 'TRADIER'] as const).map((b, idx) => (
                      <button
                        key={b}
                        type="button"
                        onClick={() => { setFilterBroker(filterBroker === b ? '' : b); setTradePage(0) }}
                        style={{
                          padding: '4px 7px', fontSize: '0.62rem', fontWeight: 600,
                          border: 'none', cursor: 'pointer',
                          background: filterBroker === b ? 'rgba(99,179,237,0.18)' : 'rgba(2,6,23,0.7)',
                          color: filterBroker === b ? '#63b3ed' : '#64748b',
                          transition: 'all 0.15s',
                          borderRight: idx < 3 ? '1px solid #334155' : 'none',
                        }}
                      >{brokerBadge(b.toLowerCase())}</button>
                    ))}
                  </div>

                  {/* ── Separator ── */}
                  <div style={{ width: 1, height: 20, background: '#1e293b', margin: '0 2px' }} />
                  <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
                    <span style={{ color: '#475569', fontSize: '0.65rem', fontWeight: 600 }}>HELD</span>
                    <input
                      type="number"
                      placeholder="min"
                      value={filterHeldMin}
                      onChange={e => { setFilterHeldMin(e.target.value); setTradePage(0) }}
                      min="0"
                      style={{
                        padding: '4px 5px', fontSize: '0.71rem', borderRadius: 6,
                        border: filterHeldMin ? '1px solid rgba(201,168,76,0.4)' : '1px solid #1e293b',
                        background: 'rgba(2,6,23,0.7)', color: '#e2e8f0',
                        width: 40, outline: 'none', textAlign: 'center',
                        transition: 'border-color 0.15s',
                      }}
                    />
                    <span style={{ color: '#334155', fontSize: '0.70rem' }}>–</span>
                    <input
                      type="number"
                      placeholder="max"
                      value={filterHeldMax}
                      onChange={e => { setFilterHeldMax(e.target.value); setTradePage(0) }}
                      min="0"
                      style={{
                        padding: '4px 5px', fontSize: '0.71rem', borderRadius: 6,
                        border: filterHeldMax ? '1px solid rgba(201,168,76,0.4)' : '1px solid #1e293b',
                        background: 'rgba(2,6,23,0.7)', color: '#e2e8f0',
                        width: 40, outline: 'none', textAlign: 'center',
                        transition: 'border-color 0.15s',
                      }}
                    />
                    <span style={{ color: '#475569', fontSize: '0.60rem', fontWeight: 500 }}>min</span>
                  </div>

                  {/* ── Spacer ── */}
                  <div style={{ flex: 1 }} />

                  {/* ── Page size (right-aligned) ── */}
                  <select
                    value={pageSize}
                    onChange={e => { setPageSize(Number(e.target.value)); setTradePage(0) }}
                    style={{
                      padding: '5px 8px', fontSize: '0.71rem', borderRadius: 6,
                      border: '1px solid #1e293b',
                      background: 'rgba(2,6,23,0.7)', color: '#c9a84c',
                      outline: 'none', cursor: 'pointer', fontWeight: 600,
                    }}
                  >
                    <option value={20}>20 / page</option>
                    <option value={50}>50 / page</option>
                    <option value={100}>100 / page</option>
                    <option value={-1}>All</option>
                  </select>

                  {/* ── Clear all ── */}
                  {hasAnyFilter && (
                    <button
                      type="button"
                      onClick={() => {
                        setFilterStrategy(''); setFilterDateFrom(''); setFilterDateTo('')
                        setFilterExitType(''); setFilterDirection(''); setFilterInstrument('')
                        setFilterEnv('')
                        setFilterBroker(''); setFilterHeldMin(''); setFilterHeldMax('')
                        setTradePage(0)
                      }}
                      style={{
                        padding: '4px 10px', fontSize: '0.70rem', borderRadius: 6,
                        border: '1px solid rgba(239,68,68,0.3)',
                        background: 'rgba(239,68,68,0.06)',
                        color: '#f87171', cursor: 'pointer', fontWeight: 600,
                        letterSpacing: '0.2px',
                        transition: 'background 0.15s',
                      }}
                    >
                      ✕ Reset
                    </button>
                  )}
                </div>

                {/* Pagination + count */}
                <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'center', gap: 12, marginBottom: 8 }}>
                  <span style={{ color: '#64748b', fontSize: '0.78rem', fontWeight: 600 }}>
                    TRADE HISTORY
                    <span style={{ color: hasAnyFilter ? '#c9a84c' : '#94a3b8', marginLeft: 5 }}>
                      ({filteredTrades.length}{hasAnyFilter ? ` of ${trades.length}` : ''})
                    </span>
                  </span>
                  {!showAll && totalPages > 1 && (
                    <span style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                      <button type="button" disabled={safePage === 0} onClick={() => setTradePage(p => p - 1)}
                        style={{ padding: '3px 10px', borderRadius: 4, border: '1px solid #1e293b', background: safePage === 0 ? 'transparent' : 'rgba(201,168,76,0.1)', color: safePage === 0 ? '#475569' : '#c9a84c', cursor: safePage === 0 ? 'default' : 'pointer', fontSize: '0.75rem', fontWeight: 600 }}>←</button>
                      <span style={{ color: '#a9b7d4', fontSize: '0.78rem', fontWeight: 600 }}>{safePage + 1} / {totalPages}</span>
                      <button type="button" disabled={safePage >= totalPages - 1} onClick={() => setTradePage(p => p + 1)}
                        style={{ padding: '3px 10px', borderRadius: 4, border: '1px solid #1e293b', background: safePage >= totalPages - 1 ? 'transparent' : 'rgba(201,168,76,0.1)', color: safePage >= totalPages - 1 ? '#475569' : '#c9a84c', cursor: safePage >= totalPages - 1 ? 'default' : 'pointer', fontSize: '0.75rem', fontWeight: 600 }}>→</button>
                    </span>
                  )}
                </div>
                <table style={{ width: '100%', borderCollapse: 'collapse', fontSize: '0.82rem' }}>
                  <thead>
                    <tr style={{ borderBottom: '1px solid #1e293b' }}>
                      {['Trade', 'Contract', 'Strategy', 'Dir', 'Qty', 'Entry', 'Exit', 'P/L', '%', 'Exit Type', 'Entered', 'Held', 'Brk', '', '🧠'].map((h) => (
                        <th key={h} style={{ padding: '5px 8px', textAlign: 'left', color: '#64748b', fontWeight: 600, fontSize: '0.72rem' }}>{h}</th>
                      ))}
                    </tr>
                  </thead>
                  <tbody>
                    {pageTrades.map((t, i) => {
                      const reason = t.close_reason?.toLowerCase() || ''
                      const icon = reason.includes('target') || reason === 'success' ? '🎯' :
                        reason === 'loss_protection_close' || reason.includes('partial_loss') || reason.includes('total_loss') || reason.includes('breakeven') ? '🛡' :
                        reason === 'rapid_shield_close' || reason === 'scalper_shield_close' ? '⚡' :
                        reason === 'day_shield_close' ? '🛡' :
                        reason.includes('_max_hold') ? '⏱' :
                        reason.includes('_time_stop') ? '⏱' :
                        reason.includes('_hard_stop') ? '🛑' :
                        reason === 'watchdog_breakeven' ? '🔄' :
                        reason.includes('stop') ? '🛑' :
                        reason.includes('eod') ? '🌅' :
                        // broker_zero_recovery = broker confirmed flat; show P/L outcome
                        reason === 'broker_zero_recovery' || reason === 'broker_zero_recovery_timeout' ? (
                          (t.realized_pnl ?? 0) > 0 ? '✅' : (t.realized_pnl ?? 0) < 0 ? '🛑' : '🔸'
                        ) :
                        reason.includes('manual') || reason.includes('operator') || reason.includes('position_closed') || reason.includes('closed') ? '🔸' :
                        reason === 'kill_switch' ? '🔴' :
                        reason === 'system_error' ? '⚠️' : '📋'
                      const exitColor = t.exit_type === 'Target' ? '#22c55e' : t.exit_type === 'Stop Loss' ? '#ef4444' : (t.exit_type === 'Manual Exit' || t.exit_type === 'Manual' || t.exit_type === 'EOD') ? '#f59e0b' : t.exit_type === 'Expired' || t.exit_type === 'Expired (loss)' ? '#94a3b8' : '#a9b7d4'
                      return (
                      <tr key={t.trade_id || i} style={{ borderBottom: '1px solid #1e293b22' }}>
                        <td style={{ padding: '5px 8px' }}>
                          <TradeRefBadge tradeId={t.trade_id} sessionTradeNum={t.session_trade_num} environment={t.environment} compact />
                        </td>
                        <td style={{ padding: '5px 8px', color: '#7dd3fc', fontWeight: 600, fontFamily: 'ui-monospace, monospace' }}>{t.contract || t.underlying_symbol || '—'}</td>
                        <td style={{ padding: '5px 8px', color: '#a9b7d4' }}>{humanize(t.strategy_name)}</td>
                        <td style={{ padding: '5px 8px', color: t.direction === 'CALL' ? '#22c55e' : t.direction === 'PUT' ? '#ef4444' : '#a9b7d4', fontWeight: 600 }}>{t.direction || '—'}</td>
                        <td style={{ padding: '5px 8px', color: '#a9b7d4', fontFamily: 'ui-monospace, monospace' }}>{t.contracts ?? '—'}</td>
                        <td style={{ padding: '5px 8px', color: '#a9b7d4', fontFamily: 'ui-monospace, monospace' }}>{t.entry_price?.toFixed(2) ?? '—'}</td>
                        <td style={{ padding: '5px 8px', color: '#a9b7d4', fontFamily: 'ui-monospace, monospace' }}>{t.exit_price?.toFixed(2) ?? '—'}</td>
                        <td style={{ padding: '5px 8px', color: pnlColor(t.realized_pnl), fontWeight: 600, fontFamily: 'ui-monospace, monospace' }}>{fmtPnl(t.realized_pnl)}</td>
                        <td style={{ padding: '5px 8px', color: pnlColor(t.realized_pnl_pct) }}>
                          {t.realized_pnl_pct != null && t.realized_pnl_pct !== 0 ? (
                            <span title={t.target_pct != null ? `Target: ${t.target_pct.toFixed(0)}%` : undefined}>
                              {`${t.realized_pnl_pct > 0 ? '+' : ''}${t.realized_pnl_pct.toFixed(1)}%`}
                              {t.target_pct != null && (
                                <span style={{ color: '#475569', fontSize: '0.72rem', marginLeft: 3 }}>
                                  {`/ ${t.target_pct.toFixed(0)}%`}
                                </span>
                              )}
                            </span>
                          ) : ''}
                        </td>
                        <td style={{ padding: '5px 8px', color: exitColor, fontWeight: 600 }}>{t.exit_type || '—'}</td>
                        <td style={{ padding: '5px 8px', color: '#64748b', fontSize: '0.75rem' }}>
                          {t.entry_time ? new Date(t.entry_time).toLocaleString([], { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' }) : '—'}
                        </td>
                        <td style={{ padding: '5px 8px', color: '#64748b' }}>{fmtHold(t.hold_seconds)}</td>
                        <td style={{ padding: '5px 8px', color: '#c9a84c', fontWeight: 700, fontSize: '0.65rem', letterSpacing: '0.3px' }}>{brokerBadge(t.broker)}</td>
                        <td style={{ padding: '5px 8px' }}>{icon}</td>
                        <td style={{ padding: '5px 8px', textAlign: 'center' }}>
                          {t.trade_id ? (
                            <button
                              title="AI Postmortem"
                              onClick={() => setPostmortemTrade({
                                tradeId: t.trade_id!,
                                label: `${t.trade_id}${t.session_trade_num != null ? ` · #${t.session_trade_num}` : ''} · ${t.strategy_name ? humanize(t.strategy_name) : ''} ${t.direction || ''}`.trim(),
                              })}
                              style={{
                                background: 'rgba(201,168,76,0.08)',
                                border: '1px solid rgba(201,168,76,0.3)',
                                borderRadius: 5, color: '#c9a84c',
                                padding: '2px 7px', fontSize: 12,
                                cursor: 'pointer', fontWeight: 700, lineHeight: 1.4,
                              }}
                            >
                              🧠
                            </button>
                          ) : <span style={{ color: '#475569', fontSize: 11 }}>—</span>}
                        </td>
                      </tr>
                      )
                    })}
                  </tbody>
                </table>
                </>)
                })()}
                </div>

                {/* Charts — 35% */}
                <div style={{
                  flex: '0 0 33%', display: 'flex', flexDirection: 'column', gap: 12,
                  background: 'linear-gradient(135deg, #0c1220 0%, #0f172a 100%)',
                  border: '1px solid #1e293b', borderRadius: 10, padding: '12px 10px',
                }}>
                  {/* Donuts row */}
                  <div style={{ display: 'flex', gap: 8, justifyContent: 'space-around' }}>
                    <DonutChart label="WIN / LOSS" size={80} segments={[
                      { value: wins, color: '#22c55e', label: 'Wins' },
                      { value: losses, color: '#ef4444', label: 'Losses' },
                      ...(breakeven > 0 ? [{ value: breakeven, color: '#64748b', label: 'Even' }] : []),
                    ]} />
                    <DonutChart label="EXIT TYPE" size={80} segments={[
                      { value: targetExits, color: '#22c55e', label: 'Target' },
                      { value: stopExits, color: '#ef4444', label: 'Stop' },
                      { value: manualExits, color: '#f59e0b', label: 'Manual' },
                      ...(otherExits > 0 ? [{ value: otherExits, color: '#64748b', label: 'Other' }] : []),
                    ]} />
                    <DonutChart label="DIRECTION" size={80} segments={[
                      { value: callTrades, color: '#22c55e', label: 'CALL' },
                      { value: putTrades, color: '#ef4444', label: 'PUT' },
                    ]} />
                  </div>

                  {/* 0DTE Quick Stats */}
                  <div style={{ textAlign: 'center' }}>
                    <div style={{ color: '#64748b', fontSize: '0.65rem', fontWeight: 700, letterSpacing: '0.5px', marginBottom: 8 }}>0DTE QUICK STATS</div>
                    {(() => {
                      const pnls = trades.map(t => t.realized_pnl || 0)
                      const totalPnl = pnls.reduce((a, b) => a + b, 0)
                      const avgPnl = trades.length > 0 ? totalPnl / trades.length : 0
                      const winPnls = pnls.filter(p => p > 0)
                      const lossPnls = pnls.filter(p => p < 0)
                      const avgWin = winPnls.length > 0 ? winPnls.reduce((a, b) => a + b, 0) / winPnls.length : 0
                      const avgLoss = lossPnls.length > 0 ? lossPnls.reduce((a, b) => a + b, 0) / lossPnls.length : 0
                      const bestTrade = Math.max(...pnls, 0)
                      const worstTrade = Math.min(...pnls, 0)
                      const holds = trades.map(t => t.hold_seconds).filter((h): h is number => h != null && h > 0)
                      const avgHold = holds.length > 0 ? holds.reduce((a, b) => a + b, 0) / holds.length : 0
                      const winRate = trades.length > 0 ? (wins / trades.length) * 100 : 0
                      const profitFactor = Math.abs(lossPnls.reduce((a, b) => a + b, 0)) > 0
                        ? winPnls.reduce((a, b) => a + b, 0) / Math.abs(lossPnls.reduce((a, b) => a + b, 0))
                        : null

                      return (
                        <div style={{ display: 'flex', flexDirection: 'column', gap: 3, fontSize: '0.72rem' }}>
                          {[
                            { label: 'Win Rate', value: `${winRate.toFixed(1)}%`, color: winRate >= 50 ? '#22c55e' : '#ef4444' },
                            { label: 'Profit Factor', value: profitFactor != null ? profitFactor.toFixed(2) : '∞', color: profitFactor != null && profitFactor >= 1 ? '#22c55e' : '#ef4444' },
                            { label: 'Avg P/L', value: fmtPnl(avgPnl), color: pnlColor(avgPnl) },
                            { label: 'Avg Winner', value: fmtPnl(avgWin), color: '#22c55e' },
                            { label: 'Avg Loser', value: fmtPnl(avgLoss), color: '#ef4444' },
                            { label: 'Best Trade', value: fmtPnl(bestTrade), color: '#22c55e' },
                            { label: 'Worst Trade', value: fmtPnl(worstTrade), color: '#ef4444' },
                            { label: 'Total P/L', value: fmtPnl(totalPnl), color: pnlColor(totalPnl) },
                            { label: 'Avg Hold', value: fmtHold(avgHold), color: '#c9a84c' },
                          ].map((row, i) => (
                            <div key={i} style={{ display: 'flex', justifyContent: 'space-between', padding: '2px 4px' }}>
                              <span style={{ color: '#64748b' }}>{row.label}</span>
                              <span style={{ color: row.color, fontWeight: 700, fontFamily: 'ui-monospace, monospace' }}>{row.value}</span>
                            </div>
                          ))}
                        </div>
                      )
                    })()}
                  </div>

                  {/* Equity Curve */}
                  <AccountGrowthChart
                    trades={trades}
                    startingBalance={data?.account?.wealth_seed ?? data?.wealth_context?.seed ?? 0}
                    title="EQUITY CURVE"
                    height={100}
                    showStartingBalance={true}
                    milestones={
                      data?.wealth_context
                        ? [
                            ...(data.wealth_context.t1 != null ? [{ label: 'T1', value: data.wealth_context.t1, color: '#22c55e' }] : []),
                            ...(data.wealth_context.t2 != null ? [{ label: 'T2', value: data.wealth_context.t2, color: '#c9a84c' }] : []),
                            ...(data.wealth_context.t3 != null ? [{ label: 'T3', value: data.wealth_context.t3, color: '#a78bfa' }] : []),
                          ]
                        : undefined
                    }
                  />

                  {/* Per-Trade P/L Bars */}
                  {(() => {
                    const pnlList = trades.map(t => t.realized_pnl || 0).reverse()
                    if (pnlList.length < 2) return null
                    const w = 280, h = 60, pad = 4
                    const maxAbs = Math.max(...pnlList.map(Math.abs), 1)
                    const barW = Math.max((w - pad * 2) / pnlList.length - 1, 1)
                    const midY = h / 2

                    return (
                      <div>
                        <div style={{ color: '#64748b', fontSize: '0.65rem', fontWeight: 700, letterSpacing: '0.5px', marginBottom: 4, textAlign: 'center' }}>PER-TRADE P/L</div>
                        <svg width="100%" viewBox={`0 0 ${w} ${h}`} preserveAspectRatio="none" style={{ display: 'block' }}>
                          <line x1={pad} y1={midY} x2={w - pad} y2={midY} stroke="#475569" strokeWidth="0.5" />
                          {pnlList.map((p, i) => {
                            const x = pad + i * ((w - pad * 2) / pnlList.length)
                            const barH = (Math.abs(p) / maxAbs) * (h / 2 - pad)
                            const y = p >= 0 ? midY - barH : midY
                            return (
                              <rect key={i} x={x} y={y} width={barW} height={barH}
                                fill={p >= 0 ? '#22c55e' : '#ef4444'} rx="0.5" opacity="0.8" />
                            )
                          })}
                        </svg>
                      </div>
                    )
                  })()}

                  {/* Streaks & Risk Metrics */}
                  {(() => {
                    const pnlList = trades.map(t => t.realized_pnl || 0).reverse()
                    if (pnlList.length < 3) return null

                    // Win/loss streaks
                    let maxWinStreak = 0, maxLossStreak = 0, curWin = 0, curLoss = 0
                    for (const p of pnlList) {
                      if (p > 0) { curWin++; curLoss = 0; maxWinStreak = Math.max(maxWinStreak, curWin) }
                      else if (p < 0) { curLoss++; curWin = 0; maxLossStreak = Math.max(maxLossStreak, curLoss) }
                      else { curWin = 0; curLoss = 0 }
                    }

                    // Max drawdown
                    let peak = 0, maxDD = 0, running = 0
                    for (const p of pnlList) {
                      running += p
                      peak = Math.max(peak, running)
                      maxDD = Math.min(maxDD, running - peak)
                    }

                    // Recovery: trades since last new equity high
                    let tradesSincePeak = 0
                    running = 0; peak = 0
                    for (const p of pnlList) {
                      running += p
                      if (running >= peak) { peak = running; tradesSincePeak = 0 }
                      else { tradesSincePeak++ }
                    }

                    // Expectancy per trade
                    const expectancy = pnlList.reduce((a, b) => a + b, 0) / pnlList.length

                    // Risk/reward ratio
                    const winPnls = pnlList.filter(p => p > 0)
                    const lossPnls = pnlList.filter(p => p < 0)
                    const avgW = winPnls.length > 0 ? winPnls.reduce((a, b) => a + b, 0) / winPnls.length : 0
                    const avgL = lossPnls.length > 0 ? Math.abs(lossPnls.reduce((a, b) => a + b, 0) / lossPnls.length) : 0
                    const rrRatio = avgL > 0 ? (avgW / avgL).toFixed(2) : '∞'

                    return (
                      <div>
                        <div style={{ color: '#64748b', fontSize: '0.65rem', fontWeight: 700, letterSpacing: '0.5px', marginBottom: 6, textAlign: 'center' }}>RISK & STREAKS</div>
                        <div style={{ display: 'flex', flexDirection: 'column', gap: 3, fontSize: '0.72rem' }}>
                          {[
                            { label: 'Max Win Streak', value: `${maxWinStreak} trades`, color: '#22c55e' },
                            { label: 'Max Loss Streak', value: `${maxLossStreak} trades`, color: '#ef4444' },
                            { label: 'Max Drawdown', value: fmtPnl(maxDD), color: '#ef4444' },
                            { label: 'Recovery Gap', value: tradesSincePeak > 0 ? `${tradesSincePeak} trades` : 'At peak', color: tradesSincePeak > 0 ? '#f59e0b' : '#22c55e' },
                            { label: 'Expectancy', value: fmtPnl(expectancy), color: pnlColor(expectancy) },
                            { label: 'Risk/Reward', value: rrRatio, color: '#c9a84c' },
                          ].map((row, i) => (
                            <div key={i} style={{ display: 'flex', justifyContent: 'space-between', padding: '2px 4px' }}>
                              <span style={{ color: '#64748b' }}>{row.label}</span>
                              <span style={{ color: row.color, fontWeight: 700, fontFamily: 'ui-monospace, monospace' }}>{row.value}</span>
                            </div>
                          ))}
                        </div>
                      </div>
                    )
                  })()}

                  {/* Win/Loss Streak Heatmap */}
                  {(() => {
                    const pnlList = trades.map(t => t.realized_pnl || 0).reverse()
                    if (pnlList.length < 3) return null
                    const cols = Math.min(pnlList.length, 20)
                    const rows = Math.ceil(pnlList.length / cols)
                    const cellSize = Math.floor(260 / cols)

                    return (
                      <div>
                        <div style={{ color: '#64748b', fontSize: '0.65rem', fontWeight: 700, letterSpacing: '0.5px', marginBottom: 4, textAlign: 'center' }}>TRADE HEATMAP</div>
                        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 2, justifyContent: 'center' }}>
                          {pnlList.map((p, i) => {
                            const intensity = Math.min(Math.abs(p) / 500, 1)
                            const bg = p > 0
                              ? `rgba(34,197,94,${0.15 + intensity * 0.6})`
                              : p < 0
                              ? `rgba(239,68,68,${0.15 + intensity * 0.6})`
                              : 'rgba(100,116,139,0.15)'
                            return (
                              <div key={i} title={`#${trades.length - i}: ${p >= 0 ? '+' : ''}$${p.toFixed(0)}`}
                                style={{ width: cellSize, height: cellSize, borderRadius: 2, background: bg, cursor: 'default' }} />
                            )
                          })}
                        </div>
                        <div style={{ display: 'flex', justifyContent: 'center', gap: 8, marginTop: 4, fontSize: '0.6rem', color: '#475569' }}>
                          <span>🟢 Win</span><span>🔴 Loss</span><span>Brighter = Bigger</span>
                        </div>
                      </div>
                    )
                  })()}

                  {/* Hold Time Distribution */}
                  {(() => {
                    const holds = trades.map(t => t.hold_seconds).filter((h): h is number => h != null && h > 0 && h < 86400)
                    if (holds.length < 3) return null
                    const buckets = [
                      { label: '<1m', min: 0, max: 60, count: 0 },
                      { label: '1-5m', min: 60, max: 300, count: 0 },
                      { label: '5-15m', min: 300, max: 900, count: 0 },
                      { label: '15-30m', min: 900, max: 1800, count: 0 },
                      { label: '30m+', min: 1800, max: Infinity, count: 0 },
                    ]
                    for (const h of holds) {
                      const b = buckets.find(b => h >= b.min && h < b.max)
                      if (b) b.count++
                    }
                    const maxCount = Math.max(...buckets.map(b => b.count), 1)

                    return (
                      <div>
                        <div style={{ color: '#64748b', fontSize: '0.65rem', fontWeight: 700, letterSpacing: '0.5px', marginBottom: 6, textAlign: 'center' }}>HOLD TIME DIST.</div>
                        {buckets.map((b, i) => (
                          <div key={i} style={{ display: 'flex', alignItems: 'center', gap: 6, marginBottom: 3 }}>
                            <span style={{ width: 35, color: '#64748b', fontSize: '0.65rem', textAlign: 'right' }}>{b.label}</span>
                            <div style={{ flex: 1, height: 12, background: '#1e293b', borderRadius: 3, overflow: 'hidden' }}>
                              <div style={{ width: `${(b.count / maxCount) * 100}%`, height: '100%', background: '#c9a84c88', borderRadius: 3 }} />
                            </div>
                            <span style={{ width: 20, color: '#edf3ff', fontSize: '0.65rem', fontWeight: 700 }}>{b.count}</span>
                          </div>
                        ))}
                      </div>
                    )
                  })()}
                </div>
              </div>
            </div>
            )
          })()}
        </>
      )}

      {/* ── Daily System Report (expandable, collapsed by default) ──── */}
      {data && <DailySystemReport />}

      {/* ── MFE/MAE Excursion Analysis (elite-grade stop tuning) ─────── */}
      {data && <ExcursionPanel />}

      {/* ── P&L Attribution Breakdown ─────────────────────────────────── */}
      {data && (
        <div style={{
          margin: '12px 0',
          background: T_ATTR.bgPanel,
          border: `1px solid ${T_ATTR.border}`,
          borderRadius: 12,
          overflow: 'hidden',
        }}>
          <div style={{
            padding: '12px 16px',
            borderBottom: `1px solid ${T_ATTR.border}`,
            display: 'flex', alignItems: 'center', gap: 10,
          }}>
            <span style={{ fontSize: 14 }}>🔬</span>
            <div>
              <div style={{ fontSize: 13, fontWeight: 800, color: T_ATTR.txt }}>
                P&L Attribution Breakdown
              </div>
              <div style={{ fontSize: 10, color: T_ATTR.dim }}>
                Win rate by VIX level, time of day, and market regime at entry
              </div>
            </div>
            {data.attribution_breakdown?.has_data && (
              <div style={{
                marginLeft: 'auto', fontSize: 9, fontWeight: 700,
                color: T_ATTR.gold, background: T_ATTR.gold + '18',
                border: `1px solid ${T_ATTR.gold}44`,
                borderRadius: 6, padding: '3px 10px',
              }}>
                {data.attribution_breakdown.trades_with_attribution} trades
              </div>
            )}
          </div>
          <div style={{ padding: '12px 16px' }}>
            <AttributionBreakdownPanel breakdown={data.attribution_breakdown} />
          </div>
        </div>
      )}

      <button
        type="button"
        className="page-export-btn"
        onClick={() => {
          const prevPage = tradePage
          setTradePage(-1)
          setTimeout(() => {
            const clone = document.documentElement.cloneNode(true) as HTMLElement
            clone.querySelectorAll('.page-export-btn').forEach((n) => n.remove())
            const now = new Date()
            const stamp = `${now.getFullYear()}${String(now.getMonth() + 1).padStart(2, '0')}${String(now.getDate()).padStart(2, '0')}_${String(now.getHours()).padStart(2, '0')}${String(now.getMinutes()).padStart(2, '0')}`
            const blob = new Blob([`<!DOCTYPE html>${clone.outerHTML}`], { type: 'text/html' })
            const url = URL.createObjectURL(blob)
            const a = document.createElement('a')
            a.href = url
            a.download = `analytics_${stamp}.html`
            a.click()
            URL.revokeObjectURL(url)
            setTradePage(prevPage)
          }, 100)
        }}
        style={{
          display: 'block', position: 'fixed', bottom: 16, right: 24, padding: '6px 18px',
          background: 'rgba(201,168,76,0.1)', border: '1px solid #c9a84c44',
          borderRadius: 8, color: '#c9a84c', fontWeight: 600, fontSize: '0.82rem',
          cursor: 'pointer',
        }}
      >
        Export HTML
      </button>

      {postmortemTrade && (
        <AiPostmortemModal
          tradeId={postmortemTrade.tradeId}
          tradeLabel={postmortemTrade.label}
          onClose={() => setPostmortemTrade(null)}
        />
      )}
      </div>
    </div>
  )
}
