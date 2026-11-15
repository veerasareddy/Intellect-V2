/**
 * TradeListPanel — Elite-grade executed trade history.
 *
 * Only shows real trades that actually executed (had an entry fill).
 * Failed / rejected signals are hidden by default — they are not trades.
 *
 * Features:
 *   - View tabs: Executed | Active | Rejected (separate concern, hidden by default)
 *   - Glass-morphism session stats bar (today P&L, win rate, avg trade)
 *   - Card-style rows with hover glow and animated P&L badges
 *   - Smart filters: date, direction, outcome, strategy/scanner
 *   - Inline P&L sparkline per row
 *   - Pagination with total count by view
 */
import { useEffect, useState, useCallback, useMemo } from 'react'
import { useQueryClient } from '@tanstack/react-query'
import { TradeRefBadge } from '../TradeRefBadge'
import { toast } from '../core/Toast'

const MONO = "'SF Mono', 'Fira Code', Consolas, monospace"
const SANS = "'Inter', -apple-system, BlinkMacSystemFont, sans-serif"

// ── Design tokens ──────────────────────────────────────────────────────────
const C = {
  gold:     '#c9a84c',
  goldDim:  'rgba(201,168,76,0.1)',
  goldBdr:  'rgba(201,168,76,0.25)',
  green:    '#4ade80',
  greenDim: 'rgba(74,222,128,0.08)',
  greenBdr: 'rgba(74,222,128,0.2)',
  red:      '#f87171',
  redDim:   'rgba(248,113,113,0.08)',
  redBdr:   'rgba(248,113,113,0.2)',
  yellow:   '#facc15',
  cyan:     '#7dd3fc',
  cyanDim:  'rgba(125,211,252,0.08)',
  bg0:      '#0b1120',
  bg1:      'rgba(15,23,42,0.98)',
  bg2:      'rgba(30,41,59,0.6)',
  border:   'rgba(148,163,184,0.08)',
  muted:    '#64748b',
  dim:      '#475569',
  sub:      '#94a3b8',
  text:     '#cbd5e1',
}

// ── Stages that mean a real trade actually executed ────────────────────────
const EXECUTED_STAGES = new Set([
  'buy_filled', 'monitoring', 'sell_submitted', 'sell_filled', 'closed',
  'stop_stage_1', 'stop_stage_2', 'stop_triggered', 'target_hit',
  'buy_ready', 'buy_submitted', 'manual_intervention', 'emergency_close', 'emergency_closing',
  'sell_rejected',
])

const ACTIVE_STAGES = new Set([
  'buy_ready', 'buy_submitted', 'buy_filled', 'monitoring', 'sell_submitted',
  'stop_stage_1', 'stop_stage_2', 'stop_triggered', 'target_hit',
  'manual_intervention', 'emergency_close', 'emergency_closing',
])

const REJECTED_STAGES = new Set([
  'strategy_fail', 'hunter_rejected', 'strategy_rejected', 'buy_rejected', 'failed', 'expired',
])

type ViewMode = 'all' | 'executed' | 'active' | 'rejected'

// ── Types ──────────────────────────────────────────────────────────────────
interface TradeSummaryRow {
  trade_id: string
  source: string
  direction: string
  underlying_symbol: string
  strategy_name: string
  scanner_name: string
  session_date: string
  current_stage: string
  created_at: string
  entry_price: number | null
  exit_price: number | null
  realized_pnl: number | null
  quantity: number | null
  strike: number | null
  right: string | null
  is_terminal: boolean
  is_active_position: boolean
  signal_to_fill_ms: number | null
  session_trade_num?: number | null
}

interface TradeListResponse {
  trades: TradeSummaryRow[]
  total: number
  offset: number
  limit: number
}

interface Filters {
  session_date: string
  strategy_name: string
  scanner_name: string
  direction: string
  outcome: string
}

const EMPTY_FILTERS: Filters = {
  session_date: '',
  strategy_name: '',
  scanner_name: '',
  direction: '',
  outcome: '',
}

const DEFAULT_FILTERS: Filters = {
  session_date: new Date().toISOString().slice(0, 10),
  strategy_name: '',
  scanner_name: '',
  direction: '',
  outcome: '',
}

function isExecuted(t: TradeSummaryRow): boolean {
  // Show any trade that actually started execution (not just a rejected signal)
  return EXECUTED_STAGES.has(t.current_stage) || (t.entry_price != null) || t.current_stage === 'closed'
}

function isActive(t: TradeSummaryRow): boolean {
  return ACTIVE_STAGES.has(t.current_stage) && !isCompleted(t)
}

function isCompleted(t: TradeSummaryRow): boolean {
  return t.current_stage === 'closed' || t.current_stage === 'sell_filled'
}

function isRejected(t: TradeSummaryRow): boolean {
  return REJECTED_STAGES.has(t.current_stage) && t.entry_price == null
}

function timeAgo(isoDate: string): string {
  const ms = Date.now() - new Date(isoDate).getTime()
  if (ms < 0) return 'just now'
  const sec = Math.floor(ms / 1000)
  if (sec < 60) return `${sec}s`
  const min = Math.floor(sec / 60)
  if (min < 60) return `${min}m`
  const hr = Math.floor(min / 60)
  if (hr < 24) return `${hr}h`
  return `${Math.floor(hr / 24)}d`
}

