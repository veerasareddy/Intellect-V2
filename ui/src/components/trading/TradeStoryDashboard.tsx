/**
 * TradeStoryDashboard — Elite-grade landing experience for Trade Story.
 *
 * Premium dark trading terminal aesthetic with:
 *   - Glass-morphism stat cards with gradient borders
 *   - Animated P&L ring chart
 *   - Win/loss streak flame indicator
 *   - Completed trades table with P&L breakdown
 *   - Performance sparkline (equity curve)
 *   - Session context (time, market status)
 */
import { useEffect, useState, useCallback, useMemo } from 'react'
import { TradeRefBadge } from '../TradeRefBadge'

const MONO = "'SF Mono', 'Fira Code', Consolas, monospace"
const SANS = "'Inter', -apple-system, BlinkMacSystemFont, sans-serif"

interface RecentTrade {
  trade_id: string
  direction: string
  underlying_symbol: string
  strategy_name: string
  scanner_name: string
  session_date: string
  current_stage: string
  entry_price: number | null
  exit_price: number | null
  realized_pnl: number | null
  realized_pnl_pct: number | null
  session_trade_num?: number | null
  created_at: string
}

interface DashboardStats {
  today_trades: number
  today_wins: number
  today_losses: number
  today_pnl: number
  week_trades: number
  week_wins: number
  week_pnl: number
  overall_wr: number
  avg_pnl: number
  best_trade_pnl: number
  worst_trade_pnl: number
  current_streak: number
  recent_trades: RecentTrade[]
  pnl_series: number[] // last N trades P&L for sparkline
}

// ── Stat Card with gradient glow ──────────────────────────────────────

function GlassStatCard({ label, value, subtext, accent, icon }: {
  label: string
  value: string
  subtext?: string
  accent: string
  icon: string
}) {
  return (
    <div style={{
      position: 'relative',
      padding: '18px 20px',
      borderRadius: 14,
      background: 'linear-gradient(145deg, rgba(15,23,42,0.95) 0%, rgba(30,41,59,0.7) 100%)',
      border: '1px solid rgba(148,163,184,0.08)',
      flex: 1,
      minWidth: 160,
      overflow: 'hidden',
      backdropFilter: 'blur(12px)',
    }}>
      <div style={{
        position: 'absolute', top: 0, left: 0, right: 0, height: 2,
        background: `linear-gradient(90deg, transparent, ${accent}, transparent)`,
        opacity: 0.7,
      }} />
      <div style={{
        position: 'absolute', top: 10, right: 14,
        fontSize: 30, opacity: 0.06,
      }}>
        {icon}
      </div>
      <div style={{
        fontSize: 10, color: '#64748b', fontWeight: 600, fontFamily: SANS,
        textTransform: 'uppercase', letterSpacing: '0.8px', marginBottom: 8,
      }}>
        {label}
      </div>
      <div style={{
        fontSize: 24, fontWeight: 800, color: accent, fontFamily: MONO,
        lineHeight: 1.1,
      }}>
        {value}
      </div>
      {subtext && (
        <div style={{ fontSize: 10, color: '#475569', marginTop: 6, fontFamily: SANS }}>
          {subtext}
        </div>
      )}
    </div>
  )
}

// ── Win Rate Ring ─────────────────────────────────────────────────────

function WinRateRing({ wr, trades }: { wr: number; trades: number }) {
  const radius = 30
  const circumference = 2 * Math.PI * radius
  const filled = (wr / 100) * circumference
  const color = wr >= 70 ? '#4ade80' : wr >= 50 ? '#facc15' : '#f87171'

  return (
    <div style={{
      position: 'relative',
      padding: '18px 20px',
      borderRadius: 14,
      background: 'linear-gradient(145deg, rgba(15,23,42,0.95) 0%, rgba(30,41,59,0.7) 100%)',
      border: '1px solid rgba(148,163,184,0.08)',
      flex: 1,
      minWidth: 160,
      display: 'flex',
      alignItems: 'center',
      gap: 14,
      backdropFilter: 'blur(12px)',
      overflow: 'hidden',
    }}>
      <div style={{
        position: 'absolute', top: 0, left: 0, right: 0, height: 2,
        background: `linear-gradient(90deg, transparent, ${color}, transparent)`,
        opacity: 0.7,
      }} />
      <svg width="68" height="68" viewBox="0 0 68 68" style={{ flexShrink: 0 }}>
        <circle cx="34" cy="34" r={radius} fill="none" stroke="rgba(148,163,184,0.06)" strokeWidth="5" />
        <circle
          cx="34" cy="34" r={radius} fill="none"
          stroke={color} strokeWidth="5"
          strokeDasharray={`${filled} ${circumference - filled}`}
          strokeDashoffset={circumference * 0.25}
          strokeLinecap="round"
          style={{ transition: 'stroke-dasharray 0.8s ease' }}
        />
        <text x="34" y="37" textAnchor="middle" fill={color} fontSize="14" fontWeight="800" fontFamily={MONO}>
          {wr.toFixed(0)}%
        </text>
      </svg>
      <div>
        <div style={{ fontSize: 10, color: '#64748b', fontWeight: 600, textTransform: 'uppercase', letterSpacing: '0.8px' }}>
          Win Rate
        </div>
        <div style={{ fontSize: 12, color: '#94a3b8', marginTop: 3, fontFamily: MONO }}>
          {trades} trades
        </div>
      </div>
    </div>
  )
}

// ── Equity Curve (larger, more detailed) ──────────────────────────────

