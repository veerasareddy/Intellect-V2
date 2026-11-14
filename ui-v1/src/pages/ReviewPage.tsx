/**
 * ReviewPage — operator review and analytics.
 *
 * Wealth journey, date range filter, strategy performance, trade history with
 * charts, and attribution by VIX and hour.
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
import { brokerBadge } from '../utils/brokerBadge'
import { useActivePageEffect } from '../hooks/usePageActive'

type RangeKey = 'today' | '7d' | '30d' | 'all'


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
  pattern_addon?: number | null
  broker?: string | null
  // The broker filter reads this as a fallback (line ~1240) but it was never
  // declared, so `tsc` failed on it and `npm run build` (tsc && vite build)
  // could not complete. Declared rather than deleted because the API may carry
  // either spelling depending on the projection.
  execution_broker?: string | null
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
    account?: AccountSnapshot
    wealth_context?: WealthContext
    strategy_performance: StrategyPerf[]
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
          Each new trade captures VIX at entry and the hour it was opened.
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
          New trades will automatically capture VIX and timing context.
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
                      {['Trade', 'Contract', 'Strategy', 'Dir', 'Qty', 'Entry', 'Exit', 'P/L', '%', 'Exit Type', 'Entered', 'Held', 'Brk', ''].map((h) => (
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

                </div>
              </div>
            </div>
            )
          })()}
        </>
      )}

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
                Win rate by VIX level and time of day at entry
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

      </div>
    </div>
  )
}