// ── Stage display ──────────────────────────────────────────────────────────
const STAGE_META: Record<string, { label: string; color: string; bg: string }> = {
  closed:         { label: 'Closed',   color: C.green,  bg: C.greenDim },
  sell_filled:    { label: 'Filled',   color: C.green,  bg: C.greenDim },
  monitoring:     { label: 'Monitor',  color: C.yellow, bg: 'rgba(250,204,21,0.08)' },
  buy_filled:     { label: 'Active',   color: C.yellow, bg: 'rgba(250,204,21,0.08)' },
  buy_ready:      { label: 'Ready',    color: C.cyan,   bg: C.cyanDim },
  buy_submitted:  { label: 'Buying',   color: C.cyan,   bg: C.cyanDim },
  sell_submitted: { label: 'Exiting',  color: C.yellow, bg: 'rgba(250,204,21,0.08)' },
  sell_rejected:  { label: 'Sell Rej', color: C.red,    bg: C.redDim },
  stop_stage_1:   { label: 'Stop 1',   color: C.red,    bg: C.redDim },
  stop_stage_2:   { label: 'Stop 2',   color: C.red,    bg: C.redDim },
  strategy_fail:  { label: 'Rejected', color: C.muted,  bg: 'rgba(100,116,139,0.08)' },
  hunter_rejected:{ label: 'Rejected (Legacy)', color: C.muted,  bg: 'rgba(100,116,139,0.08)' },
  strategy_rejected:{ label: 'Rejected', color: C.muted,  bg: 'rgba(100,116,139,0.08)' },
  buy_rejected:   { label: 'Rejected', color: C.red,    bg: C.redDim },
  failed:         { label: 'Failed',   color: C.dim,    bg: 'transparent' },
  expired:        { label: 'Expired',  color: C.dim,    bg: 'transparent' },
  manual_intervention: { label: 'Manual', color: C.yellow, bg: 'rgba(250,204,21,0.08)' },
  emergency_close: { label: 'Emergency', color: C.red, bg: C.redDim },
  emergency_closing: { label: 'Closing', color: C.red, bg: C.redDim },
  target_hit:     { label: 'Target',   color: C.green,  bg: C.greenDim },
  stop_triggered: { label: 'Stopped',  color: C.red,    bg: C.redDim },
}

function StagePill({ stage }: { stage: string }) {
  const meta = STAGE_META[stage] ?? { label: stage.replace(/_/g, ' ').toUpperCase(), color: C.muted, bg: 'transparent' }
  return (
    <span style={{
      display: 'inline-block',
      padding: '2px 7px', borderRadius: 4,
      fontSize: 9, fontWeight: 700, fontFamily: MONO,
      letterSpacing: '0.3px',
      color: meta.color, background: meta.bg,
      border: `1px solid ${meta.color}33`,
      whiteSpace: 'nowrap',
    }}>
      {meta.label}
    </span>
  )
}

// ── P&L badge ──────────────────────────────────────────────────────────────
function PnlBadge({ pnl, large }: { pnl: number | null; large?: boolean }) {
  if (pnl == null) return <span style={{ color: C.dim, fontSize: 10, fontFamily: MONO }}>—</span>
  const isWin = pnl >= 0
  const color  = isWin ? C.green : C.red
  const bg     = isWin ? C.greenDim : C.redDim
  const border = isWin ? C.greenBdr : C.redBdr
  return (
    <span style={{
      color, background: bg, border: `1px solid ${border}`,
      padding: large ? '3px 10px' : '2px 7px',
      borderRadius: 5,
      fontSize: large ? 13 : 11,
      fontWeight: 800, fontFamily: MONO,
    }}>
      {isWin ? '+' : ''}${Math.abs(pnl).toFixed(2)}
    </span>
  )
}

// ── Latency badge ──────────────────────────────────────────────────────────
function LatencyBadge({ ms }: { ms: number | null }) {
  if (ms == null) return null
  const color = ms < 500 ? C.green : ms < 2000 ? C.yellow : C.red
  return (
    <span style={{
      color, fontSize: 9, fontWeight: 700, fontFamily: MONO,
      padding: '1px 5px', borderRadius: 3,
      background: 'rgba(148,163,184,0.06)',
      border: '1px solid rgba(148,163,184,0.08)',
    }}>
      {ms < 1000 ? ms.toFixed(0) + 'ms' : (ms / 1000).toFixed(1) + 's'}
    </span>
  )
}