function EquityCurve({ data }: { data: number[] }) {
  if (data.length < 2) return null

  const width = 480
  const height = 80
  const padding = 4

  const cumulative: number[] = []
  let sum = 0
  for (const d of data) {
    sum += d
    cumulative.push(sum)
  }

  const min = Math.min(...cumulative)
  const max = Math.max(...cumulative)
  const range = max - min || 1

  const points = cumulative.map((v, i) => {
    const x = padding + (i / (cumulative.length - 1)) * (width - padding * 2)
    const y = height - padding - ((v - min) / range) * (height - padding * 2)
    return `${x},${y}`
  }).join(' ')

  const lastVal = cumulative[cumulative.length - 1]
  const color = lastVal >= 0 ? '#4ade80' : '#f87171'

  return (
    <svg width="100%" height={height} viewBox={`0 0 ${width} ${height}`} preserveAspectRatio="none" style={{ display: 'block' }}>
      <defs>
        <linearGradient id="equityGrad" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor={color} stopOpacity="0.25" />
          <stop offset="100%" stopColor={color} stopOpacity="0" />
        </linearGradient>
      </defs>
      {/* Zero line */}
      {min < 0 && max > 0 && (
        <line
          x1={padding} x2={width - padding}
          y1={height - padding - ((0 - min) / range) * (height - padding * 2)}
          y2={height - padding - ((0 - min) / range) * (height - padding * 2)}
          stroke="rgba(148,163,184,0.15)" strokeWidth="1" strokeDasharray="4,4"
        />
      )}
      <polygon
        points={`${padding},${height} ${points} ${width - padding},${height}`}
        fill="url(#equityGrad)"
      />
      <polyline
        points={points}
        fill="none"
        stroke={color}
        strokeWidth="2"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      {/* End dot */}
      {cumulative.length > 0 && (() => {
        const lastX = padding + ((cumulative.length - 1) / (cumulative.length - 1)) * (width - padding * 2)
        const lastY = height - padding - ((cumulative[cumulative.length - 1] - min) / range) * (height - padding * 2)
        return <circle cx={lastX} cy={lastY} r="3" fill={color} />
      })()}
    </svg>
  )
}

// ── Streak Badge ──────────────────────────────────────────────────────

function StreakBadge({ streak }: { streak: number }) {
  if (streak === 0) return null
  const isWin = streak > 0
  const count = Math.abs(streak)
  const color = isWin ? '#4ade80' : '#f87171'
  const bg = isWin
    ? 'linear-gradient(135deg, rgba(74,222,128,0.12) 0%, rgba(74,222,128,0.04) 100%)'
    : 'linear-gradient(135deg, rgba(248,113,113,0.12) 0%, rgba(248,113,113,0.04) 100%)'

  return (
    <div style={{
      display: 'inline-flex', alignItems: 'center', gap: 6,
      padding: '8px 14px', borderRadius: 8,
      background: bg,
      border: '1px solid ' + (isWin ? 'rgba(74,222,128,0.2)' : 'rgba(248,113,113,0.2)'),
    }}>
      <span style={{ fontSize: 16 }}>{isWin ? '🔥' : '❄️'}</span>
      <span style={{ color, fontSize: 12, fontWeight: 800, fontFamily: MONO }}>
        {count} {isWin ? 'Win' : 'Loss'} Streak
      </span>
      <span style={{ fontSize: 10, color: '#64748b', fontFamily: SANS }}>
        {isWin ? '· Keep pushing' : '· Review & adapt'}
      </span>
    </div>
  )
}

// ── Completed Trade Row (table-style) ─────────────────────────────────

function CompletedTradeRow({ trade, onSelect }: { trade: RecentTrade; onSelect: () => void }) {
  const [hovered, setHovered] = useState(false)
  const pnl = trade.realized_pnl || 0
  const isWin = pnl >= 0
  const pnlColor = isWin ? '#4ade80' : '#f87171'
  const dirColor = trade.direction?.toUpperCase() === 'CALL' ? '#4ade80' : '#f87171'

  // P&L percentage — use DB-computed realized_pnl_pct (correct, instrument-aware)
  // Fallback: (exit - entry) / entry which is multiplier-independent
  const pnlPct = trade.realized_pnl_pct != null
    ? trade.realized_pnl_pct
    : (trade.entry_price && trade.exit_price && trade.entry_price > 0)
      ? ((trade.exit_price - trade.entry_price) / trade.entry_price) * 100
      : null

  return (
    <div
      onClick={onSelect}
      onMouseEnter={() => setHovered(true)}
      onMouseLeave={() => setHovered(false)}
      style={{
        display: 'grid',
        gridTemplateColumns: '1fr 80px 80px 80px 100px',
        alignItems: 'center',
        padding: '12px 16px',
        borderRadius: 8,
        background: hovered
          ? 'linear-gradient(145deg, rgba(30,41,59,0.8) 0%, rgba(15,23,42,0.9) 100%)'
          : 'rgba(15,23,42,0.4)',
        border: hovered
          ? '1px solid rgba(201,168,76,0.3)'
          : '1px solid rgba(148,163,184,0.05)',
        cursor: 'pointer',
        transition: 'all 0.15s ease',
        transform: hovered ? 'translateX(2px)' : 'none',
      }}
    >
      {/* Trade identity */}
      <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
        <div style={{
          width: 4, height: 28, borderRadius: 2,
          background: pnlColor,
          opacity: 0.8,
        }} />
        <TradeRefBadge tradeId={trade.trade_id} sessionTradeNum={trade.session_trade_num} />
        <span style={{
          color: dirColor, fontSize: 9, fontWeight: 800, fontFamily: MONO,
          padding: '2px 6px', borderRadius: 3,
          background: trade.direction?.toUpperCase() === 'CALL'
            ? 'rgba(74,222,128,0.08)' : 'rgba(248,113,113,0.08)',
        }}>
          {(trade.direction || '').toUpperCase() === 'CALL' ? '▲ CALL' : '▼ PUT'}
        </span>
        <span style={{ color: '#7dd3fc', fontSize: 11, fontWeight: 700, fontFamily: MONO }}>
          {trade.underlying_symbol}
        </span>
        <span style={{ fontSize: 9, color: '#475569', fontFamily: SANS }}>
          {trade.strategy_name}
        </span>
      </div>

      {/* Entry */}
      <div style={{ textAlign: 'right', fontFamily: MONO, fontSize: 11 }}>
        <span style={{ color: '#94a3b8' }}>
          ${trade.entry_price?.toFixed(2) ?? '—'}
        </span>
      </div>

      {/* Exit */}
      <div style={{ textAlign: 'right', fontFamily: MONO, fontSize: 11 }}>
        <span style={{ color: '#94a3b8' }}>
          ${trade.exit_price?.toFixed(2) ?? '—'}
        </span>
      </div>

      {/* P&L % */}
      <div style={{ textAlign: 'right', fontFamily: MONO, fontSize: 10 }}>
        {pnlPct != null ? (
          <span style={{ color: pnlColor, opacity: 0.8 }}>
            {pnlPct >= 0 ? '+' : ''}{pnlPct.toFixed(1)}%
          </span>
        ) : (
          <span style={{ color: '#334155' }}>—</span>
        )}
      </div>

      {/* P&L $ */}
      <div style={{ textAlign: 'right' }}>
        <span style={{
          color: pnlColor,
          fontSize: 13, fontWeight: 800, fontFamily: MONO,
          padding: '3px 8px', borderRadius: 5,
          background: isWin ? 'rgba(74,222,128,0.08)' : 'rgba(248,113,113,0.08)',
        }}>
          {isWin ? '+' : ''}{pnl.toFixed(2)}
        </span>
      </div>
    </div>
  )
}