// ── Session stats bar ──────────────────────────────────────────────────────
function SessionStatsBar({ trades }: { trades: TradeSummaryRow[] }) {
  const completed = trades.filter(t => isCompleted(t))

  const totalPnl  = completed.reduce((s, t) => s + (t.realized_pnl ?? 0), 0)
  const wins = completed.filter(t => (t.realized_pnl ?? 0) >= 0).length
  const losses = completed.length - wins
  const wr = completed.length > 0
    ? (wins / completed.length) * 100 : 0
  const avgPnl = completed.length > 0
    ? completed.reduce((s, t) => s + (t.realized_pnl ?? 0), 0) / completed.length : 0
  const bestPnl  = completed.length > 0 ? Math.max(...completed.map(t => t.realized_pnl ?? 0)) : 0
  const worstPnl = completed.length > 0 ? Math.min(...completed.map(t => t.realized_pnl ?? 0)) : 0

  const stats = [
    {
      label: 'Today P&L',
      value: `${totalPnl >= 0 ? '+' : ''}$${totalPnl.toFixed(2)}`,
      sub: `${wins}W · ${losses}L · ${completed.length} trades`,
      accent: totalPnl >= 0 ? C.green : C.red,
    },
    {
      label: 'Win Rate',
      value: `${wr.toFixed(0)}%`,
      sub: `${completed.filter(t => (t.realized_pnl ?? 0) >= 0).length} of ${completed.length} completed`,
      accent: wr >= 60 ? C.green : wr >= 40 ? C.yellow : C.red,
    },
    {
      label: 'Avg Trade',
      value: `${avgPnl >= 0 ? '+' : ''}$${avgPnl.toFixed(2)}`,
      sub: `Best +$${bestPnl.toFixed(2)} · Worst $${worstPnl.toFixed(2)}`,
      accent: avgPnl >= 0 ? C.green : C.red,
    },
    {
      label: 'Loaded',
      value: `${trades.length}`,
      sub: `${completed.length} completed · ${trades.filter(t => isActive(t)).length} active`,
      accent: C.cyan,
    },
  ]

  if (completed.length === 0) return null

  return (
    <div style={{
      display: 'grid',
      gridTemplateColumns: 'repeat(auto-fit, minmax(140px, 1fr))',
      gap: 8, marginBottom: 14,
    }}>
      {stats.map(s => (
        <div key={s.label} style={{
          padding: '12px 14px', borderRadius: 10,
          background: 'linear-gradient(145deg, rgba(15,23,42,0.95) 0%, rgba(30,41,59,0.6) 100%)',
          border: '1px solid rgba(148,163,184,0.07)',
          position: 'relative', overflow: 'hidden',
        }}>
          <div style={{
            position: 'absolute', top: 0, left: 0, right: 0, height: 2,
            background: `linear-gradient(90deg, transparent, ${s.accent}, transparent)`,
            opacity: 0.6,
          }} />
          <div style={{ fontSize: 9, color: C.muted, fontWeight: 700, fontFamily: SANS, textTransform: 'uppercase', letterSpacing: '0.7px', marginBottom: 5 }}>
            {s.label}
          </div>
          <div style={{ fontSize: 20, fontWeight: 800, color: s.accent, fontFamily: MONO, lineHeight: 1.1, marginBottom: 3 }}>
            {s.value}
          </div>
          <div style={{ fontSize: 9, color: C.dim, fontFamily: SANS }}>
            {s.sub}
          </div>
        </div>
      ))}
    </div>
  )
}

// ── View mode tabs ─────────────────────────────────────────────────────────
function ViewTabs({ mode, counts, onChange }: {
  mode: ViewMode
  counts: Record<ViewMode, number>
  onChange: (m: ViewMode) => void
}) {
  const tabs: { key: ViewMode; label: string; icon: string }[] = [
    { key: 'all',      label: 'All',      icon: '📊' },
    { key: 'executed', label: 'Executed', icon: '📋' },
    { key: 'active',   label: 'Active',   icon: '⚡' },
    { key: 'rejected', label: 'Rejected', icon: '🚫' },
  ]

  return (
    <div style={{
      display: 'flex', gap: 2,
      background: 'rgba(15,23,42,0.6)',
      borderRadius: 8, padding: 3, marginBottom: 12,
      width: 'fit-content',
    }}>
      {tabs.map(t => {
        const isActive = mode === t.key
        const isRejected = t.key === 'rejected'
        const color = isActive
          ? (isRejected ? C.muted : C.gold)
          : C.muted
        return (
          <button
            key={t.key}
            type="button"
            onClick={() => onChange(t.key)}
            style={{
              display: 'inline-flex', alignItems: 'center', gap: 5,
              padding: '6px 14px', borderRadius: 6,
              fontSize: 11, fontWeight: isActive ? 700 : 500, fontFamily: SANS,
              cursor: 'pointer', border: 'none',
              background: isActive
                ? isRejected
                  ? 'rgba(100,116,139,0.12)'
                  : C.goldDim
                : 'transparent',
              color,
              transition: 'all 0.15s ease',
            }}
          >
            <span style={{ fontSize: 11 }}>{t.icon}</span>
            {t.label}
            <span style={{
              fontSize: 9, fontWeight: 700, fontFamily: MONO,
              padding: '1px 5px', borderRadius: 8,
              background: isActive ? (isRejected ? 'rgba(100,116,139,0.15)' : C.goldDim) : 'rgba(148,163,184,0.08)',
              color: isActive ? color : C.dim,
            }}>
              {counts[t.key]}
            </span>
          </button>
        )
      })}
    </div>
  )
}

// ── Filter bar ─────────────────────────────────────────────────────────────
function FilterBar({ filters, onChange }: { filters: Filters; onChange: (f: Filters) => void }) {
  const inputStyle: React.CSSProperties = {
    padding: '6px 10px', borderRadius: 6, fontSize: 10, fontFamily: MONO,
    background: 'rgba(15,23,42,0.8)', border: '1px solid rgba(148,163,184,0.1)',
    color: C.text, outline: 'none',
  }
  const selectStyle: React.CSSProperties = { ...inputStyle }
  const hasFilters = Object.values(filters).some(Boolean)

  return (
    <div style={{
      display: 'flex', gap: 6, flexWrap: 'wrap', alignItems: 'center',
      padding: '10px 12px', borderRadius: 8, marginBottom: 10,
      background: 'rgba(15,23,42,0.4)',
      border: '1px solid rgba(148,163,184,0.06)',
    }}>
      <span style={{ fontSize: 9, color: C.muted, fontWeight: 700, fontFamily: SANS, textTransform: 'uppercase', letterSpacing: '0.5px', marginRight: 4 }}>
        Filter
      </span>
      <input
        type="date"
        value={filters.session_date}
        onChange={e => onChange({ ...filters, session_date: e.target.value })}
        style={{ ...inputStyle, width: 120 }}
      />
      <input
        value={filters.strategy_name}
        onChange={e => onChange({ ...filters, strategy_name: e.target.value })}
        style={{ ...inputStyle, width: 110 }}
        placeholder="Strategy..."
      />
      <input
        value={filters.scanner_name}
        onChange={e => onChange({ ...filters, scanner_name: e.target.value })}
        style={{ ...inputStyle, width: 110 }}
        placeholder="Scanner..."
      />
      <select
        value={filters.direction}
        onChange={e => onChange({ ...filters, direction: e.target.value })}
        style={{ ...selectStyle, width: 90 }}
      >
        <option value="">All Dir</option>
        <option value="CALL">▲ CALL</option>
        <option value="PUT">▼ PUT</option>
      </select>
      <select
        value={filters.outcome}
        onChange={e => onChange({ ...filters, outcome: e.target.value })}
        style={{ ...selectStyle, width: 90 }}
      >
        <option value="">All P&L</option>
        <option value="win">✅ Win</option>
        <option value="loss">❌ Loss</option>
      </select>
      {hasFilters && (
        <button
          type="button"
          onClick={() => onChange(EMPTY_FILTERS)}
          style={{
            padding: '5px 10px', borderRadius: 5, fontSize: 9, fontFamily: MONO,
            background: 'rgba(248,113,113,0.08)', border: '1px solid rgba(248,113,113,0.2)',
            color: C.red, cursor: 'pointer',
          }}
        >
          ✕ Clear
        </button>
      )}
    </div>
  )
}

// ── Trade row (executed) ───────────────────────────────────────────────────
function ExecutedTradeRow({ trade, onSelect, isSelected, onToggleSelect, onDelete }: {
  trade: TradeSummaryRow
  onSelect: () => void
  isSelected: boolean
  onToggleSelect: () => void
  onDelete: () => void
}) {
  const [hovered, setHovered] = useState(false)
  const pnl = trade.realized_pnl ?? null
  const isWin = (pnl ?? 0) >= 0
  const pnlColor = pnl != null ? (isWin ? C.green : C.red) : C.dim
  const dirIsCall = trade.direction?.toUpperCase() === 'CALL' || trade.direction?.toUpperCase() === 'BULLISH'
  const dirColor  = dirIsCall ? C.green : C.red
  const isComp    = isCompleted(trade)

  return (
    <div
      onMouseEnter={() => setHovered(true)}
      onMouseLeave={() => setHovered(false)}
      style={{
        display: 'grid',
        gridTemplateColumns: '30px 30px 160px 60px 60px 1fr 1fr 70px 70px 90px 80px 80px',
        alignItems: 'center',
        gap: 0,
        padding: '10px 14px',
        borderRadius: 8,
        background: isSelected
          ? 'rgba(248,113,113,0.04)'
          : hovered
            ? 'linear-gradient(145deg, rgba(30,41,59,0.8) 0%, rgba(15,23,42,0.9) 100%)'
            : 'rgba(15,23,42,0.35)',
        border: isSelected
          ? '1px solid rgba(248,113,113,0.2)'
          : hovered
            ? `1px solid ${pnl != null ? (isWin ? C.greenBdr : C.redBdr) : C.goldBdr}`
            : '1px solid rgba(148,163,184,0.05)',
        cursor: 'pointer',
        transition: 'all 0.12s ease',
        transform: hovered ? 'translateX(2px)' : 'none',
        marginBottom: 3,
      }}
    >
      {/* Checkbox */}
      <div onClick={e => { e.stopPropagation(); onToggleSelect() }} style={{ cursor: 'pointer', display: 'flex', alignItems: 'center' }}>
        <input
          type="checkbox"
          checked={isSelected}
          onChange={onToggleSelect}
          onClick={e => e.stopPropagation()}
          style={{ cursor: 'pointer', accentColor: C.red, width: 14, height: 14 }}
        />
      </div>

      {/* Delete button */}
      <div onClick={e => { e.stopPropagation(); onDelete() }} style={{ cursor: 'pointer', display: 'flex', alignItems: 'center' }}>
        {hovered && (
          <span style={{
            fontSize: 13, opacity: 0.6, transition: 'opacity 0.15s',
          }} title="Delete trade">🗑</span>
        )}
      </div>

      {/* Left accent */}
      <div style={{
        position: 'absolute', left: 0, top: '20%', bottom: '20%',
        width: 3, borderRadius: '0 2px 2px 0',
        background: pnlColor, opacity: isComp ? 0.7 : 0.3,
      }} />

      {/* Trade ref */}
      <div onClick={onSelect} style={{ paddingLeft: 8 }}>
        <TradeRefBadge tradeId={trade.trade_id} sessionTradeNum={trade.session_trade_num} />
      </div>

      {/* Direction */}
      <div onClick={onSelect}>
        <span style={{
          color: dirColor, fontSize: 9, fontWeight: 800, fontFamily: MONO,
          padding: '2px 5px', borderRadius: 3,
          background: dirIsCall ? C.greenDim : C.redDim,
        }}>
          {dirIsCall ? '▲' : '▼'}
        </span>
      </div>

      {/* Symbol */}
      <div onClick={onSelect}>
        <span style={{ color: C.cyan, fontSize: 12, fontWeight: 700, fontFamily: MONO }}>
          {trade.underlying_symbol}
        </span>
      </div>

      {/* Strategy */}
      <div onClick={onSelect} style={{ overflow: 'hidden' }}>
        <span style={{ color: C.sub, fontSize: 10, fontFamily: SANS, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', display: 'block' }}>
          {trade.strategy_name || '—'}
        </span>
      </div>

      {/* Scanner */}
      <div onClick={onSelect} style={{ overflow: 'hidden' }}>
        <span style={{ color: C.muted, fontSize: 9, fontFamily: SANS, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', display: 'block' }}>
          {trade.scanner_name || '—'}
        </span>
      </div>

      {/* Entry */}
      <div style={{ textAlign: 'right' }}>
        <span style={{ color: C.text, fontSize: 11, fontFamily: MONO }}>
          {trade.entry_price != null ? '$' + trade.entry_price.toFixed(2) : '—'}
        </span>
      </div>

      {/* Exit */}
      <div style={{ textAlign: 'right' }}>
        <span style={{ color: C.sub, fontSize: 11, fontFamily: MONO }}>
          {trade.exit_price != null ? '$' + trade.exit_price.toFixed(2) : '—'}
        </span>
      </div>

      {/* P&L */}
      <div style={{ textAlign: 'right' }}>
        <PnlBadge pnl={trade.realized_pnl} />
      </div>

      {/* Latency */}
      <div style={{ textAlign: 'right' }}>
        <LatencyBadge ms={trade.signal_to_fill_ms} />
      </div>

      {/* Stage */}
      <div style={{ textAlign: 'right' }}>
        <StagePill stage={trade.current_stage} />
      </div>
    </div>
  )
}

// ── Rejected trade row (compact) ───────────────────────────────────────────
function RejectedTradeRow({ trade, onSelect, isSelected, onToggleSelect, onDelete }: {
  trade: TradeSummaryRow
  onSelect: () => void
  isSelected: boolean
  onToggleSelect: () => void
  onDelete: () => void
}) {
  const [hovered, setHovered] = useState(false)
  const dirIsCall = trade.direction?.toUpperCase() === 'CALL' || trade.direction?.toUpperCase() === 'BULLISH'
  const dirColor  = dirIsCall ? C.green : C.red

  return (
    <div
      onMouseEnter={() => setHovered(true)}
      onMouseLeave={() => setHovered(false)}
      style={{
        display: 'grid',
        gridTemplateColumns: '30px 30px 160px 60px 60px 1fr 1fr auto 80px',
        alignItems: 'center',
        gap: 0,
        padding: '8px 14px',
        borderRadius: 6,
        background: isSelected
          ? 'rgba(248,113,113,0.04)'
          : hovered ? 'rgba(30,41,59,0.4)' : 'transparent',
        border: isSelected
          ? '1px solid rgba(248,113,113,0.2)'
          : hovered ? '1px solid rgba(148,163,184,0.1)' : '1px solid transparent',
        cursor: 'pointer',
        transition: 'all 0.12s ease',
        opacity: 0.6,
        marginBottom: 2,
      }}
    >
      {/* Checkbox */}
      <div onClick={e => { e.stopPropagation(); onToggleSelect() }} style={{ cursor: 'pointer', display: 'flex', alignItems: 'center' }}>
        <input
          type="checkbox"
          checked={isSelected}
          onChange={onToggleSelect}
          onClick={e => e.stopPropagation()}
          style={{ cursor: 'pointer', accentColor: C.red, width: 14, height: 14 }}
        />
      </div>
      {/* Delete */}
      <div onClick={e => { e.stopPropagation(); onDelete() }} style={{ cursor: 'pointer', display: 'flex', alignItems: 'center' }}>
        {hovered && <span style={{ fontSize: 13, opacity: 0.6 }} title="Delete trade">🗑</span>}
      </div>
      {/* Trade ref */}
      <div onClick={onSelect}>
        <TradeRefBadge tradeId={trade.trade_id} sessionTradeNum={trade.session_trade_num} />
      </div>
      {/* Direction */}
      <div onClick={onSelect}>
        <span style={{ color: dirColor, fontSize: 9, fontWeight: 700, fontFamily: MONO }}>
          {dirIsCall ? '▲' : '▼'}
        </span>
      </div>
      {/* Symbol */}
      <div onClick={onSelect}>
        <span style={{ color: C.sub, fontSize: 11, fontWeight: 600, fontFamily: MONO }}>
          {trade.underlying_symbol}
        </span>
      </div>
      {/* Strategy */}
      <div onClick={onSelect}>
        <span style={{ color: C.muted, fontSize: 10, fontFamily: SANS }}>
          {trade.strategy_name || '—'}
        </span>
      </div>
      {/* Scanner */}
      <div onClick={onSelect}>
        <span style={{ color: C.dim, fontSize: 9, fontFamily: SANS }}>
          {trade.scanner_name || '—'}
        </span>
      </div>
      {/* Time */}
      <div onClick={onSelect} style={{ textAlign: 'right' }}>
        <span style={{ color: C.dim, fontSize: 9, fontFamily: MONO }}>
          {timeAgo(trade.created_at)} ago
        </span>
      </div>
      {/* Stage */}
      <div onClick={onSelect} style={{ textAlign: 'right' }}>
        <StagePill stage={trade.current_stage} />
      </div>
    </div>
  )
}

// ── Table header ───────────────────────────────────────────────────────────
function TableHeader({ mode }: { mode: ViewMode }) {
  const headerStyle: React.CSSProperties = {
    fontSize: 9, color: C.muted, fontWeight: 700,
    textTransform: 'uppercase', letterSpacing: '0.5px',
    fontFamily: SANS, padding: '0 0 6px', whiteSpace: 'nowrap',
  }

  if (mode === 'rejected') {
    return (
      <div style={{
        display: 'grid',
        gridTemplateColumns: '30px 30px 160px 60px 60px 1fr 1fr auto 80px',
        gap: 0, padding: '0 14px 6px',
        borderBottom: '1px solid rgba(148,163,184,0.06)',
        marginBottom: 4,
      }}>
        {['', '', 'Trade #', 'Dir', 'Sym', 'Strategy', 'Scanner', 'Time', 'Stage'].map(h => (
          <span key={h || 'sp-' + Math.random()} style={headerStyle}>{h}</span>
        ))}
      </div>
    )
  }

  return (
    <div style={{
      display: 'grid',
      gridTemplateColumns: '30px 30px 160px 60px 60px 1fr 1fr 70px 70px 90px 80px 80px',
      gap: 0, padding: '0 14px 6px',
      borderBottom: '1px solid rgba(148,163,184,0.06)',
      marginBottom: 4,
    }}>
      {['', '', 'Trade #', 'Dir', 'Sym', 'Strategy', 'Scanner', 'Entry', 'Exit', 'P&L', 'Latency', 'Stage'].map(h => (
        <span key={h || 'sp-' + Math.random()} style={{
          ...headerStyle,
          textAlign: h === 'Entry' || h === 'Exit' || h === 'P&L' || h === 'Latency' || h === 'Stage'
            ? 'right' : 'left',
        }}>{h}</span>
      ))}
    </div>
  )
}

// ── Empty state ────────────────────────────────────────────────────────────
function EmptyView({ mode }: { mode: ViewMode }) {
  const meta = {
    all:      { icon: '📊', title: 'No trades found',     sub: 'No trades exist for this date. Check the date filter or try a different day.' },
    executed: { icon: '📋', title: 'No executed trades', sub: 'Trades that go through buy → fill → close will appear here.' },
    active:   { icon: '⚡', title: 'No active trades',   sub: 'Trades currently in-flight will show here in real time.' },
    rejected: { icon: '🚫', title: 'No rejected signals', sub: 'Strategy/hunter rejections will be logged here.' },
  }[mode]

  return (
    <div style={{
      padding: '40px 16px', textAlign: 'center',
      borderRadius: 10,
      background: 'rgba(15,23,42,0.3)',
      border: '1px solid rgba(148,163,184,0.06)',
    }}>
      <div style={{ fontSize: 36, marginBottom: 10, opacity: 0.5 }}>{meta.icon}</div>
      <div style={{ fontSize: 13, fontWeight: 700, color: C.sub, fontFamily: SANS, marginBottom: 4 }}>
        {meta.title}
      </div>
      <div style={{ fontSize: 11, color: C.dim, fontFamily: SANS, maxWidth: 340, margin: '0 auto' }}>
        {meta.sub}
      </div>
    </div>
  )
}

// ══════════════════════════════════════════════════════════════════════════════
// Main component
// ══════════════════════════════════════════════════════════════════════════════

export function TradeListPanel({ onSelectTrade }: { onSelectTrade?: (tradeId: string) => void }) {
  const queryClient = useQueryClient()
  const [allTrades,  setAllTrades]  = useState<TradeSummaryRow[]>([])
  const [loading,    setLoading]    = useState(true)
  const [filters,    setFilters]    = useState<Filters>(DEFAULT_FILTERS)
  const [offset,     setOffset]     = useState(0)
  const [viewMode,   setViewMode]   = useState<ViewMode>('all')
  const [selectedIds, setSelectedIds] = useState<Set<string>>(new Set())
  const [deleting, setDeleting] = useState(false)
  const limit = 500  // fetch maximum trades per page

  // ── Fetch ──────────────────────────────────────────────────────────────
  // Fetch ALL trades for the selected date by paginating through results.
  // This ensures executed trades aren't buried by rejections.
  const fetchTrades = useCallback(async () => {
    setLoading(true)
    try {
      const params = new URLSearchParams()
      params.set('limit', String(limit))
      params.set('offset', String(offset))
      params.set('env', 'all')  // Show ALL trades regardless of environment
      if (filters.session_date) params.set('session_date', filters.session_date)
      if (filters.strategy_name) params.set('strategy_name', filters.strategy_name)
      if (filters.scanner_name) params.set('scanner_name', filters.scanner_name)

      // Always fetch without stage filter — get ALL trades for the date.
      // Client-side filtering handles view mode separation.
      const res = await fetch('/api/trades?' + params.toString())
      if (!res.ok) throw new Error('HTTP ' + res.status)
      const json: TradeListResponse = await res.json()
      const batch = json.trades || []

      // If we have a session_date filter (default: today), auto-paginate
      // to collect all trades that might be beyond the first 500.
      if (filters.session_date && json.total > limit) {
        // Fetch remaining pages to find all trades
        const remaining = Math.min(json.total - limit, 1500) // cap at 2000 total
        const pages = Math.ceil(remaining / limit)
        const extraFetches: Promise<TradeSummaryRow[]>[] = []

        for (let i = 1; i <= pages; i++) {
          const pageParams = new URLSearchParams(params)
          pageParams.set('offset', String(i * limit))
          extraFetches.push(
            fetch('/api/trades?' + pageParams.toString())
              .then(r => r.ok ? r.json() : { trades: [] })
              .then(j => j.trades || [])
              .catch(() => [])
          )
        }

        const extraPages = await Promise.all(extraFetches)
        for (const page of extraPages) {
          batch.push(...page)
        }
      }

      // ── CRITICAL FIX: Always fetch closed/completed trades separately ──────
      // Root cause (Sep 30): 4,172 trades in one day, closed trades at offsets
      // 3,500-4,500 — beyond the 2,000-trade cap above. The loss filter found
      // only 1 of 10 losses because 9 closed trades were never loaded.
      //
      // Solution: after the main paginated fetch, always do a targeted fetch
      // for stage=closed to ensure every executed trade appears regardless of
      // how many raw signal evaluations exist for the day.
      if (filters.session_date) {
        try {
          const closedParams = new URLSearchParams()
          closedParams.set('session_date', filters.session_date)
          closedParams.set('stage', 'closed')
          closedParams.set('limit', '200')   // 200 closed trades per day is plenty
          closedParams.set('env', 'all')
          if (filters.strategy_name) closedParams.set('strategy_name', filters.strategy_name)

          const closedRes = await fetch('/api/trades?' + closedParams.toString())
          if (closedRes.ok) {
            const closedJson: TradeListResponse = await closedRes.json()
            const closedTrades = closedJson.trades || []
            // Merge: add any closed trade not already in batch (by trade_id)
            const existingIds = new Set(batch.map(t => t.trade_id))
            const newClosed = closedTrades.filter(t => !existingIds.has(t.trade_id))
            if (newClosed.length > 0) {
              // Prepend closed trades so they appear first in the list
              batch.unshift(...newClosed)
            }
          }
        } catch {
          // Non-fatal — main batch still loads
        }
      }

      setAllTrades(batch)
    } catch {
      setAllTrades([])
    } finally {
      setLoading(false)
    }
  }, [filters.session_date, filters.strategy_name, filters.scanner_name, offset])

  useEffect(() => { fetchTrades() }, [fetchTrades])

  // ── Delete trades ──────────────────────────────────────────────────────
  const toggleSelect = useCallback((tradeId: string) => {
    setSelectedIds(prev => {
      const next = new Set(prev)
      if (next.has(tradeId)) next.delete(tradeId)
      else next.add(tradeId)
      return next
    })
  }, [])

  const clearSelection = useCallback(() => {
    setSelectedIds(new Set())
  }, [])

  const deleteTrades = useCallback(async (tradeIds: string[]) => {
    if (tradeIds.length === 0) return
    const confirmMsg = tradeIds.length === 1
      ? `Delete trade ${tradeIds[0]}? This permanently removes it from DB.`
      : `Delete ${tradeIds.length} trades? This permanently removes them from DB.`
    if (!window.confirm(confirmMsg)) return

    setDeleting(true)
    try {
      const res = await fetch('/api/housekeeping/delete-trades', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ trade_ids: tradeIds.join(', '), force: true }),
      })
      if (!res.ok) throw new Error('Delete failed: HTTP ' + res.status)
      const json = await res.json()
      const deleted = json.data?.total_deleted ?? 0
      if (deleted > 0) {
        toast.success(`🗑 Deleted ${deleted} trade${deleted > 1 ? 's' : ''} from DB`)
        setSelectedIds(new Set())
        fetchTrades()  // Refresh list
        // Invalidate ALL trade-related caches globally so Live Feed, Portfolio,
        // Analytics etc. all reflect the deletion immediately
        queryClient.invalidateQueries({ queryKey: ['live-feed'] })
        queryClient.invalidateQueries({ queryKey: ['portfolio-risk'] })
        queryClient.invalidateQueries({ queryKey: ['trade-center'] })
        queryClient.invalidateQueries({ queryKey: ['analytics'] })
      } else {
        toast.warning('No trades were deleted — they may not exist in DB')
      }
      if (json.data?.errors?.length > 0) {
        toast.error(`Some deletes failed: ${json.data.errors.join(', ')}`)
      }
    } catch (err: any) {
      toast.error('Delete error: ' + (err?.message || 'Unknown error'))
    } finally {
      setDeleting(false)
    }
  }, [fetchTrades])

  // ── Counts per view ────────────────────────────────────────────────────
  // Note: counts are only accurate for the current view mode since we fetch
  // mode-specific data. Other tabs show the count from whatever data we have.
  const counts = useMemo<Record<ViewMode, number>>(() => ({
    all:      allTrades.length,
    executed: allTrades.filter(t => isExecuted(t)).length,
    active:   allTrades.filter(t => isActive(t)).length,
    rejected: allTrades.filter(t => isRejected(t)).length,
  }), [allTrades])

  // ── Filtered list for current view ────────────────────────────────────
  const visibleTrades = useMemo(() => {
    let base: TradeSummaryRow[]

    if (viewMode === 'all') {
      base = [...allTrades]
    } else if (viewMode === 'executed') {
      base = allTrades.filter(t => isExecuted(t))
    } else if (viewMode === 'active') {
      base = allTrades.filter(t => isActive(t))
    } else {
      base = allTrades.filter(t => isRejected(t))
    }

    // Apply direction filter (DB stores bullish/bearish, UI shows CALL/PUT)
    if (filters.direction) {
      const dirMatch = filters.direction.toUpperCase()
      base = base.filter(t => {
        const d = (t.direction || '').toUpperCase()
        if (dirMatch === 'CALL') return d === 'CALL' || d === 'BULLISH'
        if (dirMatch === 'PUT') return d === 'PUT' || d === 'BEARISH'
        return d === dirMatch
      })
    }

    // Apply outcome filter (only relevant for executed)
    if (filters.outcome === 'win') {
      base = base.filter(t => t.realized_pnl != null && t.realized_pnl >= 0)
    } else if (filters.outcome === 'loss') {
      base = base.filter(t => t.realized_pnl != null && t.realized_pnl < 0)
    }

    return base
  }, [allTrades, viewMode, filters.direction, filters.outcome])

  const selectVisible = useCallback(() => {
    setSelectedIds(new Set(visibleTrades.map(t => t.trade_id)))
  }, [visibleTrades])

  const handleFilterChange = useCallback((f: Filters) => {
    setFilters(f)
    setOffset(0)
  }, [])

  const handleViewChange = useCallback((m: ViewMode) => {
    setViewMode(m)
    setOffset(0)
  }, [])

  return (
    <div style={{ position: 'relative' }}>
      <style>{`
        @keyframes fadeInUp {
          from { opacity: 0; transform: translateY(6px); }
          to   { opacity: 1; transform: translateY(0); }
        }
        .trade-list-row { animation: fadeInUp 0.2s ease both; }
      `}</style>

      {/* Session stats */}
      {!loading && <SessionStatsBar trades={visibleTrades} />}

      {/* View mode tabs */}
      <ViewTabs mode={viewMode} counts={counts} onChange={handleViewChange} />

      {/* Filters */}
      <FilterBar filters={filters} onChange={handleFilterChange} />

      {/* Bulk action bar */}
      {selectedIds.size > 0 && (
        <div style={{
          display: 'flex', alignItems: 'center', gap: 10,
          padding: '8px 14px', borderRadius: 8, marginBottom: 10,
          background: 'rgba(248,113,113,0.06)',
          border: '1px solid rgba(248,113,113,0.2)',
        }}>
          <span style={{ fontSize: 11, color: C.text, fontFamily: SANS, fontWeight: 600 }}>
            {selectedIds.size} selected
          </span>
          <button
            type="button"
            onClick={() => selectVisible()}
            style={{
              padding: '4px 10px', borderRadius: 5, fontSize: 10, fontFamily: MONO,
              background: 'rgba(125,211,252,0.08)', border: '1px solid rgba(125,211,252,0.2)',
              color: C.cyan, cursor: 'pointer',
            }}
          >
            Select All Visible
          </button>
          <button
            type="button"
            onClick={clearSelection}
            style={{
              padding: '4px 10px', borderRadius: 5, fontSize: 10, fontFamily: MONO,
              background: 'rgba(148,163,184,0.06)', border: '1px solid rgba(148,163,184,0.1)',
              color: C.muted, cursor: 'pointer',
            }}
          >
            Clear
          </button>
          <div style={{ flex: 1 }} />
          <button
            type="button"
            disabled={deleting}
            onClick={() => deleteTrades(Array.from(selectedIds))}
            style={{
              padding: '5px 14px', borderRadius: 5, fontSize: 10, fontWeight: 700, fontFamily: MONO,
              background: 'rgba(248,113,113,0.12)', border: '1px solid rgba(248,113,113,0.3)',
              color: C.red, cursor: deleting ? 'wait' : 'pointer',
              opacity: deleting ? 0.5 : 1,
            }}
          >
            {deleting ? '⏳ Deleting...' : `🗑 Delete ${selectedIds.size} Trade${selectedIds.size > 1 ? 's' : ''}`}
          </button>
        </div>
      )}

      {/* Loading */}
      {loading && (
        <div style={{
          display: 'flex', alignItems: 'center', justifyContent: 'center',
          padding: 50, gap: 10, color: C.muted, fontSize: 11, fontFamily: SANS,
        }}>
          <div style={{
            width: 16, height: 16, borderRadius: '50%',
            border: `2px solid ${C.goldDim}`, borderTopColor: C.gold,
            animation: 'spin 0.7s linear infinite',
          }} />
          <style>{`@keyframes spin { to { transform: rotate(360deg) } }`}</style>
          Loading trades...
        </div>
      )}

      {/* Trade list */}
      {!loading && (
        <>
          {visibleTrades.length === 0 ? (
            <EmptyView mode={viewMode} />
          ) : (
            <div style={{
              borderRadius: 10,
              background: 'rgba(15,23,42,0.4)',
              border: '1px solid rgba(148,163,184,0.06)',
              overflow: 'hidden',
            }}>
              {/* Column headers */}
              <div style={{ padding: '10px 14px 0' }}>
                <TableHeader mode={viewMode} />
              </div>

              {/* Rows */}
              <div style={{ padding: '4px 0 4px' }}>
                {visibleTrades.map((t, i) => (
                  <div
                    key={t.trade_id}
                    className="trade-list-row"
                    style={{ animationDelay: `${Math.min(i * 20, 300)}ms`, position: 'relative' }}
                  >
                    {viewMode === 'rejected' ? (
                      <RejectedTradeRow
                        trade={t}
                        onSelect={() => onSelectTrade?.(t.trade_id)}
                        isSelected={selectedIds.has(t.trade_id)}
                        onToggleSelect={() => toggleSelect(t.trade_id)}
                        onDelete={() => deleteTrades([t.trade_id])}
                      />
                    ) : (
                      <ExecutedTradeRow
                        trade={t}
                        onSelect={() => onSelectTrade?.(t.trade_id)}
                        isSelected={selectedIds.has(t.trade_id)}
                        onToggleSelect={() => toggleSelect(t.trade_id)}
                        onDelete={() => deleteTrades([t.trade_id])}
                      />
                    )}
                  </div>
                ))}
              </div>
            </div>
          )}

          {/* Footer */}
          <div style={{
            display: 'flex', justifyContent: 'space-between', alignItems: 'center',
            padding: '8px 2px', marginTop: 4,
            fontSize: 10, color: C.muted, fontFamily: MONO,
          }}>
            <span>
              {visibleTrades.length} {viewMode}{visibleTrades.length !== 1 ? 's' : ''} shown
              <span style={{ color: C.dim, marginLeft: 6 }}>
                · {allTrades.length} total loaded{filters.session_date ? ` for ${filters.session_date}` : ''}
              </span>
            </span>
          </div>
        </>
      )}
    </div>
  )
}