// ── Trade Card (for non-completed trades) ─────────────────────────────

const STAGE_META: Record<string, { icon: string; label: string; color: string }> = {
  closed: { icon: '✅', label: 'Closed', color: '#4ade80' },
  sell_filled: { icon: '💵', label: 'Sold', color: '#4ade80' },
  buy_filled: { icon: '📈', label: 'Active', color: '#facc15' },
  monitoring: { icon: '👁', label: 'Monitoring', color: '#facc15' },
  sell_submitted: { icon: '📤', label: 'Selling', color: '#facc15' },
  buy_submitted: { icon: '📋', label: 'Buying', color: '#7dd3fc' },
  strategy_confirmed: { icon: '✅', label: 'Confirmed', color: '#22c55e' },
  hunter_confirmed: { icon: '✅', label: 'Confirmed (Legacy)', color: '#22c55e' },  // legacy
  strategy_pass: { icon: '✅', label: 'Strategy OK', color: '#4ade80' },
  strategy_fail: { icon: '🚫', label: 'Rejected', color: '#64748b' },
  hunter_rejected: { icon: '❌', label: 'Rejected (Legacy)', color: '#64748b' },  // legacy
  buy_rejected: { icon: '⛔', label: 'Order Rejected', color: '#f87171' },
  failed: { icon: '💥', label: 'Failed', color: '#64748b' },
  expired: { icon: '⏰', label: 'Expired', color: '#64748b' },
  scanner_signal: { icon: '📡', label: 'Signal', color: '#7dd3fc' },
  option_selected: { icon: '🎯', label: 'Option Found', color: '#a78bfa' },
  wealth_sized: { icon: '💰', label: 'Sized', color: '#c9a84c' },
}

function timeAgo(isoDate: string): string {
  const ms = Date.now() - new Date(isoDate).getTime()
  if (ms < 0) return 'just now'
  const sec = Math.floor(ms / 1000)
  if (sec < 60) return `${sec}s ago`
  const min = Math.floor(sec / 60)
  if (min < 60) return `${min}m ago`
  const hr = Math.floor(min / 60)
  if (hr < 24) return `${hr}h ago`
  const days = Math.floor(hr / 24)
  if (days === 1) return 'yesterday'
  return `${days}d ago`
}

function TradeCard({ trade, onSelect }: { trade: RecentTrade; onSelect: () => void }) {
  const [hovered, setHovered] = useState(false)
  const isClosed = trade.current_stage === 'closed' || trade.current_stage === 'sell_filled'
  const isRejection = ['strategy_fail', 'hunter_rejected', 'strategy_rejected', 'buy_rejected', 'failed', 'expired'].includes(trade.current_stage)
  const isActive = ['buy_filled', 'monitoring', 'sell_submitted', 'buy_submitted'].includes(trade.current_stage)
  const dirColor = trade.direction?.toUpperCase() === 'CALL' ? '#4ade80' : '#f87171'

  const stageMeta = STAGE_META[trade.current_stage] || { icon: '📋', label: trade.current_stage, color: '#64748b' }

  const borderLeftColor = isClosed
    ? ((trade.realized_pnl || 0) >= 0 ? '#4ade80' : '#f87171')
    : isActive ? '#facc15'
    : isRejection ? '#475569'
    : '#334155'

  return (
    <div
      onClick={onSelect}
      onMouseEnter={() => setHovered(true)}
      onMouseLeave={() => setHovered(false)}
      style={{
        position: 'relative',
        padding: '12px 14px 12px 18px',
        borderRadius: 8,
        background: hovered
          ? 'linear-gradient(145deg, rgba(30,41,59,0.9) 0%, rgba(15,23,42,0.95) 100%)'
          : isRejection
            ? 'rgba(15,23,42,0.3)'
            : 'rgba(15,23,42,0.5)',
        borderTop: hovered ? '1px solid rgba(201,168,76,0.3)' : '1px solid rgba(148,163,184,0.06)',
        borderRight: hovered ? '1px solid rgba(201,168,76,0.3)' : '1px solid rgba(148,163,184,0.06)',
        borderBottom: hovered ? '1px solid rgba(201,168,76,0.3)' : '1px solid rgba(148,163,184,0.06)',
        borderLeft: `3px solid ${borderLeftColor}`,
        cursor: 'pointer',
        transition: 'all 0.15s ease',
        transform: hovered ? 'translateX(2px)' : 'none',
        opacity: isRejection ? 0.7 : 1,
      }}
    >
      <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
          <TradeRefBadge tradeId={trade.trade_id} sessionTradeNum={trade.session_trade_num} />
          <span style={{
            color: dirColor, fontSize: 9, fontWeight: 800, fontFamily: MONO,
            padding: '2px 6px', borderRadius: 3,
            background: trade.direction?.toUpperCase() === 'CALL'
              ? 'rgba(74,222,128,0.08)' : 'rgba(248,113,113,0.08)',
          }}>
            {(trade.direction || '').toUpperCase() === 'CALL' ? '▲ CALL' : '▼ PUT'}
          </span>
          <span style={{ color: '#7dd3fc', fontSize: 11, fontWeight: 700, fontFamily: MONO }}>
            {trade.underlying_symbol}
          </span>
          <span style={{ fontSize: 9, color: '#475569', fontFamily: SANS }}>
            {trade.strategy_name}
          </span>
        </div>

        <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
          <span style={{ fontSize: 9, color: '#334155', fontFamily: MONO }}>
            {timeAgo(trade.created_at)}
          </span>
          {isClosed && trade.realized_pnl != null ? (
            <span style={{
              color: trade.realized_pnl >= 0 ? '#4ade80' : '#f87171',
              fontSize: 13, fontWeight: 800, fontFamily: MONO,
              padding: '2px 8px', borderRadius: 5,
              background: trade.realized_pnl >= 0
                ? 'rgba(74,222,128,0.08)' : 'rgba(248,113,113,0.08)',
            }}>
              {trade.realized_pnl >= 0 ? '+' : ''}{trade.realized_pnl.toFixed(2)}
            </span>
          ) : (
            <span style={{
              display: 'inline-flex', alignItems: 'center', gap: 3,
              color: stageMeta.color, fontSize: 9, fontWeight: 700, fontFamily: MONO,
              padding: '2px 7px', borderRadius: 4,
              background: `${stageMeta.color}0d`,
              border: `1px solid ${stageMeta.color}22`,
            }}>
              <span style={{ fontSize: 10 }}>{stageMeta.icon}</span>
              {stageMeta.label}
            </span>
          )}
        </div>
      </div>
    </div>
  )
}

// ── Summary Mini Card ─────────────────────────────────────────────────

function SummaryMini({ label, value, color }: { label: string; value: string; color: string }) {
  return (
    <div style={{
      display: 'flex', flexDirection: 'column', alignItems: 'center',
      padding: '10px 14px', borderRadius: 8,
      background: 'rgba(15,23,42,0.6)',
      border: '1px solid rgba(148,163,184,0.06)',
      minWidth: 80,
    }}>
      <span style={{ fontSize: 9, color: '#475569', fontWeight: 600, fontFamily: SANS, textTransform: 'uppercase', letterSpacing: '0.5px' }}>
        {label}
      </span>
      <span style={{ fontSize: 14, fontWeight: 800, color, fontFamily: MONO, marginTop: 3 }}>
        {value}
      </span>
    </div>
  )
}

// ══════════════════════════════════════════════════════════════════════
// Main Dashboard Component
// ══════════════════════════════════════════════════════════════════════

type ActivityFilter = 'all' | 'completed' | 'active' | 'rejected'

export function TradeStoryDashboard({ onSelectTrade }: { onSelectTrade: (tradeId: string) => void }) {
  const [stats, setStats] = useState<DashboardStats | null>(null)
  const [loading, setLoading] = useState(true)
  const [activityFilter, setActivityFilter] = useState<ActivityFilter>('completed')

  // Auto-select the best default filter based on what data exists
  useEffect(() => {
    if (!stats) return
    const completed = stats.recent_trades.filter(t =>
      (t.current_stage === 'closed' || t.current_stage === 'sell_filled') &&
      t.entry_price != null && t.exit_price != null && t.realized_pnl != null
    )
    const active = stats.recent_trades.filter(t =>
      ['buy_filled', 'monitoring', 'sell_submitted', 'buy_submitted', 'buy_ready',
       'stop_stage_1', 'stop_stage_2', 'strategy_confirmed', 'hunter_confirmed', 'option_selected', 'wealth_sized'].includes(t.current_stage)
    )
    if (completed.length > 0) setActivityFilter('completed')
    else if (active.length > 0) setActivityFilter('active')
    else setActivityFilter('completed')  // Stay on completed — shows clean empty state, not rejected noise
  }, [stats])

  const fetchDashboard = useCallback(async () => {
    try {
      // Fetch recent activity — server limit is 100. Closed trades from today
      // will be in this batch (sorted by created_at DESC, mixed with rejections).
      // The stage=closed filter with larger limits can timeout due to V2 context
      // lookups, so we rely on the general endpoint + client-side filtering.
      const res = await fetch('/api/trades?limit=100&offset=0')

      let trades: RecentTrade[] = []

      if (res.ok) {
        const json = await res.json()
        trades = json.trades || []
      }

      const today = new Date().toISOString().slice(0, 10)
      const weekAgo = new Date(Date.now() - 7 * 86400000).toISOString().slice(0, 10)

      const closedTrades = trades.filter(t =>
        t.current_stage === 'closed' || t.current_stage === 'sell_filled'
      )

      const todayTrades = closedTrades.filter(t => t.session_date === today)
      const weekTrades = closedTrades.filter(t => t.session_date >= weekAgo)

      const todayWins = todayTrades.filter(t => (t.realized_pnl || 0) >= 0).length
      const todayLosses = todayTrades.filter(t => (t.realized_pnl || 0) < 0).length
      const todayPnl = todayTrades.reduce((sum, t) => sum + (t.realized_pnl || 0), 0)

      const weekWins = weekTrades.filter(t => (t.realized_pnl || 0) >= 0).length
      const weekPnl = weekTrades.reduce((sum, t) => sum + (t.realized_pnl || 0), 0)

      const allWithPnl = closedTrades.filter(t => t.realized_pnl != null)
      const overallWr = allWithPnl.length > 0
        ? (allWithPnl.filter(t => (t.realized_pnl || 0) >= 0).length / allWithPnl.length) * 100
        : 0

      const avgPnl = allWithPnl.length > 0
        ? allWithPnl.reduce((s, t) => s + (t.realized_pnl || 0), 0) / allWithPnl.length
        : 0

      const bestPnl = allWithPnl.length > 0
        ? Math.max(...allWithPnl.map(t => t.realized_pnl || 0))
        : 0
      const worstPnl = allWithPnl.length > 0
        ? Math.min(...allWithPnl.map(t => t.realized_pnl || 0))
        : 0

      // Current streak
      let streak = 0
      for (const t of allWithPnl) {
        if (streak === 0) {
          streak = (t.realized_pnl || 0) >= 0 ? 1 : -1
        } else if (streak > 0 && (t.realized_pnl || 0) >= 0) {
          streak++
        } else if (streak < 0 && (t.realized_pnl || 0) < 0) {
          streak--
        } else {
          break
        }
      }

      const pnlSeries = [...allWithPnl].reverse().map(t => t.realized_pnl || 0)

      setStats({
        today_trades: todayTrades.length,
        today_wins: todayWins,
        today_losses: todayLosses,
        today_pnl: todayPnl,
        week_trades: weekTrades.length,
        week_wins: weekWins,
        week_pnl: weekPnl,
        overall_wr: overallWr,
        avg_pnl: avgPnl,
        best_trade_pnl: bestPnl,
        worst_trade_pnl: worstPnl,
        current_streak: streak,
        recent_trades: trades,
        pnl_series: pnlSeries,
      })
    } catch {
      setStats(null)
    } finally {
      setLoading(false)
    }
  }, [])

  useEffect(() => { fetchDashboard() }, [fetchDashboard])

  // Filtered trades
  const filteredTrades = useMemo(() => {
    if (!stats) return []
    return stats.recent_trades.filter(t => {
      if (activityFilter === 'completed') {
        return (
          (t.current_stage === 'closed' || t.current_stage === 'sell_filled') &&
          t.entry_price != null && t.exit_price != null && t.realized_pnl != null
        )
      }
      if (activityFilter === 'active') {
        return ['buy_filled', 'monitoring', 'sell_submitted', 'buy_submitted', 'buy_ready',
                'stop_stage_1', 'stop_stage_2', 'strategy_confirmed', 'hunter_confirmed', 'option_selected', 'wealth_sized'].includes(t.current_stage)
      }
      if (activityFilter === 'rejected') {
        return ['strategy_fail', 'hunter_rejected', 'buy_rejected', 'failed', 'expired'].includes(t.current_stage)
      }
      return true
    })
  }, [stats, activityFilter])

  // Completed trades summary
  const completedSummary = useMemo(() => {
    if (!stats) return { count: 0, wins: 0, losses: 0, totalPnl: 0 }
    const completed = stats.recent_trades.filter(t =>
      (t.current_stage === 'closed' || t.current_stage === 'sell_filled') &&
      t.entry_price != null && t.exit_price != null && t.realized_pnl != null
    )
    return {
      count: completed.length,
      wins: completed.filter(t => (t.realized_pnl || 0) >= 0).length,
      losses: completed.filter(t => (t.realized_pnl || 0) < 0).length,
      totalPnl: completed.reduce((s, t) => s + (t.realized_pnl || 0), 0),
    }
  }, [stats])

  if (loading) {
    return (
      <div style={{
        display: 'flex', alignItems: 'center', justifyContent: 'center',
        padding: 60, color: '#64748b', fontSize: 12, fontFamily: SANS,
      }}>
        <div style={{
          width: 18, height: 18, borderRadius: '50%',
          border: '2px solid rgba(201,168,76,0.3)',
          borderTopColor: '#c9a84c',
          animation: 'spin 0.8s linear infinite',
          marginRight: 12,
        }} />
        Loading your trading dashboard...
        <style>{`@keyframes spin { to { transform: rotate(360deg) } }`}</style>
      </div>
    )
  }

  if (!stats || stats.recent_trades.length === 0) {
    return (
      <div style={{
        padding: 60, textAlign: 'center',
        background: 'linear-gradient(145deg, rgba(15,23,42,0.8) 0%, rgba(30,41,59,0.4) 100%)',
        borderRadius: 16, border: '1px solid rgba(148,163,184,0.06)',
      }}>
        <div style={{ fontSize: 48, marginBottom: 14, opacity: 0.8 }}>📊</div>
        <div style={{ fontSize: 16, fontWeight: 700, color: '#94a3b8', fontFamily: SANS }}>
          Your Trading Dashboard
        </div>
        <div style={{ fontSize: 12, color: '#475569', marginTop: 8, maxWidth: 360, margin: '8px auto 0' }}>
          Trades will appear here with full execution stories, P&L analytics, and performance insights once the system starts executing.
        </div>
      </div>
    )
  }

  // Determine if we have meaningful P&L data
  const hasCompletedTrades = completedSummary.count > 0
  const totalTradeCount = stats.recent_trades.length
  const activeCount = stats.recent_trades.filter(t => ['buy_filled', 'monitoring', 'sell_submitted', 'buy_submitted', 'buy_ready', 'stop_stage_1', 'stop_stage_2', 'strategy_confirmed', 'hunter_confirmed', 'option_selected', 'wealth_sized'].includes(t.current_stage)).length
  const rejectedCount = stats.recent_trades.filter(t => ['strategy_fail', 'hunter_rejected', 'buy_rejected', 'failed', 'expired'].includes(t.current_stage)).length
  const signalCount = stats.recent_trades.filter(t => t.current_stage === 'scanner_signal' || t.current_stage === 'strategy_pass').length

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 16 }}>

      {/* ═══ Hero Stats Row ═══ */}
      <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(160px, 1fr))', gap: 10 }}>
        {hasCompletedTrades ? (
          <>
            <GlassStatCard
              label="Today P&L"
              value={`${stats.today_pnl >= 0 ? '+' : ''}$${stats.today_pnl.toFixed(2)}`}
              subtext={`${stats.today_wins}W · ${stats.today_losses}L · ${stats.today_trades} trades`}
              accent={stats.today_pnl >= 0 ? '#4ade80' : '#f87171'}
              icon="💰"
            />
            <GlassStatCard
              label="7-Day P&L"
              value={`${stats.week_pnl >= 0 ? '+' : ''}$${stats.week_pnl.toFixed(2)}`}
              subtext={`${stats.week_wins}W · ${stats.week_trades - stats.week_wins}L`}
              accent={stats.week_pnl >= 0 ? '#4ade80' : '#f87171'}
              icon="📈"
            />
            <WinRateRing
              wr={stats.overall_wr}
              trades={completedSummary.count}
            />
            <GlassStatCard
              label="Avg Trade"
              value={`${stats.avg_pnl >= 0 ? '+' : ''}$${stats.avg_pnl.toFixed(2)}`}
              subtext={`Best +$${stats.best_trade_pnl.toFixed(2)} · Worst $${stats.worst_trade_pnl.toFixed(2)}`}
              accent={stats.avg_pnl >= 0 ? '#4ade80' : '#f87171'}
              icon="⚡"
            />
          </>
        ) : (
          <>
            <GlassStatCard
              label="Total Signals"
              value={`${totalTradeCount}`}
              subtext={`Pipeline activity today`}
              accent="#a78bfa"
              icon="📡"
            />
            <GlassStatCard
              label="Active"
              value={`${activeCount}`}
              subtext={activeCount > 0 ? 'Trades in execution' : 'No live positions'}
              accent={activeCount > 0 ? '#fbbf24' : '#475569'}
              icon="⚡"
            />
            <GlassStatCard
              label="Rejected"
              value={`${rejectedCount}`}
              subtext={rejectedCount > 0 ? 'Strategy/Hunter filtered' : 'Clean pass-through'}
              accent={rejectedCount > 0 ? '#94a3b8' : '#4ade80'}
              icon="🛡"
            />
            <GlassStatCard
              label="Pipeline"
              value={`${signalCount}`}
              subtext="Signals in evaluation"
              accent="#60a5fa"
              icon="🔬"
            />
          </>
        )}
      </div>

      {/* ═══ Pipeline Funnel + Conversion (when no completed trades) ═══ */}
      {!hasCompletedTrades && totalTradeCount > 0 && (() => {
        // Pipeline funnel: count how many trades reached or passed each stage
        // A trade "reached" a stage if its current_stage is at or beyond that stage in the pipeline
        const PIPELINE_ORDER = [
          'scanner_signal',
          'strategy_pass', 'strategy_fail',
          'hunter_confirmed', 'hunter_rejected',
          'option_selected',
          'wealth_sized',
          'buy_submitted', 'buy_ready', 'buy_filled', 'buy_rejected',
          'monitoring', 'sell_submitted', 'sell_filled',
          'stop_stage_1', 'stop_stage_2', 'stop_triggered', 'target_hit',
          'manual_intervention', 'emergency_close', 'emergency_closing',
          'closed', 'failed', 'expired',
        ]

        function stageOrderIndex(stage: string): number {
          const idx = PIPELINE_ORDER.indexOf(stage)
          return idx >= 0 ? idx : -1
        }

        // Count trades that REACHED each pipeline milestone
        // "Reached strategy" = got past scanner_signal (current_stage != scanner_signal)
        // "Passed strategy" = didn't fail at strategy (not strategy_fail)
        // "Passed hunter" = got confirmed by hunter (not hunter_rejected, and past hunter stage)
        const allTrades = stats.recent_trades

        // Total signals entering the pipeline
        const totalIn = allTrades.length

        // Reached strategy evaluation (made it past scanner_signal)
        const strategyReached = allTrades.filter(t =>
          t.current_stage !== 'scanner_signal'
        ).length

        // Passed strategy (not rejected by strategy)
        const strategyPassed = allTrades.filter(t => {
          const idx = stageOrderIndex(t.current_stage)
          // Past strategy_pass and not failed at strategy
          return t.current_stage !== 'scanner_signal' &&
                 t.current_stage !== 'strategy_fail' &&
                 idx >= stageOrderIndex('strategy_pass')
        }).length

        // Passed hunter (confirmed, not rejected)
        const hunterPassed = allTrades.filter(t => {
          const idx = stageOrderIndex(t.current_stage)
          return t.current_stage !== 'scanner_signal' &&
                 t.current_stage !== 'strategy_fail' &&
                 t.current_stage !== 'hunter_rejected' &&
                 idx >= stageOrderIndex('hunter_confirmed')
        }).length

        // Reached order stage (buy_submitted+)
        const reachedOrder = allTrades.filter(t =>
          ['buy_submitted', 'buy_ready', 'buy_filled', 'buy_rejected',
           'sell_submitted', 'sell_filled', 'monitoring', 'closed',
           'stop_stage_1', 'stop_stage_2', 'stop_triggered', 'target_hit',
           'manual_intervention', 'emergency_close', 'emergency_closing',
           'failed'].includes(t.current_stage)
        ).length

        // Actually filled (buy went through)
        const filled = allTrades.filter(t =>
          ['buy_filled', 'sell_submitted', 'sell_filled', 'monitoring', 'closed',
           'stop_stage_1', 'stop_stage_2', 'stop_triggered', 'target_hit',
           'manual_intervention', 'emergency_close', 'emergency_closing'].includes(t.current_stage)
        ).length

        const funnel = [
          { label: 'Signals In', value: totalIn, color: '#a78bfa' },
          { label: 'Strategy Pass', value: strategyPassed, color: '#8b5cf6' },
          { label: 'Hunter Pass', value: hunterPassed, color: '#fbbf24' },
          { label: 'Order Placed', value: reachedOrder, color: '#22d3ee' },
          { label: 'Filled', value: filled, color: '#4ade80' },
        ]
        const maxVal = Math.max(...funnel.map(f => f.value), 1)

        // Current stage distribution for "Currently at" badges
        const stages = [
          { key: 'scanner', label: 'Scanner Signal', icon: '📡', color: '#a78bfa', count: allTrades.filter(t => t.current_stage === 'scanner_signal').length },
          { key: 'strategy', label: 'Strategy', icon: '🧠', color: '#8b5cf6', count: allTrades.filter(t => ['strategy_pass', 'strategy_fail'].includes(t.current_stage)).length },
          { key: 'hunter', label: 'Hunter', icon: '🏹', color: '#fbbf24', count: allTrades.filter(t => ['hunter_confirmed', 'hunter_rejected'].includes(t.current_stage)).length },
          { key: 'option', label: 'Option', icon: '🎯', color: '#22d3ee', count: allTrades.filter(t => ['option_selected', 'wealth_sized'].includes(t.current_stage)).length },
          { key: 'order', label: 'Order', icon: '⚡', color: '#c9a84c', count: allTrades.filter(t => ['buy_submitted', 'buy_filled', 'sell_submitted', 'sell_filled', 'monitoring', 'closed'].includes(t.current_stage)).length },
        ]

        return (
          <div style={{
            padding: '16px 20px', borderRadius: 14,
            background: 'linear-gradient(145deg, rgba(15,23,42,0.95) 0%, rgba(30,41,59,0.6) 100%)',
            border: '1px solid rgba(148,163,184,0.06)',
          }}>
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 14 }}>
              <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                <span style={{ fontSize: 13 }}>🔬</span>
                <span style={{ fontSize: 10, color: '#c9a84c', fontWeight: 800, letterSpacing: '0.8px', textTransform: 'uppercase', fontFamily: SANS }}>
                  Pipeline Conversion Funnel
                </span>
              </div>
              <span style={{ fontSize: 9, color: '#475569', fontFamily: MONO }}>
                {totalIn} signals → {filled} filled ({totalIn > 0 ? ((filled / totalIn) * 100).toFixed(0) : 0}% conversion)
              </span>
            </div>

            {/* Funnel bars */}
            <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
              {funnel.map((step, i) => {
                const width = maxVal > 0 ? (step.value / maxVal) * 100 : 0
                const dropoff = i > 0 && funnel[i - 1].value > 0
                  ? ((funnel[i - 1].value - step.value) / funnel[i - 1].value * 100).toFixed(0)
                  : null
                return (
                  <div key={step.label} style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
                    <div style={{ width: 90, fontSize: 10, color: '#7b8ba8', fontWeight: 700, textAlign: 'right', fontFamily: SANS }}>
                      {step.label}
                    </div>
                    <div style={{ flex: 1, position: 'relative', height: 22 }}>
                      <div style={{
                        position: 'absolute', top: 0, left: 0, right: 0, bottom: 0,
                        background: 'rgba(148,163,184,0.04)',
                        borderRadius: 4,
                      }} />
                      <div style={{
                        position: 'absolute', top: 0, left: 0, bottom: 0,
                        width: `${Math.max(width, step.value > 0 ? 2 : 0)}%`,
                        background: `linear-gradient(90deg, ${step.color}33, ${step.color}18)`,
                        borderRadius: 4,
                        borderLeft: `3px solid ${step.color}`,
                        transition: 'width 0.6s ease',
                      }} />
                      <div style={{
                        position: 'absolute', top: 0, left: 8, bottom: 0,
                        display: 'flex', alignItems: 'center',
                        fontSize: 11, fontWeight: 900, color: step.color, fontFamily: MONO,
                      }}>
                        {step.value}
                      </div>
                    </div>
                    <div style={{ width: 50, textAlign: 'right' }}>
                      {dropoff && Number(dropoff) > 0 ? (
                        <span style={{ fontSize: 9, color: '#f87171', fontWeight: 700, fontFamily: MONO }}>
                          −{dropoff}%
                        </span>
                      ) : i === 0 ? (
                        <span style={{ fontSize: 9, color: '#475569' }}>—</span>
                      ) : (
                        <span style={{ fontSize: 9, color: '#4ade80', fontWeight: 700, fontFamily: MONO }}>0%</span>
                      )}
                    </div>
                  </div>
                )
              })}
            </div>

            {/* Stage distribution mini-badges */}
            {stages.some(s => s.count > 0) && (
              <div style={{
                display: 'flex', gap: 6, flexWrap: 'wrap', marginTop: 12,
                paddingTop: 10, borderTop: '1px solid rgba(148,163,184,0.06)',
              }}>
                <span style={{ fontSize: 9, color: '#475569', fontWeight: 600, fontFamily: SANS, alignSelf: 'center' }}>
                  Currently at:
                </span>
                {stages.filter(s => s.count > 0).map(s => (
                  <span key={s.key} style={{
                    display: 'inline-flex', alignItems: 'center', gap: 4,
                    padding: '3px 8px', borderRadius: 5,
                    background: `${s.color}10`, border: `1px solid ${s.color}25`,
                    fontSize: 9, fontWeight: 700, color: s.color, fontFamily: MONO,
                  }}>
                    <span style={{ fontSize: 10 }}>{s.icon}</span>
                    {s.count}
                  </span>
                ))}
              </div>
            )}
          </div>
        )
      })()}

      {/* ═══ Equity Curve + Streak Row (only if we have completed trades) ═══ */}
      {hasCompletedTrades && (
      <div style={{
        display: 'grid',
        gridTemplateColumns: stats.current_streak !== 0 ? '1fr auto' : '1fr',
        gap: 10, alignItems: 'stretch',
      }}>
        {stats.pnl_series.length >= 3 && (
          <div style={{
            padding: '14px 18px', borderRadius: 14,
            background: 'linear-gradient(145deg, rgba(15,23,42,0.95) 0%, rgba(30,41,59,0.6) 100%)',
            border: '1px solid rgba(148,163,184,0.06)',
          }}>
            <div style={{
              display: 'flex', justifyContent: 'space-between', alignItems: 'center',
              marginBottom: 10,
            }}>
              <span style={{
                fontSize: 10, color: '#64748b', fontWeight: 600, fontFamily: SANS,
                textTransform: 'uppercase', letterSpacing: '0.8px',
              }}>
                Equity Curve ({stats.pnl_series.length} Completed Trades)
              </span>
              <span style={{
                fontSize: 11, fontWeight: 800, fontFamily: MONO,
                color: stats.pnl_series.reduce((a, b) => a + b, 0) >= 0 ? '#4ade80' : '#f87171',
              }}>
                {stats.pnl_series.reduce((a, b) => a + b, 0) >= 0 ? '+' : ''}
                ${stats.pnl_series.reduce((a, b) => a + b, 0).toFixed(2)}
              </span>
            </div>
            <EquityCurve data={stats.pnl_series} />
          </div>
        )}

        {stats.current_streak !== 0 && (
          <div style={{ display: 'flex', alignItems: 'center' }}>
            <StreakBadge streak={stats.current_streak} />
          </div>
        )}
      </div>
      )}

      {/* ═══ Trade Activity Section ═══ */}
      <div style={{
        borderRadius: 14,
        background: 'linear-gradient(145deg, rgba(15,23,42,0.6) 0%, rgba(30,41,59,0.3) 100%)',
        border: '1px solid rgba(148,163,184,0.06)',
        overflow: 'hidden',
      }}>
        {/* Section header with filter tabs */}
        <div style={{
          display: 'flex', justifyContent: 'space-between', alignItems: 'center',
          padding: '14px 18px',
          borderBottom: '1px solid rgba(148,163,184,0.06)',
          background: 'rgba(15,23,42,0.4)',
        }}>
          {/* Filter tabs */}
          <div style={{ display: 'flex', gap: 2, background: 'rgba(15,23,42,0.6)', borderRadius: 8, padding: 3 }}>
            {([
              { key: 'completed', label: 'Completed', count: completedSummary.count },
              { key: 'active', label: 'Active', count: stats.recent_trades.filter(t => ['buy_filled', 'monitoring', 'sell_submitted', 'buy_submitted', 'buy_ready', 'stop_stage_1', 'stop_stage_2', 'strategy_confirmed', 'hunter_confirmed', 'option_selected', 'wealth_sized'].includes(t.current_stage)).length },
              { key: 'rejected', label: 'Rejected', count: stats.recent_trades.filter(t => ['strategy_fail', 'hunter_rejected', 'buy_rejected', 'failed', 'expired'].includes(t.current_stage)).length },
              { key: 'all', label: 'All', count: stats.recent_trades.length },
            ] as { key: ActivityFilter; label: string; count: number }[]).map(f => {
              const isActive = activityFilter === f.key
              return (
                <button
                  key={f.key}
                  onClick={() => setActivityFilter(f.key)}
                  style={{
                    display: 'inline-flex', alignItems: 'center', gap: 5,
                    padding: '6px 12px', borderRadius: 6,
                    fontSize: 11, fontWeight: isActive ? 700 : 500, fontFamily: SANS,
                    cursor: 'pointer',
                    border: 'none',
                    background: isActive
                      ? 'linear-gradient(135deg, rgba(201,168,76,0.15) 0%, rgba(201,168,76,0.05) 100%)'
                      : 'transparent',
                    color: isActive ? '#c9a84c' : '#64748b',
                    transition: 'all 0.15s ease',
                  }}
                >
                  {f.label}
                  <span style={{
                    fontSize: 9, fontWeight: 700, fontFamily: MONO,
                    padding: '1px 5px', borderRadius: 8,
                    background: isActive ? 'rgba(201,168,76,0.15)' : 'rgba(148,163,184,0.08)',
                    color: isActive ? '#c9a84c' : '#475569',
                  }}>
                    {f.count}
                  </span>
                </button>
              )
            })}
          </div>

          <span style={{ fontSize: 10, color: '#334155', fontFamily: SANS }}>
            Click any trade for full story →
          </span>
        </div>

        {/* Completed trades summary bar */}
        {activityFilter === 'completed' && completedSummary.count > 0 && (
          <div style={{
            display: 'flex', gap: 8, padding: '12px 18px',
            borderBottom: '1px solid rgba(148,163,184,0.04)',
            background: 'rgba(15,23,42,0.3)',
          }}>
            <SummaryMini
              label="Total"
              value={`${completedSummary.count}`}
              color="#94a3b8"
            />
            <SummaryMini
              label="Wins"
              value={`${completedSummary.wins}`}
              color="#4ade80"
            />
            <SummaryMini
              label="Losses"
              value={`${completedSummary.losses}`}
              color="#f87171"
            />
            <SummaryMini
              label="Net P&L"
              value={`${completedSummary.totalPnl >= 0 ? '+' : ''}$${completedSummary.totalPnl.toFixed(0)}`}
              color={completedSummary.totalPnl >= 0 ? '#4ade80' : '#f87171'}
            />
            <SummaryMini
              label="Win Rate"
              value={`${completedSummary.count > 0 ? ((completedSummary.wins / completedSummary.count) * 100).toFixed(0) : 0}%`}
              color={completedSummary.wins >= completedSummary.losses ? '#4ade80' : '#f87171'}
            />
          </div>
        )}

        {/* Table header for completed view */}
        {activityFilter === 'completed' && filteredTrades.length > 0 && (
          <div style={{
            display: 'grid',
            gridTemplateColumns: '1fr 80px 80px 80px 100px',
            padding: '8px 16px',
            borderBottom: '1px solid rgba(148,163,184,0.04)',
          }}>
            <span style={{ fontSize: 9, color: '#334155', fontWeight: 600, fontFamily: SANS, textTransform: 'uppercase' }}>
              Trade
            </span>
            <span style={{ fontSize: 9, color: '#334155', fontWeight: 600, fontFamily: SANS, textTransform: 'uppercase', textAlign: 'right' }}>
              Entry
            </span>
            <span style={{ fontSize: 9, color: '#334155', fontWeight: 600, fontFamily: SANS, textTransform: 'uppercase', textAlign: 'right' }}>
              Exit
            </span>
            <span style={{ fontSize: 9, color: '#334155', fontWeight: 600, fontFamily: SANS, textTransform: 'uppercase', textAlign: 'right' }}>
              Return
            </span>
            <span style={{ fontSize: 9, color: '#334155', fontWeight: 600, fontFamily: SANS, textTransform: 'uppercase', textAlign: 'right' }}>
              P&L
            </span>
          </div>
        )}

        {/* Trade list */}
        <div style={{ display: 'flex', flexDirection: 'column', gap: 4, padding: '8px 10px', maxHeight: 420, overflowY: 'auto' }}>
          {filteredTrades.length > 0 ? (
            activityFilter === 'completed' ? (
              filteredTrades.map(t => (
                <CompletedTradeRow
                  key={t.trade_id}
                  trade={t}
                  onSelect={() => onSelectTrade(t.trade_id)}
                />
              ))
            ) : (
              filteredTrades.map(t => (
                <TradeCard
                  key={t.trade_id}
                  trade={t}
                  onSelect={() => onSelectTrade(t.trade_id)}
                />
              ))
            )
          ) : (
            <div style={{
              padding: '28px 16px', textAlign: 'center', borderRadius: 8,
            }}>
              <div style={{ fontSize: 28, marginBottom: 8, opacity: 0.5 }}>
                {activityFilter === 'completed' ? '📊' : activityFilter === 'active' ? '⏳' : activityFilter === 'rejected' ? '🚫' : '📋'}
              </div>
              <span style={{ fontSize: 12, color: '#64748b', fontWeight: 600, fontFamily: SANS }}>
                {activityFilter === 'completed'
                  ? 'No completed trades yet today'
                  : activityFilter === 'active'
                  ? 'No active trades right now'
                  : activityFilter === 'rejected'
                  ? `${rejectedCount} signals filtered by Strategy/Hunter rules`
                  : 'No trades found'}
              </span>
              {activityFilter === 'completed' && (
                <div style={{ fontSize: 10, color: '#475569', marginTop: 6, fontFamily: SANS }}>
                  Completed trades (buy → fill → sell → close) will appear here with full P&L breakdown
                </div>
              )}
            </div>
          )}
        </div>
      </div>

      {/* ═══ Quick Actions ═══ */}
      <div style={{
        display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 8,
      }}>
        <div
          onClick={() => {
            window.history.replaceState(null, '', '#trade-center?tab=trades')
            window.dispatchEvent(new HashChangeEvent('hashchange'))
          }}
          style={{
            padding: '14px 18px', borderRadius: 10, cursor: 'pointer',
            background: 'linear-gradient(135deg, rgba(201,168,76,0.06) 0%, rgba(201,168,76,0.02) 100%)',
            border: '1px solid rgba(201,168,76,0.12)',
            transition: 'all 0.2s ease',
          }}
          onMouseEnter={e => { (e.currentTarget as HTMLElement).style.borderColor = 'rgba(201,168,76,0.4)' }}
          onMouseLeave={e => { (e.currentTarget as HTMLElement).style.borderColor = 'rgba(201,168,76,0.12)' }}
        >
          <div style={{ fontSize: 11, fontWeight: 700, color: '#c9a84c', fontFamily: SANS }}>
            📋 Full Trade List
          </div>
          <div style={{ fontSize: 10, color: '#64748b', marginTop: 3 }}>
            Filter, sort, and browse all trades
          </div>
        </div>
        <div
          onClick={() => {
            window.history.replaceState(null, '', '#trade-center?tab=compare')
            window.dispatchEvent(new HashChangeEvent('hashchange'))
          }}
          style={{
            padding: '14px 18px', borderRadius: 10, cursor: 'pointer',
            background: 'linear-gradient(135deg, rgba(125,211,252,0.06) 0%, rgba(125,211,252,0.02) 100%)',
            border: '1px solid rgba(125,211,252,0.12)',
            transition: 'all 0.2s ease',
          }}
          onMouseEnter={e => { (e.currentTarget as HTMLElement).style.borderColor = 'rgba(125,211,252,0.4)' }}
          onMouseLeave={e => { (e.currentTarget as HTMLElement).style.borderColor = 'rgba(125,211,252,0.12)' }}
        >
          <div style={{ fontSize: 11, fontWeight: 700, color: '#7dd3fc', fontFamily: SANS }}>
            ⚖️ Compare Trades
          </div>
          <div style={{ fontSize: 10, color: '#64748b', marginTop: 3 }}>
            Side-by-side execution analysis
          </div>
        </div>
      </div>
    </div>
  )
}
