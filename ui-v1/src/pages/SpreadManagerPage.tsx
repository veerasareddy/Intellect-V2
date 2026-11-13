/**
 * SpreadManagerPage — Command-Center grade spread trading terminal.
 *
 * Visual hierarchy: Hero metrics → Position cards with strike diagrams →
 * Working orders with live pricing → Session timeline → Trade history.
 *
 * Design: Glassmorphism panels, animated progress rings, strike range
 * visualizations, theta decay indicators, and real-time pulse animations.
 *
 * @product Intellect Fin Lab
 */

import React, { useState, useEffect, useCallback, useRef, useMemo } from 'react'
import type { SpreadPosition } from '../types/spread-orders'
import { wsManager } from '../live/wsManager'
import { useSpreadWebSocket } from '../hooks/useSpreadWebSocket'
import type { SpreadWsEvent } from '../hooks/useSpreadWebSocket'
import {
  fetchSpreadPositions,
  closeSpread,
  modifyCloseOrder,
  cancelCloseOrder,
} from '../services/spreadOrdersApi'

// ═══════════════════════════════════════════════════════════════════════════════
// DESIGN TOKENS
// ═══════════════════════════════════════════════════════════════════════════════

const MONO = "'SF Mono', 'Fira Code', 'JetBrains Mono', Consolas, monospace"
const SANS = "'Inter', -apple-system, BlinkMacSystemFont, sans-serif"
const BG_PAGE = '#050a14'
const BG_PANEL = 'rgba(12, 20, 38, 0.8)'
const BG_CARD = 'rgba(14, 22, 40, 0.92)'
const BG_ROW_HOVER = 'rgba(30, 41, 59, 0.5)'
const GOLD = '#f59e0b'
const GREEN = '#10b981'
const GREEN_BRIGHT = '#4ade80'
const RED = '#ef4444'
const RED_BRIGHT = '#f87171'
const PURPLE = '#a78bfa'
const BLUE = '#3b82f6'
const CYAN = '#06b6d4'
const TEXT_PRIMARY = '#f1f5f9'
const TEXT_SECONDARY = '#94a3b8'
const TEXT_DIM = '#64748b'
const TEXT_MUTED = '#475569'
const BORDER = 'rgba(148, 163, 184, 0.06)'
const BORDER_GLOW = 'rgba(148, 163, 184, 0.10)'
const GLASS = 'rgba(12, 20, 38, 0.7)'

// ═══════════════════════════════════════════════════════════════════════════════
// TYPES
// ═══════════════════════════════════════════════════════════════════════════════

interface WorkingOrder {
  order_id: string
  trade_id?: string
  symbol: string
  strategy_type: string
  direction?: string
  legs_json: string
  action: string
  quantity: number
  limit_price: number
  bid?: number
  ask?: number
  current_value?: number | null
  status: string
  execution_broker?: string
  created_at?: string
  is_spread?: boolean
}

interface ClosedTrade {
  trade_id: string
  symbol: string
  strategy_type: string
  legs_json: string
  net_price: number
  close_price?: number
  realized_pnl?: number
  pnl_dollars?: number
  exit_reason?: string
  closed_at?: string
  close_fill_time?: string
  quantity?: number
  max_loss?: number
}

interface Leg {
  strike: number
  right: string
  action: string
  bid?: number
  ask?: number
}

// ═══════════════════════════════════════════════════════════════════════════════
// UTILITY FUNCTIONS
// ═══════════════════════════════════════════════════════════════════════════════

function parseLegs(json: string): Leg[] {
  try { return JSON.parse(json) || [] } catch { return [] }
}

/** Price tick for a spread price — the same price bands as the backend
 *  (modules/execution/order_executor.get_option_tick; IBKR market rules).
 *  A flat ES 0.25 grid stepped prices to $8.25, which IBKR rejects
 *  (Error 110: valid ES prices between $5 and $20 are on a 0.10 grid). */
export function getTickSize(symbol: string, price = 0): number {
  const p = Math.abs(price || 0)
  const s = (symbol || '').toUpperCase()
  if (s === 'ES' || s === 'MES') return p < 5 ? 0.05 : p < 20 ? 0.10 : p < 100 ? 0.25 : 0.50
  if (s === 'NQ' || s === 'MNQ') return p < 10 ? 0.05 : 0.25
  if (s === 'SPX' || s === 'SPXW' || s === 'XSP' || s === 'NDX') return p < 3 ? 0.05 : 0.10
  return 0.01
}

/** Nearest price on the tick grid (never leaves an off-grid price such as 8.25 on a 0.10 grid). */
export function snapToTick(price: number, tick: number): number {
  if (!(tick > 0)) return price
  return Math.round(Math.round(price / tick) * tick * 10000) / 10000
}

function formatHeld(ts: string | null | undefined, endTs?: string | null): string {
  if (!ts) return '—'
  try {
    const start = new Date(ts).getTime()
    const end = endTs ? new Date(endTs).getTime() : Date.now()
    const diff = Math.max(0, end - start)
    const mins = Math.floor(diff / 60000)
    const hrs = Math.floor(mins / 60)
    if (hrs > 0) return `${hrs}h ${mins % 60}m`
    if (mins > 0) return `${mins}m`
    return `${Math.floor(diff / 1000)}s`
  } catch { return '—' }
}

function formatLegsCompact(legs: Leg[]): { text: string; sells: string[]; buys: string[] } {
  const sells: string[] = []
  const buys: string[] = []
  legs.forEach(leg => {
    const label = `${Math.round(leg.strike)}${leg.right}`
    if (leg.action === 'SELL') sells.push(label)
    else buys.push(label)
  })
  return { text: sells.join('/') + ' · ' + buys.join('/'), sells, buys }
}

function formatTime(ts: string | null | undefined): string {
  if (!ts) return '—'
  try {
    const d = new Date(ts)
    return d.toLocaleTimeString('en-US', { hour: '2-digit', minute: '2-digit', second: '2-digit', hour12: false })
  } catch { return '—' }
}

function strategyLabel(type: string): string {
  const map: Record<string, string> = {
    credit_spread: 'CREDIT SPREAD',
    iron_condor: 'IRON CONDOR',
    straddle: 'STRADDLE',
    strangle: 'STRANGLE',
  }
  return map[type] || (type ? type.toUpperCase() : '—')
}

function strategyShort(type: string): string {
  const map: Record<string, string> = {
    credit_spread: 'CS',
    iron_condor: 'IC',
    straddle: 'STR',
    strangle: 'SNG',
  }
  return map[type] || '—'
}

/** Direction label based on strategy + option side.
 *  Credit spread CALL = Bear Call Spread
 *  Credit spread PUT  = Bull Put Spread
 *  Iron Condor        = Neutral
 *  Straddle/Strangle  = Neutral (volatility)
 */
function directionLabel(strategyType: string, direction: string): { text: string; color: string } {
  if (strategyType === 'credit_spread') {
    if (direction === 'CALL') return { text: '🐻 BEAR', color: RED_BRIGHT }
    if (direction === 'PUT') return { text: '🐂 BULL', color: GREEN_BRIGHT }
  }
  if (strategyType === 'iron_condor') return { text: '⚖ NEUTRAL', color: PURPLE }
  if (strategyType === 'straddle' || strategyType === 'strangle') return { text: '⚡ VOL', color: CYAN }
  // Fallback: infer from direction field
  if (direction === 'CALL') return { text: '🐻 BEAR', color: RED_BRIGHT }
  if (direction === 'PUT') return { text: '🐂 BULL', color: GREEN_BRIGHT }
  if (direction === 'BOTH') return { text: '⚖ NEUTRAL', color: PURPLE }
  return { text: direction || '—', color: TEXT_DIM }
}

function strategyColor(type: string): string {
  const map: Record<string, string> = {
    credit_spread: GOLD,
    iron_condor: PURPLE,
    straddle: BLUE,
    strangle: CYAN,
  }
  return map[type] || TEXT_DIM
}

function strategyIcon(type: string): string {
  const map: Record<string, string> = {
    credit_spread: '⟨⟩',
    iron_condor: '⟪⟫',
    straddle: '⊥',
    strangle: '⋈',
  }
  return map[type] || '◇'
}

// ═══════════════════════════════════════════════════════════════════════════════
// CSS KEYFRAMES (injected once)
// ═══════════════════════════════════════════════════════════════════════════════

const STYLE_ID = 'spread-manager-elite-styles'

function injectStyles() {
  if (document.getElementById(STYLE_ID)) return
  const style = document.createElement('style')
  style.id = STYLE_ID
  style.textContent = `
    @keyframes sm-pulse { 0%, 100% { opacity: 1; } 50% { opacity: 0.4; } }
    @keyframes sm-glow { 0%, 100% { box-shadow: 0 0 16px rgba(16, 185, 129, 0.12), inset 0 0 24px rgba(16, 185, 129, 0.03); } 50% { box-shadow: 0 0 32px rgba(16, 185, 129, 0.25), inset 0 0 36px rgba(16, 185, 129, 0.06); } }
    @keyframes sm-slide-in { from { opacity: 0; transform: translateY(12px) scale(0.98); } to { opacity: 1; transform: translateY(0) scale(1); } }
    @keyframes sm-ring-fill { from { stroke-dashoffset: 251; } }
    @keyframes sm-shimmer { 0% { background-position: -200% 0; } 100% { background-position: 200% 0; } }
    @keyframes sm-breathe { 0%, 100% { transform: scale(1); opacity: 0.8; } 50% { transform: scale(1.03); opacity: 1; } }
    @keyframes sm-float { 0%, 100% { transform: translateY(0); } 50% { transform: translateY(-2px); } }
    @keyframes sm-gradient-shift { 0% { background-position: 0% 50%; } 50% { background-position: 100% 50%; } 100% { background-position: 0% 50%; } }
    .sm-panel { backdrop-filter: blur(16px) saturate(1.2); transition: all 0.25s cubic-bezier(0.4, 0, 0.2, 1); }
    .sm-panel:hover { border-color: rgba(148,163,184,0.14) !important; transform: translateY(-1px); box-shadow: 0 8px 32px rgba(0,0,0,0.3); }
    .sm-card { animation: sm-slide-in 0.4s cubic-bezier(0.16, 1, 0.3, 1) forwards; }
    .sm-row { transition: all 0.15s ease; }
    .sm-row:hover { background: ${BG_ROW_HOVER} !important; transform: translateX(2px); }
    .sm-btn { transition: all 0.2s cubic-bezier(0.4, 0, 0.2, 1); }
    .sm-btn:hover { transform: translateY(-2px); filter: brightness(1.25); box-shadow: 0 4px 16px rgba(0,0,0,0.3); }
    .sm-btn:active { transform: translateY(0) scale(0.97); }
    .sm-progress-ring { transition: stroke-dashoffset 0.8s cubic-bezier(0.4, 0, 0.2, 1); }
    .sm-hero-card { position: relative; overflow: hidden; }
    .sm-hero-card::before { content: ''; position: absolute; top: 0; left: 0; right: 0; height: 1px; background: linear-gradient(90deg, transparent, var(--accent, rgba(148,163,184,0.2)), transparent); }
    .sm-hero-card::after { content: ''; position: absolute; top: -50%; right: -30%; width: 100px; height: 100px; border-radius: 50%; background: radial-gradient(circle, var(--glow, rgba(148,163,184,0.04)), transparent 70%); pointer-events: none; }
    .sm-section-header { position: relative; }
    .sm-section-header::after { content: ''; position: absolute; bottom: -4px; left: 0; width: 40px; height: 2px; border-radius: 1px; background: var(--accent, rgba(148,163,184,0.3)); }
  `
  document.head.appendChild(style)
}

// ═══════════════════════════════════════════════════════════════════════════════
// PROGRESS RING — SVG circular progress indicator
// ═══════════════════════════════════════════════════════════════════════════════

function ProgressRing({ percent, size = 80, stroke = 6, color, children }: {
  percent: number; size?: number; stroke?: number; color: string; children?: React.ReactNode
}) {
  const radius = (size - stroke) / 2
  const circumference = 2 * Math.PI * radius
  const offset = circumference - (Math.min(100, Math.max(0, percent)) / 100) * circumference

  return (
    <div style={{ position: 'relative', width: size, height: size }}>
      <svg width={size} height={size} style={{ transform: 'rotate(-90deg)' }}>
        {/* Track */}
        <circle cx={size / 2} cy={size / 2} r={radius}
          fill="none" stroke="rgba(255,255,255,0.04)" strokeWidth={stroke} />
        {/* Progress */}
        <circle cx={size / 2} cy={size / 2} r={radius}
          fill="none" stroke={color} strokeWidth={stroke}
          strokeDasharray={circumference} strokeDashoffset={offset}
          strokeLinecap="round" className="sm-progress-ring"
          style={{ filter: `drop-shadow(0 0 4px ${color}50)` }} />
      </svg>
      {children && (
        <div style={{
          position: 'absolute', inset: 0, display: 'flex',
          flexDirection: 'column', alignItems: 'center', justifyContent: 'center',
        }}>
          {children}
        </div>
      )}
    </div>
  )
}

// ═══════════════════════════════════════════════════════════════════════════════
// LIVE PULSE DOT — animated connection indicator
// ═══════════════════════════════════════════════════════════════════════════════

function PulseDot({ color = GREEN, size = 8 }: { color?: string; size?: number }) {
  return (
    <span style={{ position: 'relative', display: 'inline-flex', width: size, height: size }}>
      <span style={{
        position: 'absolute', inset: 0, borderRadius: '50%',
        background: color, opacity: 0.4,
        animation: 'sm-pulse 2s ease-in-out infinite',
      }} />
      <span style={{
        width: size, height: size, borderRadius: '50%', background: color,
      }} />
    </span>
  )
}

// ═══════════════════════════════════════════════════════════════════════════════
// STRIKE RANGE DIAGRAM — Visual spread representation
// ═══════════════════════════════════════════════════════════════════════════════

function StrikeRangeDiagram({ legs, pnlPercent }: { legs: Leg[]; pnlPercent: number }) {
  if (legs.length < 2) return null
  const strikes = legs.map(l => l.strike).sort((a, b) => a - b)
  const min = strikes[0]
  const max = strikes[strikes.length - 1]
  const range = max - min || 1

  return (
    <div style={{ width: '100%', height: 24, position: 'relative', margin: '6px 0' }}>
      {/* Track */}
      <div style={{
        position: 'absolute', top: 10, left: 0, right: 0, height: 4,
        borderRadius: 2, background: 'rgba(255,255,255,0.06)',
      }} />
      {/* Sell zone (inner) */}
      {legs.filter(l => l.action === 'SELL').map((leg, i) => {
        const pos = ((leg.strike - min) / range) * 100
        return (
          <div key={`s${i}`} style={{
            position: 'absolute', top: 6, left: `${pos}%`,
            width: 12, height: 12, borderRadius: '50%',
            background: `${RED}30`, border: `2px solid ${RED}`,
            transform: 'translateX(-6px)',
            boxShadow: `0 0 6px ${RED}40`,
          }} />
        )
      })}
      {/* Buy zone (outer) */}
      {legs.filter(l => l.action === 'BUY').map((leg, i) => {
        const pos = ((leg.strike - min) / range) * 100
        return (
          <div key={`b${i}`} style={{
            position: 'absolute', top: 6, left: `${pos}%`,
            width: 12, height: 12, borderRadius: '50%',
            background: `${GREEN}30`, border: `2px solid ${GREEN}`,
            transform: 'translateX(-6px)',
            boxShadow: `0 0 6px ${GREEN}40`,
          }} />
        )
      })}
      {/* Strike labels */}
      {strikes.map((s, i) => (
        <div key={i} style={{
          position: 'absolute', bottom: -2, left: `${((s - min) / range) * 100}%`,
          transform: 'translateX(-50%)', fontSize: 7, color: TEXT_DIM,
          fontFamily: MONO, fontWeight: 700,
        }}>
          {s}
        </div>
      ))}
    </div>
  )
}

// ═══════════════════════════════════════════════════════════════════════════════
// SESSION CLOCK — Countdown to market close with visual indicator
// ═══════════════════════════════════════════════════════════════════════════════

function SessionClock() {
  const [time, setTime] = useState({ remaining: '', percent: 0, label: '' })

  useEffect(() => {
    const calc = () => {
      const now = new Date()
      const etFormatter = new Intl.DateTimeFormat('en-US', {
        timeZone: 'America/New_York', hour: 'numeric', minute: 'numeric', second: 'numeric', hour12: false
      })
      const parts = etFormatter.formatToParts(now)
      const h = parseInt(parts.find(p => p.type === 'hour')?.value || '0')
      const m = parseInt(parts.find(p => p.type === 'minute')?.value || '0')
      const s = parseInt(parts.find(p => p.type === 'second')?.value || '0')
      const currentSec = h * 3600 + m * 60 + s
      const openSec = 9.5 * 3600  // 9:30 AM
      const closeSec = 16 * 3600  // 4:00 PM
      const totalSession = closeSec - openSec
      const elapsed = currentSec - openSec
      const remaining = closeSec - currentSec

      if (remaining <= 0) {
        setTime({ remaining: 'CLOSED', percent: 100, label: 'Market Closed' })
      } else if (elapsed < 0) {
        setTime({ remaining: 'PRE-MKT', percent: 0, label: 'Pre-Market' })
      } else {
        const hrs = Math.floor(remaining / 3600)
        const mins = Math.floor((remaining % 3600) / 60)
        const secs = remaining % 60
        setTime({
          remaining: `${hrs}h ${String(mins).padStart(2, '0')}m ${String(secs).padStart(2, '0')}s`,
          percent: Math.min(100, (elapsed / totalSession) * 100),
          label: remaining < 1800 ? '⚠️ CLOSING SOON' : 'Session Active'
        })
      }
    }
    calc()
    const iv = setInterval(calc, 1000)
    return () => clearInterval(iv)
  }, [])

  const isUrgent = time.label === '⚠️ CLOSING SOON'
  const clockColor = time.remaining === 'CLOSED' ? RED : isUrgent ? GOLD : GREEN

  return (
    <div style={{ display: 'flex', alignItems: 'center', gap: 12 }}>
      <ProgressRing percent={time.percent} size={52} stroke={4} color={clockColor}>
        <span style={{ fontSize: 7, fontWeight: 800, color: clockColor, fontFamily: MONO }}>
          {time.percent.toFixed(0)}%
        </span>
      </ProgressRing>
      <div>
        <div style={{ fontSize: 14, fontWeight: 900, color: clockColor, fontFamily: MONO, letterSpacing: '-0.3px' }}>
          {time.remaining}
        </div>
        <div style={{ fontSize: 8, color: TEXT_DIM, fontWeight: 600, marginTop: 1 }}>
          {time.label}
        </div>
      </div>
    </div>
  )
}

// ═══════════════════════════════════════════════════════════════════════════════
// HERO METRIC — Large glowing metric display
// ═══════════════════════════════════════════════════════════════════════════════

function HeroMetric({ label, value, subtext, color, icon, glow }: {
  label: string; value: string; subtext?: string; color: string; icon?: string; glow?: boolean
}) {
  return (
    <div className="sm-panel sm-hero-card" style={{
      padding: '18px 20px', borderRadius: 14,
      background: `linear-gradient(145deg, ${BG_CARD}, rgba(8, 14, 28, 0.95))`,
      border: `1px solid ${glow ? `${color}25` : BORDER}`,
      position: 'relative', overflow: 'hidden',
      animation: glow ? 'sm-glow 4s ease-in-out infinite' : undefined,
      // @ts-ignore
      '--accent': color, '--glow': `${color}08`,
    } as React.CSSProperties}>
      {/* Top accent gradient line */}
      <div style={{
        position: 'absolute', top: 0, left: 0, right: 0, height: 2,
        background: `linear-gradient(90deg, transparent 10%, ${color}80 50%, transparent 90%)`,
        opacity: 0.7,
      }} />
      {/* Ambient background orb */}
      <div style={{
        position: 'absolute', top: -30, right: -20, width: 100, height: 100,
        borderRadius: '50%', background: `radial-gradient(circle, ${color}06, transparent 70%)`,
        animation: glow ? 'sm-breathe 4s ease-in-out infinite' : undefined,
      }} />
      {/* Label row */}
      <div style={{ display: 'flex', alignItems: 'center', gap: 6, marginBottom: 10 }}>
        {icon && <span style={{ fontSize: 15, filter: 'drop-shadow(0 0 4px rgba(0,0,0,0.3))' }}>{icon}</span>}
        <span style={{
          fontSize: 11, fontWeight: 800, color: TEXT_DIM,
          letterSpacing: '1.5px', textTransform: 'uppercase',
        }}>{label}</span>
      </div>
      {/* Value — hero size */}
      <div style={{
        fontSize: 34, fontWeight: 900, color, fontFamily: MONO,
        letterSpacing: '-1.5px', lineHeight: 1,
        textShadow: `0 0 20px ${color}30`,
      }}>
        {value}
      </div>
      {subtext && (
        <div style={{
          fontSize: 11, color: TEXT_DIM, marginTop: 6, fontWeight: 600,
          letterSpacing: '0.3px',
        }}>
          {subtext}
        </div>
      )}
    </div>
  )
}

// ═══════════════════════════════════════════════════════════════════════════════
// POSITION CARD — Rich visual card for each open position
// ═══════════════════════════════════════════════════════════════════════════════

function PositionCard({ pos, onClose, onModify, onCancelExit }: {
  pos: SpreadPosition
  onClose: (id: string) => void
  onModify: (id: string, price: number) => void
  onCancelExit: (id: string) => void
}) {
  const [showActions, setShowActions] = useState(false)
  const [modifying, setModifying] = useState(false)
  const [modPrice, setModPrice] = useState(0)

  const legs = parseLegs(pos.legs_json)
  const { sells, buys } = formatLegsCompact(legs)
  const credit = Math.abs(pos.net_price)
  const currentVal = pos.current_value
  const isCredit = pos.strategy_type === 'credit_spread' || pos.strategy_type === 'iron_condor'
  const targetPct = pos.take_profit_pct || 50
  const targetPrice = pos.close_order_price != null
    ? pos.close_order_price
    : isCredit ? credit * (1 - targetPct / 100) : credit * (1 + targetPct / 100)
  const pnl = pos.pnl_dollars ?? 0
  const pnlPct = pos.pnl_percent ?? 0
  const hasCloseOrder = !!pos.close_order_id
  const tick = getTickSize(pos.symbol, modPrice || targetPrice)

  // Progress toward target
  const totalDistance = Math.abs(credit - targetPrice)
  const coveredDistance = isCredit
    ? Math.max(0, credit - (currentVal ?? credit))
    : Math.max(0, (currentVal ?? credit) - credit)
  const progress = totalDistance > 0 ? Math.min(100, (coveredDistance / totalDistance) * 100) : 0

  const accentColor = strategyColor(pos.strategy_type)
  const pnlColor = pnl >= 0 ? GREEN_BRIGHT : RED_BRIGHT

  return (
    <div className="sm-card sm-panel" style={{
      padding: '14px 16px', borderRadius: 10,
      background: BG_CARD,
      border: `1px solid ${BORDER}`,
      position: 'relative', overflow: 'hidden',
    }}
      onMouseEnter={() => setShowActions(true)}
      onMouseLeave={() => { setShowActions(false); setModifying(false) }}
    >
      {/* Left accent */}
      <div style={{
        position: 'absolute', left: 0, top: 0, bottom: 0, width: 3,
        background: `linear-gradient(180deg, ${accentColor}, ${accentColor}40)`,
        borderRadius: '3px 0 0 3px',
      }} />

      {/* Header row */}
      <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 8 }}>
        <span style={{
          fontSize: 9, fontWeight: 800, padding: '3px 7px', borderRadius: 4,
          background: `${accentColor}15`, color: accentColor,
          letterSpacing: '0.5px', border: `1px solid ${accentColor}25`,
        }}>
          {strategyIcon(pos.strategy_type)} {strategyShort(pos.strategy_type)}
        </span>
        <span style={{ fontSize: 12, fontWeight: 900, color: TEXT_PRIMARY }}>{pos.symbol}</span>
        <span style={{
          fontSize: 8, color: pos.direction === 'PUT' ? RED_BRIGHT : GREEN_BRIGHT,
          fontWeight: 800, fontFamily: MONO,
        }}>
          {pos.direction}
        </span>
        <span style={{ marginLeft: 'auto', fontSize: 8, color: TEXT_MUTED, fontFamily: MONO }}>
          {pos.trade_id.slice(0, 10)}
        </span>
        {/* Protection badge */}
        <span style={{
          fontSize: 7, fontWeight: 800, padding: '2px 5px', borderRadius: 3,
          background: hasCloseOrder ? `${GREEN}12` : `${RED}12`,
          color: hasCloseOrder ? GREEN : RED,
          border: `1px solid ${hasCloseOrder ? GREEN : RED}25`,
        }}>
          {hasCloseOrder ? '● EXIT ORDER' : '○ NO EXIT'}
        </span>
      </div>

      {/* Strike diagram */}
      <StrikeRangeDiagram legs={legs} pnlPercent={pnlPct} />

      {/* Legs text */}
      <div style={{ display: 'flex', gap: 6, marginBottom: 8, marginTop: 4 }}>
        {sells.map((s, i) => (
          <span key={`s${i}`} style={{
            fontSize: 10, fontWeight: 800, color: RED_BRIGHT, fontFamily: MONO,
            padding: '2px 5px', borderRadius: 3, background: `${RED}08`,
          }}>
            SELL {s}
          </span>
        ))}
        {buys.map((b, i) => (
          <span key={`b${i}`} style={{
            fontSize: 10, fontWeight: 800, color: GREEN_BRIGHT, fontFamily: MONO,
            padding: '2px 5px', borderRadius: 3, background: `${GREEN}08`,
          }}>
            BUY {b}
          </span>
        ))}
        <span style={{ marginLeft: 'auto', fontSize: 9, color: TEXT_DIM }}>
          {pos.quantity}×{pos.multiplier}
        </span>
      </div>

      {/* Metrics row */}
      <div style={{
        display: 'grid', gridTemplateColumns: 'repeat(4, 1fr)', gap: 8,
        padding: '8px 10px', borderRadius: 6,
        background: 'rgba(0,0,0,0.2)', marginBottom: 8,
      }}>
        <div>
          <div style={{ fontSize: 7, color: TEXT_DIM, fontWeight: 700, letterSpacing: '0.5px' }}>CREDIT</div>
          <div style={{ fontSize: 13, fontWeight: 900, color: GREEN_BRIGHT, fontFamily: MONO }}>
            ${credit.toFixed(2)}
          </div>
        </div>
        <div>
          <div style={{ fontSize: 7, color: TEXT_DIM, fontWeight: 700, letterSpacing: '0.5px' }}>CURRENT</div>
          <div style={{ fontSize: 13, fontWeight: 900, color: TEXT_PRIMARY, fontFamily: MONO }}>
            {currentVal != null ? `$${currentVal.toFixed(2)}` : `$${credit.toFixed(2)}`}
          </div>
        </div>
        <div>
          <div style={{ fontSize: 7, color: TEXT_DIM, fontWeight: 700, letterSpacing: '0.5px' }}>TARGET</div>
          <div style={{ fontSize: 13, fontWeight: 900, color: GOLD, fontFamily: MONO }}>
            ${targetPrice.toFixed(2)}
          </div>
        </div>
        <div>
          <div style={{ fontSize: 7, color: TEXT_DIM, fontWeight: 700, letterSpacing: '0.5px' }}>P&L</div>
          <div style={{ fontSize: 13, fontWeight: 900, color: pnlColor, fontFamily: MONO }}>
            {pnl !== 0 ? `${pnl >= 0 ? '+' : ''}$${pnl.toFixed(0)}` : '—'}
          </div>
        </div>
      </div>

      {/* Progress bar toward target */}
      <div style={{ marginBottom: 6 }}>
        <div style={{ display: 'flex', justifyContent: 'space-between', marginBottom: 3 }}>
          <span style={{ fontSize: 7, color: TEXT_DIM, fontWeight: 700 }}>TARGET PROGRESS</span>
          <span style={{
            fontSize: 8, fontWeight: 800, fontFamily: MONO,
            color: progress >= 75 ? GREEN : progress >= 40 ? GOLD : BLUE,
          }}>
            {progress.toFixed(0)}%
          </span>
        </div>
        <div style={{ height: 5, borderRadius: 3, background: 'rgba(255,255,255,0.04)', overflow: 'hidden' }}>
          <div style={{
            height: '100%', borderRadius: 3,
            width: `${progress}%`,
            background: progress >= 75
              ? `linear-gradient(90deg, ${GREEN}, ${GREEN_BRIGHT})`
              : progress >= 40
                ? `linear-gradient(90deg, ${GOLD}, #fbbf24)`
                : `linear-gradient(90deg, ${BLUE}, ${CYAN})`,
            transition: 'width 0.5s cubic-bezier(0.4, 0, 0.2, 1)',
            boxShadow: `0 0 8px ${progress >= 75 ? GREEN : progress >= 40 ? GOLD : BLUE}40`,
          }} />
        </div>
      </div>

      {/* Actions (visible on hover) */}
      {showActions && !modifying && (
        <div style={{ display: 'flex', gap: 4, marginTop: 6 }}>
          {hasCloseOrder && (
            <button className="sm-btn" onClick={() => { setModifying(true); setModPrice(targetPrice) }}
              style={{
                flex: 1, padding: '5px 0', borderRadius: 5, border: `1px solid ${BLUE}30`,
                background: `${BLUE}10`, color: BLUE, fontWeight: 800, fontSize: 9,
                cursor: 'pointer', fontFamily: MONO,
              }}>
              ✎ MODIFY
            </button>
          )}
          {hasCloseOrder && (
            <button className="sm-btn" onClick={() => onCancelExit(pos.trade_id)}
              style={{
                flex: 1, padding: '5px 0', borderRadius: 5, border: `1px solid ${GOLD}30`,
                background: `${GOLD}10`, color: GOLD, fontWeight: 800, fontSize: 9,
                cursor: 'pointer', fontFamily: MONO,
              }}>
              ✕ CANCEL EXIT
            </button>
          )}
          {!hasCloseOrder && pos.status === 'filled' && (
            <button className="sm-btn" onClick={() => onClose(pos.trade_id)}
              style={{
                flex: 1, padding: '5px 0', borderRadius: 5, border: `1px solid ${RED}30`,
                background: `${RED}10`, color: RED, fontWeight: 800, fontSize: 9,
                cursor: 'pointer', fontFamily: MONO,
              }}>
              ⚡ CLOSE MARKET
            </button>
          )}
        </div>
      )}

      {/* Modify mode */}
      {modifying && (
        <div style={{ display: 'flex', alignItems: 'center', gap: 4, marginTop: 6 }}>
          <button onClick={() => setModPrice(p => snapToTick(p - tick, tick))}
            style={{ width: 24, height: 24, borderRadius: 4, border: 'none', background: `${RED}20`, color: RED_BRIGHT, fontWeight: 900, fontSize: 13, cursor: 'pointer', fontFamily: MONO }}>
            −
          </button>
          <span style={{ fontSize: 12, fontWeight: 900, color: TEXT_PRIMARY, fontFamily: MONO, minWidth: 50, textAlign: 'center' }}>
            ${modPrice.toFixed(2)}
          </span>
          <button onClick={() => setModPrice(p => snapToTick(p + tick, tick))}
            style={{ width: 24, height: 24, borderRadius: 4, border: 'none', background: `${GREEN}20`, color: GREEN_BRIGHT, fontWeight: 900, fontSize: 13, cursor: 'pointer', fontFamily: MONO }}>
            +
          </button>
          <button className="sm-btn" onClick={() => { onModify(pos.trade_id, modPrice); setModifying(false) }}
            style={{ flex: 1, padding: '5px 0', borderRadius: 5, border: 'none', background: GREEN, color: BG_PAGE, fontWeight: 900, fontSize: 9, cursor: 'pointer', fontFamily: MONO }}>
            CONFIRM
          </button>
          <button onClick={() => setModifying(false)}
            style={{ padding: '5px 8px', borderRadius: 5, border: 'none', background: 'rgba(255,255,255,0.05)', color: TEXT_DIM, fontWeight: 800, fontSize: 9, cursor: 'pointer' }}>
            ✕
          </button>
        </div>
      )}
    </div>
  )
}

// ═══════════════════════════════════════════════════════════════════════════════
// WORKING ORDER ROW — Enhanced with bid/ask visualization
// ═══════════════════════════════════════════════════════════════════════════════

function WorkingOrderCard({ order, onCancel, onModify }: {
  order: WorkingOrder
  onCancel: (id: string) => void
  onModify: (id: string, price: number) => void
}) {
  const [modifying, setModifying] = useState(false)
  const [modPrice, setModPrice] = useState(order.limit_price || 0)

  const legs = parseLegs(order.legs_json || '[]')
  const { sells, buys } = formatLegsCompact(legs)
  const tick = getTickSize(order.symbol, modPrice || order.limit_price || 0)
  const currentPrice = order.current_value ?? order.bid ?? null
  const accentColor = strategyColor(order.strategy_type)

  // Price position indicator (where limit sits between bid/ask or vs current)
  const limitDiff = currentPrice != null ? ((order.limit_price - currentPrice) / currentPrice * 100) : null

  return (
    <div className="sm-card sm-panel" style={{
      padding: '12px 16px', borderRadius: 8,
      background: BG_CARD, border: `1px solid ${BORDER}`,
      display: 'flex', alignItems: 'center', gap: 12,
    }}>
      {/* Status indicator */}
      <div style={{
        width: 36, height: 36, borderRadius: 8,
        background: `${BLUE}10`, border: `1px solid ${BLUE}25`,
        display: 'flex', alignItems: 'center', justifyContent: 'center',
        flexShrink: 0,
      }}>
        <span style={{ fontSize: 9, fontWeight: 900, color: BLUE, fontFamily: MONO }}>
          {order.quantity}×
        </span>
      </div>

      {/* Info */}
      <div style={{ flex: 1, minWidth: 0 }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 6, marginBottom: 3 }}>
          <span style={{ fontSize: 11, fontWeight: 900, color: TEXT_PRIMARY }}>{order.symbol}</span>
          <span style={{
            fontSize: 8, fontWeight: 800, padding: '2px 5px', borderRadius: 3,
            background: `${accentColor}12`, color: accentColor,
          }}>
            {strategyShort(order.strategy_type)}
          </span>
          <span style={{ fontSize: 8, color: TEXT_DIM, fontFamily: MONO }}>
            {(order.trade_id || order.order_id || '').slice(0, 8)}
          </span>
        </div>
        <div style={{ display: 'flex', gap: 4, flexWrap: 'wrap' }}>
          {sells.map((s, i) => (
            <span key={`s${i}`} style={{ fontSize: 9, fontWeight: 700, color: RED_BRIGHT, fontFamily: MONO }}>S{s}</span>
          ))}
          {sells.length > 0 && buys.length > 0 && <span style={{ color: TEXT_MUTED, fontSize: 9 }}>·</span>}
          {buys.map((b, i) => (
            <span key={`b${i}`} style={{ fontSize: 9, fontWeight: 700, color: GREEN_BRIGHT, fontFamily: MONO }}>B{b}</span>
          ))}
        </div>
      </div>

      {/* Price section */}
      <div style={{ display: 'flex', alignItems: 'center', gap: 12, flexShrink: 0 }}>
        <div style={{ textAlign: 'right' }}>
          <div style={{ fontSize: 7, color: TEXT_DIM, fontWeight: 700 }}>LIMIT</div>
          <div style={{ fontSize: 13, fontWeight: 900, color: GOLD, fontFamily: MONO }}>
            ${order.limit_price?.toFixed(2) || '—'}
          </div>
        </div>
        {currentPrice != null && (
          <div style={{ textAlign: 'right' }}>
            <div style={{ fontSize: 7, color: TEXT_DIM, fontWeight: 700 }}>CURRENT</div>
            <div style={{ fontSize: 13, fontWeight: 900, color: TEXT_PRIMARY, fontFamily: MONO }}>
              ${currentPrice.toFixed(2)}
            </div>
          </div>
        )}
        {limitDiff != null && (
          <div style={{
            fontSize: 8, fontWeight: 800, fontFamily: MONO,
            color: limitDiff >= 0 ? GREEN : RED,
            padding: '2px 5px', borderRadius: 3,
            background: limitDiff >= 0 ? `${GREEN}10` : `${RED}10`,
          }}>
            {limitDiff >= 0 ? '+' : ''}{limitDiff.toFixed(1)}%
          </div>
        )}
      </div>

      {/* Broker badge */}
      <span style={{
        fontSize: 7, fontWeight: 800, padding: '3px 5px', borderRadius: 3,
        background: `${PURPLE}10`, color: PURPLE, letterSpacing: '0.5px',
        flexShrink: 0,
      }}>
        {order.execution_broker?.toUpperCase().slice(0, 5) || 'IBKR'}
      </span>

      {/* Actions */}
      {!modifying ? (
        <div style={{ display: 'flex', gap: 3, flexShrink: 0 }}>
          <button className="sm-btn" onClick={() => { setModifying(true); setModPrice(order.limit_price || 0) }}
            style={{ padding: '4px 8px', borderRadius: 4, border: `1px solid ${BLUE}25`, background: 'transparent', color: BLUE, fontWeight: 800, fontSize: 8, cursor: 'pointer', fontFamily: MONO }}>
            MODIFY
          </button>
          <button className="sm-btn" onClick={() => onCancel(order.trade_id || order.order_id)}
            style={{ padding: '4px 8px', borderRadius: 4, border: `1px solid ${RED}25`, background: 'transparent', color: RED, fontWeight: 800, fontSize: 8, cursor: 'pointer', fontFamily: MONO }}>
            CANCEL
          </button>
        </div>
      ) : (
        <div style={{ display: 'flex', alignItems: 'center', gap: 3, flexShrink: 0 }}>
          <button onClick={() => setModPrice(p => snapToTick(p - tick, tick))}
            style={{ width: 20, height: 20, borderRadius: 3, border: 'none', background: `${RED}20`, color: RED_BRIGHT, fontWeight: 900, fontSize: 11, cursor: 'pointer' }}>−</button>
          <span style={{ fontSize: 10, fontWeight: 900, color: TEXT_PRIMARY, fontFamily: MONO, minWidth: 42, textAlign: 'center' }}>${modPrice.toFixed(2)}</span>
          <button onClick={() => setModPrice(p => snapToTick(p + tick, tick))}
            style={{ width: 20, height: 20, borderRadius: 3, border: 'none', background: `${GREEN}20`, color: GREEN_BRIGHT, fontWeight: 900, fontSize: 11, cursor: 'pointer' }}>+</button>
          <button className="sm-btn" onClick={() => { onModify(order.trade_id || order.order_id, modPrice); setModifying(false) }}
            style={{ padding: '4px 8px', borderRadius: 4, border: 'none', background: GREEN, color: BG_PAGE, fontWeight: 900, fontSize: 8, cursor: 'pointer', fontFamily: MONO }}>OK</button>
          <button onClick={() => setModifying(false)}
            style={{ padding: '4px 6px', borderRadius: 3, border: 'none', background: 'transparent', color: TEXT_DIM, fontWeight: 800, fontSize: 9, cursor: 'pointer' }}>✕</button>
        </div>
      )}
    </div>
  )
}

// ═══════════════════════════════════════════════════════════════════════════════
// OPEN POSITION ROW — Table-based dense layout with inline actions
// ═══════════════════════════════════════════════════════════════════════════════

function OpenPositionRow({ num, pos, onClose, onModify, onCancelExit, onPlaceExit }: {
  num: number
  pos: SpreadPosition
  onClose: (id: string) => void
  onModify: (id: string, price: number) => void
  onCancelExit: (id: string) => void
  onPlaceExit: (id: string, targetPrice: number) => void
}) {
  const [modifying, setModifying] = useState(false)
  const [modPrice, setModPrice] = useState(0)
  const [expanded, setExpanded] = useState(false)
  const legs = parseLegs(pos.legs_json)
  const { sells, buys } = formatLegsCompact(legs)
  const credit = Math.abs(pos.open_fill_price ?? pos.net_price)
  const currentVal = pos.current_value
  const isCredit = pos.strategy_type === 'credit_spread' || pos.strategy_type === 'iron_condor'
  const targetPct = pos.take_profit_pct || 50
  const targetPrice = pos.close_order_price != null
    ? pos.close_order_price
    : isCredit ? credit * (1 - targetPct / 100) : credit * (1 + targetPct / 100)
  const pnl = pos.pnl_dollars ?? 0
  const pnlPct = pos.pnl_percent ?? 0
  const isNearTarget = pnlPct >= targetPct * 0.9
  const hasCloseOrder = !!pos.close_order_id
  const isUserManaged = (pos.management_policy ?? 'USER_MANAGED') === 'USER_MANAGED'
  const tick = getTickSize(pos.symbol, modPrice || targetPrice)
  const pnlColor = isNearTarget ? GOLD : pnl >= 0 ? GREEN_BRIGHT : RED_BRIGHT
  // Status label: EXIT ORDER (has resting close order) or NO EXIT (nothing placed yet)
  const posStatusLabel = pos.status === 'closing' ? 'CLOSING'
    : isNearTarget ? 'AT TARGET'
    : hasCloseOrder ? 'EXIT ORDER'
    : 'NO EXIT'
  const posStatusColor = pos.status === 'closing' ? CYAN
    : isNearTarget ? GOLD
    : hasCloseOrder ? GREEN
    : isUserManaged ? TEXT_MUTED   // USER_MANAGED with no exit — user's choice, grey not red
    : RED
  return (
    <>
      <div className="sm-row" style={{
        display: 'grid', gridTemplateColumns: '24px 50px 40px 135px 50px 62px 62px 58px 68px 52px 44px 42px 74px 68px 110px',
        alignItems: 'center', gap: 4,
        padding: '10px 14px',
        borderBottom: expanded ? 'none' : `1px solid ${BORDER}`,
        transition: 'background 0.15s',
      }}>
        <span style={{ fontSize: 11, fontWeight: 900, color: GOLD, fontFamily: MONO }}>{num}</span>
        <span style={{ fontSize: 13, fontWeight: 900, color: TEXT_PRIMARY }}>{pos.symbol}</span>
        <span style={{ fontSize: 9, fontWeight: 800, padding: '2px 4px', borderRadius: 4, background: `${directionLabel(pos.strategy_type, pos.direction).color}15`, color: directionLabel(pos.strategy_type, pos.direction).color, textAlign: 'center', border: `1px solid ${directionLabel(pos.strategy_type, pos.direction).color}20` }}>
          {directionLabel(pos.strategy_type, pos.direction).text}
        </span>
        <div style={{ display: 'flex', gap: 3, overflow: 'hidden' }}>
          {sells.map((s, i) => <span key={`s${i}`} style={{ fontSize: 12, fontWeight: 700, color: RED_BRIGHT, fontFamily: MONO }}>S{s}</span>)}
          {sells.length > 0 && buys.length > 0 && <span style={{ color: TEXT_MUTED, fontSize: 9 }}>·</span>}
          {buys.map((b, i) => <span key={`b${i}`} style={{ fontSize: 12, fontWeight: 700, color: GREEN_BRIGHT, fontFamily: MONO }}>B{b}</span>)}
        </div>
        <span style={{ fontSize: 12, fontWeight: 800, color: TEXT_PRIMARY, fontFamily: MONO }}>{pos.quantity}×{pos.multiplier}</span>
        <span style={{ fontSize: 13, fontWeight: 800, color: GREEN_BRIGHT, fontFamily: MONO }}>${credit.toFixed(2)}</span>
        <span style={{ fontSize: 13, fontWeight: 700, color: TEXT_PRIMARY, fontFamily: MONO }}>{currentVal != null ? `$${currentVal.toFixed(2)}` : '—'}</span>
        <span style={{ fontSize: 13, fontWeight: 800, color: GOLD, fontFamily: MONO }}>${targetPrice.toFixed(2)}</span>
        <div>
          <span style={{ fontSize: 14, fontWeight: 900, color: pnlColor, fontFamily: MONO, display: 'block' }}>
            {pnl !== 0 ? `${pnl >= 0 ? '+' : ''}$${Math.abs(pnl).toFixed(0)}` : '$0'}
          </span>
          <PnlProgressBar pnlPct={pnlPct} targetPct={targetPct} />
        </div>
        <span style={{ fontSize: 12, fontWeight: 800, color: pnlColor, fontFamily: MONO }}>
          {pnlPct !== 0 ? `${pnlPct > 0 ? '+' : ''}${pnlPct.toFixed(0)}%` : '0%'}
        </span>
        <span style={{ fontSize: 10, fontWeight: 600, color: TEXT_SECONDARY, fontFamily: MONO }}>
          {formatHeld((pos as any).open_fill_time || (pos as any).created_at)}
        </span>
        <span style={{ fontSize: 9, fontWeight: 800, color: PURPLE }}>
          {((pos as any).execution_broker || 'ibkr').toUpperCase().slice(0, 4)}
        </span>
        {/* Status */}
        <span style={{ fontSize: 8, fontWeight: 900, padding: '3px 5px', borderRadius: 4, background: `${posStatusColor}12`, color: posStatusColor, border: `1px solid ${posStatusColor}25`, textAlign: 'center', whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>
          {isNearTarget && <span style={{ display: 'inline-block', animation: 'sm-pulse 1s ease-in-out infinite', marginRight: 2 }}>●</span>}
          {posStatusLabel}
        </span>
        <span style={{ fontSize: 9, fontWeight: 700, color: CYAN, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
          {isUserManaged
            ? <span style={{ color: PURPLE, fontWeight: 800, fontSize: 8, letterSpacing: '0.3px' }}>USER</span>
            : <span style={{ color: CYAN, fontSize: 9, fontWeight: 700, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', display: 'block' }}>{pos.strategy_name || 'ENGINE'}</span>
          }
        </span>
        {/* Actions */}
        <div>
          {!modifying ? (
            <div style={{ display: 'flex', gap: 3 }}>
              {hasCloseOrder ? (
                <button className="sm-btn" onClick={() => { setModifying(true); setModPrice(pos.close_order_price ?? targetPrice) }}
                  style={{ padding: '3px 7px', borderRadius: 4, border: `1px solid ${BLUE}30`, background: `${BLUE}10`, color: BLUE, fontWeight: 800, fontSize: 9, cursor: 'pointer', fontFamily: MONO }}>Mod</button>
              ) : (
                <button className="sm-btn" onClick={() => onPlaceExit(pos.trade_id, targetPrice)}
                  style={{ padding: '3px 7px', borderRadius: 4, border: `1px solid ${GREEN}40`, background: `${GREEN}12`, color: GREEN, fontWeight: 900, fontSize: 9, cursor: 'pointer', fontFamily: MONO }}>+ Exit</button>
              )}
              <button className="sm-btn" onClick={() => onClose(pos.trade_id)}
                style={{ padding: '3px 7px', borderRadius: 4, border: `1px solid ${RED}30`, background: `${RED}10`, color: RED, fontWeight: 800, fontSize: 9, cursor: 'pointer', fontFamily: MONO }}>Close</button>
              <button onClick={() => setExpanded(e => !e)}
                style={{ padding: '3px 5px', background: 'none', border: 'none', color: TEXT_MUTED, cursor: 'pointer', fontSize: 10 }}>{expanded ? '▲' : '▼'}</button>
            </div>
          ) : (
            <div style={{ display: 'flex', alignItems: 'center', gap: 2 }}>
              <button onClick={() => setModPrice(p => snapToTick(p - tick, tick))} style={{ width: 18, height: 18, borderRadius: 3, border: 'none', background: `${RED}20`, color: RED_BRIGHT, fontWeight: 900, fontSize: 10, cursor: 'pointer' }}>−</button>
              <input type="number" value={modPrice} onChange={e => { const v = parseFloat(e.target.value); if (!isNaN(v)) setModPrice(v) }} step={tick}
                style={{ width: 50, height: 18, borderRadius: 3, border: `1px solid ${BORDER_GLOW}`, background: 'rgba(0,0,0,0.4)', color: TEXT_PRIMARY, fontWeight: 900, fontSize: 10, fontFamily: MONO, textAlign: 'center', outline: 'none' }} />
              <button onClick={() => setModPrice(p => snapToTick(p + tick, tick))} style={{ width: 18, height: 18, borderRadius: 3, border: 'none', background: `${GREEN}20`, color: GREEN_BRIGHT, fontWeight: 900, fontSize: 10, cursor: 'pointer' }}>+</button>
              <button className="sm-btn" onClick={() => { onModify(pos.trade_id, modPrice); setModifying(false) }} style={{ padding: '2px 6px', borderRadius: 3, border: 'none', background: GREEN, color: BG_PAGE, fontWeight: 900, fontSize: 9, cursor: 'pointer' }}>OK</button>
              <button onClick={() => setModifying(false)} style={{ padding: '2px 4px', borderRadius: 3, border: 'none', background: 'transparent', color: TEXT_DIM, fontSize: 10, cursor: 'pointer' }}>✕</button>
            </div>
          )}
        </div>
      </div>
      {expanded && <SpreadDetailPanel trade={pos} onClose={() => setExpanded(false)} />}
    </>
  )
}


// ═══════════════════════════════════════════════════════════════════════════════
// SHARED UX COMPONENTS — Detail panel, empty states, skeletons (Tasks 3.3-3.7)
// ═══════════════════════════════════════════════════════════════════════════════

// SpreadDetailPanel — inline expand drawer shown under any row
function SpreadDetailPanel({ trade, onClose }: { trade: any; onClose: () => void }) {
  const legs = parseLegs(trade.legs_json || '[]')
  const credit = Math.abs(trade.open_fill_price || trade.net_price || 0)
  return (
    <div style={{
      background: 'rgba(10,16,30,0.98)', borderRadius: 8,
      border: `1px solid ${BORDER_GLOW}`,
      margin: '0 0 4px', padding: '14px 18px',
      animation: 'sm-slide-in 0.18s ease',
    }}>
      <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 12 }}>
        <span style={{ fontSize: 10, fontWeight: 900, color: PURPLE, letterSpacing: '1px' }}>▸ {trade.trade_id || '—'}</span>
        <button onClick={onClose} style={{ background: 'none', border: 'none', color: TEXT_MUTED, cursor: 'pointer', fontSize: 14, padding: 0 }}>✕</button>
      </div>
      <div style={{ display: 'flex', gap: 20, marginBottom: 12, flexWrap: 'wrap' }}>
        {trade.created_at && <span style={{ fontSize: 10, color: TEXT_DIM }}><span style={{ color: TEXT_MUTED }}>Placed: </span>{formatTime(trade.created_at)}</span>}
        {(trade.open_fill_time || trade.fill_time) && <span style={{ fontSize: 10, color: TEXT_DIM }}><span style={{ color: TEXT_MUTED }}>Filled: </span>{formatTime(trade.open_fill_time || trade.fill_time)}</span>}
        {trade.open_order_id && <span style={{ fontSize: 10, color: TEXT_DIM, fontFamily: MONO }}><span style={{ color: TEXT_MUTED }}>Order: </span>#{trade.open_order_id}</span>}
        {trade.execution_broker && <span style={{ fontSize: 10, color: PURPLE, fontWeight: 700 }}>{trade.execution_broker.toUpperCase()}</span>}
      </div>
      {legs.length > 0 && (
        <div style={{ marginBottom: 10 }}>
          <div style={{ fontSize: 9, fontWeight: 900, color: TEXT_MUTED, letterSpacing: '1px', marginBottom: 5 }}>LEGS</div>
          <div style={{ display: 'grid', gridTemplateColumns: '60px 60px 55px 70px 70px', gap: 3, borderRadius: 4, overflow: 'hidden' }}>
            {['ACTION','STRIKE','RIGHT','BID','ASK'].map(h => (
              <span key={h} style={{ fontSize: 8, fontWeight: 900, color: TEXT_MUTED, padding: '4px 6px', background: 'rgba(255,255,255,0.02)' }}>{h}</span>
            ))}
            {legs.map((leg: any, i: number) => (
              [
                <span key={`a${i}`} style={{ fontSize: 11, fontWeight: 800, color: leg.action === 'SELL' ? RED_BRIGHT : GREEN_BRIGHT, padding: '4px 6px', background: 'rgba(0,0,0,0.2)', fontFamily: MONO }}>{leg.action}</span>,
                <span key={`s${i}`} style={{ fontSize: 12, fontWeight: 700, color: TEXT_PRIMARY, padding: '4px 6px', background: 'rgba(0,0,0,0.2)', fontFamily: MONO }}>{leg.strike}</span>,
                <span key={`r${i}`} style={{ fontSize: 11, color: leg.right === 'C' ? CYAN : PURPLE, padding: '4px 6px', background: 'rgba(0,0,0,0.2)' }}>{leg.right === 'C' ? 'CALL' : 'PUT'}</span>,
                <span key={`b${i}`} style={{ fontSize: 11, color: TEXT_SECONDARY, padding: '4px 6px', background: 'rgba(0,0,0,0.2)', fontFamily: MONO }}>{leg.bid != null ? `$${leg.bid.toFixed(2)}` : '—'}</span>,
                <span key={`k${i}`} style={{ fontSize: 11, color: TEXT_SECONDARY, padding: '4px 6px', background: 'rgba(0,0,0,0.2)', fontFamily: MONO }}>{leg.ask != null ? `$${leg.ask.toFixed(2)}` : '—'}</span>,
              ]
            ))}
          </div>
        </div>
      )}
      {trade.close_order_id && (
        <div style={{ padding: '8px 12px', borderRadius: 6, background: `${GREEN}08`, border: `1px solid ${GREEN}20`, fontSize: 10, color: TEXT_SECONDARY, marginBottom: 8 }}>
          <span style={{ color: GREEN, fontWeight: 800 }}>CLOSE ORDER: </span>
          ${(trade.close_order_price || 0).toFixed(2)} limit
          <span style={{ color: TEXT_MUTED, marginLeft: 8 }}>#{trade.close_order_id}</span>
        </div>
      )}
      <div style={{ display: 'flex', gap: 12, flexWrap: 'wrap' }}>
        {trade.take_profit_pct != null && <span style={{ fontSize: 9, color: TEXT_DIM }}><span style={{ color: GREEN, fontWeight: 700 }}>Target: </span>{trade.take_profit_pct}%</span>}
        {trade.stop_loss_pct != null && <span style={{ fontSize: 9, color: TEXT_DIM }}><span style={{ color: RED, fontWeight: 700 }}>Stop: </span>{trade.stop_loss_pct}%</span>}
        {credit > 0 && <span style={{ fontSize: 9, color: TEXT_DIM }}><span style={{ color: GOLD, fontWeight: 700 }}>Entry: </span>${credit.toFixed(2)}</span>}
      </div>
    </div>
  )
}

// SpreadEmptyState — honest empty section (Task 3.6)
function SpreadEmptyState({ icon, title, subtitle }: { icon: string; title: string; subtitle: string }) {
  return (
    <div style={{ padding: '32px 20px', borderRadius: 10, textAlign: 'center', background: BG_CARD, border: `1px dashed ${BORDER_GLOW}`, marginBottom: 4 }}>
      <div style={{ fontSize: 26, marginBottom: 8, opacity: 0.25 }}>{icon}</div>
      <div style={{ fontSize: 12, color: TEXT_DIM, fontWeight: 700 }}>{title}</div>
      <div style={{ fontSize: 10, color: TEXT_MUTED, marginTop: 4, lineHeight: 1.5 }}>{subtitle}</div>
    </div>
  )
}

// SkeletonRow — loading placeholder (Task 3.7)
function SkeletonRow({ cols = 6 }: { cols?: number }) {
  return (
    <div style={{ display: 'flex', gap: 12, padding: '14px 16px', borderBottom: `1px solid ${BORDER}`, animation: 'sm-pulse 1.6s ease-in-out infinite' }}>
      {Array.from({ length: cols }, (_, i) => (
        <div key={i} style={{ height: 12, borderRadius: 3, background: 'rgba(148,163,184,0.06)', flex: i === 0 ? '0 0 60px' : i === cols - 1 ? '0 0 90px' : 1 }} />
      ))}
    </div>
  )
}

// StatusBadge — coloured status with optional pulse animation
function StatusBadge({ status }: { status: string }) {
  const s = (status || '').toLowerCase()
  let color = TEXT_MUTED, label = status.toUpperCase(), pulse = false
  if (s === 'pending_fill' || s === 'submitted') { color = GOLD; label = 'PENDING FILL'; pulse = true }
  else if (s === 'filled') { color = GREEN; label = 'OPEN' }
  else if (s === 'closing') { color = CYAN; label = 'CLOSING'; pulse = true }
  else if (s === 'rejected') { color = RED; label = 'REJECTED' }
  else if (s === 'cancelled') { color = TEXT_DIM; label = 'CANCELLED' }
  return (
    <span style={{ fontSize: 8, fontWeight: 900, padding: '3px 6px', borderRadius: 4, background: `${color}12`, color, border: `1px solid ${color}25`, display: 'inline-flex', alignItems: 'center', gap: 3 }}>
      {pulse && <span style={{ width: 4, height: 4, borderRadius: '50%', background: color, display: 'inline-block', animation: 'sm-pulse 1.2s ease-in-out infinite' }} />}
      {label}
    </span>
  )
}

// humanExitReason — maps enum codes to readable strings (Task 3.4)
function humanExitReason(reason: string): { label: string; color: string } {
  const r = (reason || '').toLowerCase()
  if (r.includes('target') || r === 'target_hit') return { label: 'Profit target', color: GREEN }
  if (r.includes('shield') || r.includes('gamma')) return { label: 'Shield exit', color: GOLD }
  if (r.includes('max_loss') || r.includes('stop_loss') || r.includes('stop')) return { label: 'Stop loss', color: RED }
  if (r.includes('expire') || r.includes('expired')) return { label: 'Expired', color: TEXT_MUTED }
  if (r.includes('manual') || r.includes('flatten')) return { label: 'Manual close', color: CYAN }
  if (r.includes('breach')) return { label: 'Breach shield', color: RED }
  if (r.includes('time') || r.includes('eod')) return { label: 'Time stop', color: GOLD }
  if (r.includes('external')) return { label: 'External close', color: TEXT_SECONDARY }
  if (r) return { label: reason, color: TEXT_DIM }
  return { label: '—', color: TEXT_MUTED }
}

// PnlProgressBar — shows progress toward profit target (Task 3.2)
function PnlProgressBar({ pnlPct, targetPct }: { pnlPct: number; targetPct: number }) {
  const safeTarget = Math.max(targetPct, 1)
  const progress = Math.min(Math.max(pnlPct / safeTarget, 0), 1.5)
  const isNearTarget = pnlPct >= safeTarget * 0.9
  const barColor = isNearTarget ? GOLD : pnlPct > 0 ? GREEN : RED
  return (
    <div style={{ height: 3, borderRadius: 2, background: 'rgba(148,163,184,0.08)', overflow: 'hidden', marginTop: 3 }}>
      <div style={{ height: '100%', borderRadius: 2, width: `${Math.min(progress * 100, 100)}%`, background: barColor, transition: 'width 0.4s ease, background 0.3s ease', boxShadow: isNearTarget ? `0 0 6px ${GOLD}60` : undefined }} />
    </div>
  )
}

// ═══════════════════════════════════════════════════════════════════════════════
// WORKING ORDER ROW — Table-based dense layout for monitoring
// ═══════════════════════════════════════════════════════════════════════════════

function WorkingOrderRow({ order, onCancel, onModify }: {
  order: WorkingOrder
  onCancel: (id: string) => void
  onModify: (id: string, price: number) => void
}) {
  const [modifying, setModifying] = useState(false)
  const [modPrice, setModPrice] = useState(order.limit_price || 0)
  const [expanded, setExpanded] = useState(false)
  const legs = parseLegs(order.legs_json || '[]')
  const { sells, buys } = formatLegsCompact(legs)
  const tick = getTickSize(order.symbol, modPrice || order.limit_price || 0)
  const currentPrice = (order.current_value ?? order.bid) as number | null | undefined
  const delta = currentPrice != null ? currentPrice - (order.limit_price || 0) : null
  const deltaColor = delta == null ? TEXT_MUTED : delta > 0 ? RED_BRIGHT : delta < 0 ? GREEN_BRIGHT : TEXT_MUTED
  return (
    <>
      <div className="sm-row" style={{
        display: 'grid', gridTemplateColumns: '68px 48px 42px 148px 40px 68px 68px 52px 68px 78px 128px',
        alignItems: 'center', gap: 5,
        padding: '11px 14px',
        borderBottom: expanded ? 'none' : `1px solid ${BORDER}`,
        transition: 'background 0.15s',
      }}>
        <span style={{ fontSize: 10, color: TEXT_MUTED, fontFamily: MONO, fontWeight: 600 }}>
          {(order.trade_id || order.order_id || '').slice(0, 8)}
        </span>
        <span style={{ fontSize: 13, fontWeight: 900, color: TEXT_PRIMARY }}>{order.symbol}</span>
        <span style={{ fontSize: 9, fontWeight: 800, padding: '3px 4px', borderRadius: 4, background: `${directionLabel(order.strategy_type, order.direction || '').color}15`, color: directionLabel(order.strategy_type, order.direction || '').color, textAlign: 'center', border: `1px solid ${directionLabel(order.strategy_type, order.direction || '').color}20` }}>
          {directionLabel(order.strategy_type, order.direction || '').text}
        </span>
        <div style={{ display: 'flex', gap: 3, overflow: 'hidden' }}>
          {sells.map((s, i) => <span key={`s${i}`} style={{ fontSize: 11, fontWeight: 700, color: RED_BRIGHT, fontFamily: MONO }}>S{s}</span>)}
          {sells.length > 0 && buys.length > 0 && <span style={{ color: TEXT_MUTED, fontSize: 9 }}>·</span>}
          {buys.map((b, i) => <span key={`b${i}`} style={{ fontSize: 11, fontWeight: 700, color: GREEN_BRIGHT, fontFamily: MONO }}>B{b}</span>)}
        </div>
        <span style={{ fontSize: 13, fontWeight: 800, color: TEXT_PRIMARY, fontFamily: MONO, textAlign: 'center' }}>{order.quantity}</span>
        {/* LIMIT with fill-proximity bar */}
        <div>
          <span style={{ fontSize: 13, fontWeight: 900, color: GOLD, fontFamily: MONO, display: 'block' }}>${order.limit_price?.toFixed(2) || '—'}</span>
          {currentPrice != null && order.limit_price != null && order.limit_price > 0 && (
            <div style={{ height: 2, borderRadius: 1, background: 'rgba(148,163,184,0.08)', overflow: 'hidden', marginTop: 2 }}>
              <div style={{
                height: '100%', borderRadius: 1,
                // Credit spread: limit is a credit (positive). Market spread current_value shows cost-to-close.
                // Lower current_value = closer to profitable fill. Bar fills as market approaches limit.
                width: `${Math.min(100, Math.max(0, ((currentPrice as number) / order.limit_price) * 100))}%`,
                background: (currentPrice as number) <= order.limit_price ? GREEN : GOLD,
                transition: 'width 0.4s ease',
              }} />
            </div>
          )}
        </div>
        <span style={{ fontSize: 13, fontWeight: 700, color: currentPrice != null ? TEXT_PRIMARY : TEXT_MUTED, fontFamily: MONO }}>
          {currentPrice != null ? `$${(currentPrice as number).toFixed(2)}` : '—'}
        </span>
        {/* Δ from limit — green if moving in our favor (spread value dropping = more profit on credit spread) */}
        <span style={{ fontSize: 12, fontWeight: 700, color: deltaColor, fontFamily: MONO }}>
          {delta != null ? `${delta > 0 ? '+' : ''}${delta.toFixed(2)}` : '—'}
        </span>
        <StatusBadge status={order.status} />
        <span style={{ fontSize: 10, color: TEXT_DIM, fontFamily: MONO }}>
          {order.created_at ? formatHeld(order.created_at) : '—'}
        </span>
        <div>
          {!modifying ? (
            <div style={{ display: 'flex', gap: 4 }}>
              <button className="sm-btn" onClick={() => { setModifying(true); setModPrice(order.limit_price || 0) }}
                style={{ padding: '4px 8px', borderRadius: 4, border: `1px solid ${BLUE}30`, background: `${BLUE}10`, color: BLUE, fontWeight: 800, fontSize: 9, cursor: 'pointer', fontFamily: MONO }}>Modify</button>
              <button className="sm-btn" onClick={() => onCancel(order.trade_id || order.order_id || '')}
                style={{ padding: '4px 8px', borderRadius: 4, border: `1px solid ${RED}30`, background: `${RED}10`, color: RED, fontWeight: 800, fontSize: 9, cursor: 'pointer', fontFamily: MONO }}>Cancel</button>
              <button onClick={() => setExpanded(e => !e)}
                style={{ padding: '4px 6px', background: 'none', border: 'none', color: TEXT_MUTED, cursor: 'pointer', fontSize: 10 }}>{expanded ? '▲' : '▼'}</button>
            </div>
          ) : (
            <div style={{ display: 'flex', alignItems: 'center', gap: 3 }}>
              <button onClick={() => setModPrice(p => snapToTick(p - tick, tick))} style={{ width: 20, height: 20, borderRadius: 3, border: 'none', background: `${RED}20`, color: RED_BRIGHT, fontWeight: 900, fontSize: 11, cursor: 'pointer' }}>−</button>
              <input type="number" value={modPrice} onChange={e => { const v = parseFloat(e.target.value); if (!isNaN(v)) setModPrice(v) }} step={tick}
                style={{ width: 52, height: 20, borderRadius: 3, border: `1px solid ${BORDER_GLOW}`, background: 'rgba(0,0,0,0.4)', color: TEXT_PRIMARY, fontWeight: 900, fontSize: 11, fontFamily: MONO, textAlign: 'center', outline: 'none' }} />
              <button onClick={() => setModPrice(p => snapToTick(p + tick, tick))} style={{ width: 20, height: 20, borderRadius: 3, border: 'none', background: `${GREEN}20`, color: GREEN_BRIGHT, fontWeight: 900, fontSize: 11, cursor: 'pointer' }}>+</button>
              <button className="sm-btn" onClick={() => { onModify(order.trade_id || order.order_id || '', modPrice); setModifying(false) }} style={{ padding: '3px 6px', borderRadius: 3, border: 'none', background: GREEN, color: BG_PAGE, fontWeight: 900, fontSize: 9, cursor: 'pointer' }}>OK</button>
              <button onClick={() => setModifying(false)} style={{ padding: '2px 4px', borderRadius: 3, border: 'none', background: 'transparent', color: TEXT_DIM, fontSize: 10, cursor: 'pointer' }}>✕</button>
            </div>
          )}
        </div>
      </div>
      {expanded && <SpreadDetailPanel trade={order} onClose={() => setExpanded(false)} />}
    </>
  )
}


// ═══════════════════════════════════════════════════════════════════════════════
// QUICK PLACE BUTTON — Floating action with slide-out form
// ═══════════════════════════════════════════════════════════════════════════════

function QuickPlaceButton({ onRefresh }: { onRefresh: () => void }) {
  const [open, setOpen] = useState(false)
  const [symbol, setSymbol] = useState('ES')
  const [direction, setDirection] = useState<'PUT' | 'CALL'>('PUT')
  const [width, setWidth] = useState(5)
  const [quantity, setQuantity] = useState(1)
  const [target, setTarget] = useState(50)
  const [delta, setDelta] = useState(0.30)
  const [broker, setBroker] = useState('ibkr')
  const [orderType, setOrderType] = useState<'limit' | 'market'>('limit')
  const [submitting, setSubmitting] = useState(false)
  const [result, setResult] = useState<string | null>(null)

  const handleSubmit = async () => {
    setSubmitting(true); setResult(null)
    try {
      const res = await fetch('/api/v2/manual/spread-quick-order', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          symbol, strategy_type: 'credit_spread', direction,
          delta_target: delta, width, quantity,
          price_mode: orderType === 'market' ? 'market' : 'mid',
          order_type: orderType,
          broker, take_profit_pct: target, stop_loss_pct: 100,
        }),
      })
      const data = await res.json()
      if (res.ok && data.status !== 'error') {
        setResult('✓ Submitted')
        setTimeout(() => { setOpen(false); setResult(null); onRefresh() }, 1200)
      } else {
        setResult(`✗ ${data.message || 'Failed'}`)
      }
    } catch (e) {
      setResult('✗ Network error')
    } finally { setSubmitting(false) }
  }

  const selectStyle = (active: boolean, color: string): React.CSSProperties => ({
    flex: 1, padding: '5px 0', borderRadius: 4, border: 'none',
    background: active ? `${color}20` : 'rgba(255,255,255,0.03)',
    color: active ? color : TEXT_DIM,
    fontWeight: 800, fontSize: 9, cursor: 'pointer', fontFamily: MONO,
    transition: 'all 0.15s ease',
  })

  return (
    <div style={{ position: 'relative' }}>
      <button className="sm-btn" onClick={() => setOpen(!open)}
        style={{
          padding: '8px 16px', borderRadius: 6,
          background: `linear-gradient(135deg, ${GREEN}20, ${CYAN}10)`,
          border: `1px solid ${GREEN}40`,
          color: GREEN_BRIGHT, fontWeight: 800, fontSize: 10,
          cursor: 'pointer', fontFamily: MONO, letterSpacing: '0.3px',
          boxShadow: `0 2px 12px ${GREEN}15`,
        }}>
        ⚡ QUICK SPREAD
      </button>

      {open && (
        <div className="sm-panel" style={{
          position: 'absolute', top: 44, right: 0, zIndex: 100,
          background: BG_CARD, border: `1px solid ${BORDER_GLOW}`,
          borderRadius: 10, padding: 16, width: 300,
          boxShadow: '0 12px 40px rgba(0,0,0,0.6), 0 0 1px rgba(255,255,255,0.1)',
          backdropFilter: 'blur(16px)',
        }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 6, marginBottom: 12 }}>
            <span style={{ fontSize: 10, fontWeight: 900, color: GREEN_BRIGHT }}>⚡ QUICK CREDIT SPREAD</span>
            <button onClick={() => setOpen(false)} style={{ marginLeft: 'auto', background: 'none', border: 'none', color: TEXT_DIM, cursor: 'pointer', fontSize: 14 }}>×</button>
          </div>

          {/* Symbol */}
          <div style={{ marginBottom: 10 }}>
            <div style={{ fontSize: 8, color: TEXT_DIM, fontWeight: 700, marginBottom: 4 }}>SYMBOL</div>
            <div style={{ display: 'flex', gap: 3 }}>
              {['ES', 'NQ', 'SPX', 'SPY', 'QQQ'].map(s => (
                <button key={s} onClick={() => setSymbol(s)} style={selectStyle(symbol === s, CYAN)}>{s}</button>
              ))}
            </div>
          </div>

          {/* Direction */}
          <div style={{ marginBottom: 10 }}>
            <div style={{ fontSize: 8, color: TEXT_DIM, fontWeight: 700, marginBottom: 4 }}>DIRECTION</div>
            <div style={{ display: 'flex', gap: 3 }}>
              <button onClick={() => setDirection('PUT')} style={selectStyle(direction === 'PUT', RED)}>PUT</button>
              <button onClick={() => setDirection('CALL')} style={selectStyle(direction === 'CALL', GREEN)}>CALL</button>
            </div>
          </div>

          {/* Delta */}
          <div style={{ marginBottom: 10 }}>
            <div style={{ fontSize: 8, color: TEXT_DIM, fontWeight: 700, marginBottom: 4 }}>DELTA</div>
            <div style={{ display: 'flex', gap: 3 }}>
              {[0.10, 0.20, 0.30, 0.40, 0.50].map(d => (
                <button key={d} onClick={() => setDelta(d)} style={selectStyle(delta === d, BLUE)}>{d.toFixed(2)}</button>
              ))}
            </div>
          </div>

          {/* Width + Qty */}
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 8, marginBottom: 10 }}>
            <div>
              <div style={{ fontSize: 8, color: TEXT_DIM, fontWeight: 700, marginBottom: 4 }}>WIDTH</div>
              <div style={{ display: 'flex', gap: 3 }}>
                {[5, 10, 25].map(w => (
                  <button key={w} onClick={() => setWidth(w)} style={selectStyle(width === w, PURPLE)}>{w}</button>
                ))}
              </div>
            </div>
            <div>
              <div style={{ fontSize: 8, color: TEXT_DIM, fontWeight: 700, marginBottom: 4 }}>QTY</div>
              <div style={{ display: 'flex', gap: 3 }}>
                {[1, 2, 3, 5].map(q => (
                  <button key={q} onClick={() => setQuantity(q)} style={selectStyle(quantity === q, TEXT_PRIMARY)}>{q}</button>
                ))}
              </div>
            </div>
          </div>

          {/* Broker */}
          <div style={{ marginBottom: 10 }}>
            <div style={{ fontSize: 8, color: TEXT_DIM, fontWeight: 700, marginBottom: 4 }}>BROKER</div>
            <div style={{ display: 'flex', gap: 3 }}>
              {[{ id: 'ibkr', l: 'IBKR' }, { id: 'schwab', l: 'SCHWAB' }, { id: 'tastytrade', l: 'TASTY' }, { id: 'tradier', l: 'TRADIER' }].map(b => (
                <button key={b.id} onClick={() => setBroker(b.id)} style={selectStyle(broker === b.id, PURPLE)}>{b.l}</button>
              ))}
            </div>
          </div>

          {/* Target */}
          <div style={{ marginBottom: 14 }}>
            <div style={{ fontSize: 8, color: TEXT_DIM, fontWeight: 700, marginBottom: 4 }}>PROFIT TARGET</div>
            <div style={{ display: 'flex', gap: 3 }}>
              {[25, 50, 75].map(t => (
                <button key={t} onClick={() => setTarget(t)} style={selectStyle(target === t, GOLD)}>{t}%</button>
              ))}
            </div>
          </div>

          {/* Order Type */}
          <div style={{ marginBottom: 10 }}>
            <div style={{ fontSize: 8, color: TEXT_DIM, fontWeight: 700, marginBottom: 4 }}>ORDER TYPE</div>
            <div style={{ display: 'flex', gap: 3 }}>
              <button onClick={() => setOrderType('limit')} style={selectStyle(orderType === 'limit', BLUE)}>LMT</button>
              <button onClick={() => setOrderType('market')} style={selectStyle(orderType === 'market', GOLD)}>MKT</button>
            </div>
          </div>

          {/* Submit */}
          <button className="sm-btn" onClick={handleSubmit} disabled={submitting}
            style={{
              width: '100%', padding: '10px 0', borderRadius: 6, border: 'none',
              background: submitting ? TEXT_MUTED : `linear-gradient(135deg, ${GREEN}, ${CYAN})`,
              color: BG_PAGE, fontWeight: 900, fontSize: 11,
              cursor: submitting ? 'not-allowed' : 'pointer', fontFamily: MONO,
              letterSpacing: '0.5px',
              boxShadow: submitting ? 'none' : `0 4px 16px ${GREEN}30`,
            }}>
            {submitting ? '⏳ SUBMITTING...' : `SELL ${direction} SPREAD · ${symbol} · ${delta}Δ · ${width}W`}
          </button>

          {result && (
            <div style={{
              marginTop: 8, padding: '6px 10px', borderRadius: 4, textAlign: 'center',
              fontSize: 9, fontWeight: 700, fontFamily: MONO,
              color: result.startsWith('✓') ? GREEN_BRIGHT : RED_BRIGHT,
              background: result.startsWith('✓') ? `${GREEN}10` : `${RED}10`,
            }}>
              {result}
            </div>
          )}
        </div>
      )}
    </div>
  )
}

// ═══════════════════════════════════════════════════════════════════════════════
// P&L RING — Central hero visualization
// ═══════════════════════════════════════════════════════════════════════════════

function PnlRing({ unrealized, realized, maxProfit }: { unrealized: number; realized: number; maxProfit: number }) {
  const total = unrealized + realized
  const progressPct = maxProfit > 0 ? Math.min(100, Math.max(0, (total / maxProfit) * 100)) : 0
  const color = total >= 0 ? GREEN : RED

  return (
    <div style={{ display: 'flex', alignItems: 'center', gap: 16 }}>
      <ProgressRing percent={progressPct} size={90} stroke={7} color={color}>
        <span style={{ fontSize: 16, fontWeight: 900, color, fontFamily: MONO }}>
          {total >= 0 ? '+' : ''}${Math.abs(total).toFixed(0)}
        </span>
        <span style={{ fontSize: 7, color: TEXT_DIM, fontWeight: 700 }}>TOTAL P&L</span>
      </ProgressRing>
      <div>
        <div style={{ marginBottom: 6 }}>
          <span style={{ fontSize: 8, color: TEXT_DIM, display: 'block', fontWeight: 700 }}>UNREALIZED</span>
          <span style={{ fontSize: 14, fontWeight: 900, color: unrealized >= 0 ? GREEN_BRIGHT : RED_BRIGHT, fontFamily: MONO }}>
            {unrealized >= 0 ? '+' : ''}${unrealized.toFixed(0)}
          </span>
        </div>
        <div>
          <span style={{ fontSize: 8, color: TEXT_DIM, display: 'block', fontWeight: 700 }}>REALIZED TODAY</span>
          <span style={{ fontSize: 14, fontWeight: 900, color: realized >= 0 ? GREEN_BRIGHT : RED_BRIGHT, fontFamily: MONO }}>
            {realized >= 0 ? '+' : ''}${realized.toFixed(0)}
          </span>
        </div>
      </div>
    </div>
  )
}

// ═══════════════════════════════════════════════════════════════════════════════
// SECTION DIVIDER — Elegant section separator
// ═══════════════════════════════════════════════════════════════════════════════

function SectionDivider({ title, count, icon, color }: { title: string; count: number; icon: string; color: string }) {
  return (
    <div className="sm-section-header" style={{
      display: 'flex', alignItems: 'center', gap: 10, margin: '24px 0 14px',
      padding: '10px 0',
      // @ts-ignore
      '--accent': color,
    } as React.CSSProperties}>
      <div style={{
        width: 30, height: 30, borderRadius: 8,
        background: `linear-gradient(135deg, ${color}15, ${color}08)`,
        border: `1px solid ${color}30`,
        display: 'flex', alignItems: 'center', justifyContent: 'center',
        fontSize: 13, boxShadow: `0 0 12px ${color}10`,
      }}>
        {icon}
      </div>
      <span style={{ fontSize: 13, fontWeight: 900, color, letterSpacing: '1.2px' }}>{title}</span>
      <span style={{
        fontSize: 11, fontWeight: 900, color: BG_PAGE, 
        background: `linear-gradient(135deg, ${color}, ${color}cc)`,
        padding: '3px 9px', borderRadius: 12, minWidth: 22, textAlign: 'center',
        boxShadow: `0 2px 8px ${color}30`,
      }}>
        {count}
      </span>
      <div style={{ flex: 1, height: 1, background: `linear-gradient(90deg, ${color}25, transparent 80%)` }} />
    </div>
  )
}

// ═══════════════════════════════════════════════════════════════════════════════
// CLOSED TRADE ROW
// ═══════════════════════════════════════════════════════════════════════════════

function ClosedTradeRow({ num, trade }: { num: number; trade: ClosedTrade }) {
  const [expanded, setExpanded] = useState(false)
  const legs = parseLegs(trade.legs_json || '[]')
  const { sells, buys } = formatLegsCompact(legs)
  const credit = Math.abs((trade as any).open_fill_price || trade.net_price || 0)
  const closePrice = trade.close_price ?? null
  const qty = trade.quantity ?? 1
  const multiplier = (trade as any).multiplier ?? 100
  const isDebit = trade.strategy_type === 'straddle' || trade.strategy_type === 'strangle'
  const exitReason = trade.exit_reason || ''
  const hasClosePrice = closePrice != null && closePrice > 0
  const estimatedClosePrice = !hasClosePrice && credit > 0
    ? (trade.max_loss && multiplier > 0 && qty > 0 ? (trade.max_loss / (multiplier * qty)) + credit : null)
    : null
  const displayClosePrice = hasClosePrice ? closePrice! : estimatedClosePrice
  const hasRealizedPnl = (trade.realized_pnl ?? trade.pnl_dollars) != null
  const computedPnl = hasRealizedPnl
    ? (trade.realized_pnl ?? trade.pnl_dollars ?? 0)
    : displayClosePrice != null
      ? isDebit ? (displayClosePrice - credit) * multiplier * qty : (credit - displayClosePrice) * multiplier * qty
      : 0
  const pnl = computedPnl
  const pnlUnknown = !hasRealizedPnl && displayClosePrice == null
  // P&L percent
  const entryValue = credit * multiplier * qty
  const pnlPct = entryValue > 0 && !pnlUnknown ? (pnl / entryValue) * 100 : null
  const exitInfo = humanExitReason(exitReason)
  const pnlColor = pnlUnknown ? GOLD : pnl >= 0 ? GREEN_BRIGHT : RED_BRIGHT
  return (
    <>
      <div className="sm-row" style={{
        display: 'grid', gridTemplateColumns: '24px 50px 40px 135px 62px 62px 72px 46px 44px 40px 90px 60px 76px',
        alignItems: 'center', gap: 5,
        padding: '10px 14px', borderRadius: 4,
        borderBottom: expanded ? 'none' : `1px solid ${BORDER}`,
        transition: 'background 0.15s', cursor: 'pointer',
      }} onClick={() => setExpanded(e => !e)}>
        <span style={{ fontSize: 11, fontWeight: 900, color: TEXT_MUTED, fontFamily: MONO }}>{num}</span>
        <span style={{ fontSize: 13, fontWeight: 900, color: TEXT_PRIMARY }}>{trade.symbol}</span>
        <span style={{ fontSize: 9, fontWeight: 800, padding: '2px 4px', borderRadius: 4, background: `${directionLabel(trade.strategy_type, (trade as any).direction || '').color}15`, color: directionLabel(trade.strategy_type, (trade as any).direction || '').color, textAlign: 'center', border: `1px solid ${directionLabel(trade.strategy_type, (trade as any).direction || '').color}20` }}>
          {directionLabel(trade.strategy_type, (trade as any).direction || '').text}
        </span>
        <div style={{ display: 'flex', gap: 3, overflow: 'hidden' }}>
          {sells.map((s, i) => <span key={`s${i}`} style={{ fontSize: 12, fontWeight: 700, color: RED_BRIGHT, fontFamily: MONO }}>S{s}</span>)}
          {sells.length > 0 && buys.length > 0 && <span style={{ color: TEXT_MUTED, fontSize: 9 }}>·</span>}
          {buys.map((b, i) => <span key={`b${i}`} style={{ fontSize: 12, fontWeight: 700, color: GREEN_BRIGHT, fontFamily: MONO }}>B{b}</span>)}
        </div>
        <span style={{ fontSize: 12, fontWeight: 700, color: GREEN_BRIGHT, fontFamily: MONO }}>${credit.toFixed(2)}</span>
        <span style={{ fontSize: 12, fontWeight: 700, color: hasClosePrice ? TEXT_PRIMARY : displayClosePrice ? TEXT_MUTED : TEXT_DIM, fontFamily: MONO }}>
          {displayClosePrice != null ? `$${displayClosePrice.toFixed(2)}` : '—'}
        </span>
        <span style={{ fontSize: 13, fontWeight: 900, fontFamily: MONO, color: pnlColor }}>
          {pnlUnknown ? '⚠ N/A' : `${pnl >= 0 ? '+' : ''}$${pnl.toFixed(0)}`}
        </span>
        {/* P&L % — new column */}
        <span style={{ fontSize: 11, fontWeight: 800, color: pnlColor, fontFamily: MONO }}>
          {pnlPct != null ? `${pnlPct >= 0 ? '+' : ''}${pnlPct.toFixed(0)}%` : '—'}
        </span>
        <span style={{ fontSize: 10, fontWeight: 700, color: TEXT_SECONDARY, fontFamily: MONO }}>
          {formatHeld((trade as any).open_fill_time || (trade as any).created_at, trade.close_fill_time)}
        </span>
        <span style={{ fontSize: 9, fontWeight: 800, color: PURPLE }}>
          {((trade as any).execution_broker || 'ibkr').toUpperCase().slice(0, 4)}
        </span>
        {/* Human-readable exit reason */}
        <span style={{ fontSize: 9, fontWeight: 700, color: exitInfo.color, padding: '2px 5px', borderRadius: 4, background: `${exitInfo.color}10`, border: `1px solid ${exitInfo.color}20`, whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>
          {exitInfo.label}
        </span>
        <span style={{ fontSize: 10, color: TEXT_MUTED, fontFamily: MONO }}>
          {formatTime(trade.closed_at || trade.close_fill_time)}
        </span>
        <span style={{ color: TEXT_MUTED, fontSize: 10 }}>{expanded ? '▲' : '▼'}</span>
      </div>
      {expanded && <SpreadDetailPanel trade={trade} onClose={() => setExpanded(false)} />}
    </>
  )
}

// ═══════════════════════════════════════════════════════════════════════════════
// WIN/LOSS STREAK — Visual trade history indicator
// ═══════════════════════════════════════════════════════════════════════════════

function WinLossStreak({ trades }: { trades: ClosedTrade[] }) {
  const recent = trades.slice(0, 20)
  if (recent.length === 0) return null

  const wins = recent.filter(t => {
    const credit = Math.abs(t.net_price || 0)
    const closePrice = t.close_price ?? 0
    const isDebit = t.strategy_type === 'straddle' || t.strategy_type === 'strangle'
    const pnl = closePrice > 0
      ? isDebit ? (closePrice - credit) : (credit - closePrice)
      : (t.realized_pnl ?? t.pnl_dollars ?? 0)
    return pnl >= 0
  }).length
  const winRate = recent.length > 0 ? (wins / recent.length) * 100 : 0

  return (
    <div className="sm-panel" style={{
      padding: '12px 16px', borderRadius: 10,
      background: BG_CARD, border: `1px solid ${BORDER}`,
    }}>
      <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 8 }}>
        <span style={{ fontSize: 9, fontWeight: 800, color: TEXT_DIM, letterSpacing: '1px' }}>STREAK</span>
        <span style={{ fontSize: 10, fontWeight: 900, color: winRate >= 60 ? GREEN : winRate >= 40 ? GOLD : RED, fontFamily: MONO }}>
          {winRate.toFixed(0)}% W/R
        </span>
        <span style={{ fontSize: 8, color: TEXT_MUTED }}>({wins}/{recent.length})</span>
      </div>
      <div style={{ display: 'flex', gap: 2, flexWrap: 'wrap' }}>
        {recent.map((t, i) => {
          const credit = Math.abs(t.net_price || 0)
          const closePrice = t.close_price ?? 0
          const isDebit = t.strategy_type === 'straddle' || t.strategy_type === 'strangle'
          const pnl = closePrice > 0
            ? isDebit ? (closePrice - credit) : (credit - closePrice)
            : (t.realized_pnl ?? t.pnl_dollars ?? 0)
          const isWin = pnl >= 0
          return (
            <div key={i} style={{
              width: 10, height: 16, borderRadius: 2,
              background: isWin ? `${GREEN}30` : `${RED}30`,
              border: `1px solid ${isWin ? GREEN : RED}40`,
              transition: 'transform 0.15s',
            }}
              title={`${isWin ? '+' : ''}$${(pnl * 100 * (t.quantity ?? 1)).toFixed(0)}`}
            />
          )
        })}
      </div>
    </div>
  )
}

// ═══════════════════════════════════════════════════════════════════════════════
// MAIN PAGE COMPONENT
// ═══════════════════════════════════════════════════════════════════════════════

// ═══════════════════════════════════════════════════════════════════════════════
export default function SpreadManagerPage() {
  const [positions, setPositions] = useState<SpreadPosition[]>([])
  const [workingOrders, setWorkingOrders] = useState<WorkingOrder[]>([])
  const [history, setHistory] = useState<ClosedTrade[]>([])
  const [loading, setLoading] = useState(true)
  const [lastUpdate, setLastUpdate] = useState<Date>(new Date())
  const [wsConnected, setWsConnected] = useState(false)
  const pollRef = useRef<ReturnType<typeof setInterval> | null>(null)

  // Inject CSS animations
  useEffect(() => { injectStyles() }, [])

  // ── Working order mapper (raw API → WorkingOrder) ──────────────────────
  function mapWorkingOrder(o: any): WorkingOrder {
    return {
      order_id:         o.order_id || o.open_order_id || o.trade_id,
      trade_id:         o.trade_id,
      symbol:           o.symbol,
      strategy_type:    o.strategy_type,
      direction:        o.direction || '',
      legs_json:        o.legs_json || '[]',
      action:           o.direction === 'CALL' ? 'SELL CALL SPREAD'
                        : o.direction === 'PUT' ? 'SELL PUT SPREAD'
                        : o.direction || 'SELL',
      quantity:         o.quantity,
      limit_price:      Math.abs(o.net_price || 0),
      current_value:    o.current_value ?? null,
      status:           o.status,
      execution_broker: o.execution_broker,
      created_at:       o.created_at,
      is_spread:        true,
    }
  }

  // ── REST reconciliation (full state from server) ───────────────────────
  // This is the fallback path. The primary path is the WS events below.
  const refresh = useCallback(async () => {
    try {
      const [posData, histData, workingData] = await Promise.all([
        fetchSpreadPositions(),
        fetch('/api/v2/manual/spread-history').then(r => r.ok ? r.json() : { trades: [] }).catch(() => ({ trades: [] })),
        fetch('/api/v2/manual/spread-working-orders').then(r => r.ok ? r.json() : { orders: [] }).catch(() => ({ orders: [] })),
      ])
      setPositions(posData?.positions || [])
      setHistory(histData?.trades || [])
      setWorkingOrders((workingData?.orders || []).map(mapWorkingOrder))
      setLastUpdate(new Date())
    } catch (e) {
      console.error('[SpreadManager] refresh error:', e)
    } finally {
      setLoading(false)
    }
  }, [])

  // ── SpreadEventBus WS event handler ───────────────────────────────────
  // Primary update path — reacts to events within < 1s of broker events.
  const handleSpreadEvent = useCallback((event: SpreadWsEvent) => {
    const p = event.payload as any

    switch (event.type) {

      case 'snapshot': {
        // Full state snapshot sent on connect / reconnect
        const snap = p as { working_orders?: any[]; open_positions?: any[]; history?: any[] }
        if (Array.isArray(snap.working_orders)) {
          setWorkingOrders(snap.working_orders.map(mapWorkingOrder))
        }
        if (Array.isArray(snap.open_positions)) {
          setPositions(snap.open_positions)
        }
        if (Array.isArray(snap.history)) {
          setHistory(snap.history)
        }
        setLoading(false)
        setLastUpdate(new Date())
        break
      }

      case 'order_submitted': {
        // New working order — add to top of list (if not already present)
        const newOrder = mapWorkingOrder(p)
        setWorkingOrders(prev => {
          if (prev.some(o => o.trade_id === p.trade_id)) return prev
          return [newOrder, ...prev]
        })
        setLastUpdate(new Date())
        break
      }

      case 'order_filled': {
        // Remove from working orders, add to open positions
        setWorkingOrders(prev => prev.filter(o => o.trade_id !== p.trade_id))
        setPositions(prev => {
          if (prev.some(pos => (pos as any).trade_id === p.trade_id)) return prev
          return [p, ...prev]
        })
        setLastUpdate(new Date())
        break
      }

      case 'order_cancelled': {
        setWorkingOrders(prev => prev.filter(o => o.trade_id !== p.trade_id))
        setLastUpdate(new Date())
        break
      }

      case 'position_closed': {
        // Remove from positions, prepend to history
        setPositions(prev => prev.filter(pos => (pos as any).trade_id !== p.trade_id))
        setHistory(prev => [p, ...prev])
        setLastUpdate(new Date())
        break
      }

      case 'price_tick': {
        // In-place value/P&L updates — no row replacement
        const ticks: Array<{ trade_id: string; current_value?: number | null; pnl_dollars?: number | null; pnl_percent?: number | null }> =
          p.ticks || []
        if (ticks.length === 0) break
        const tickMap = new Map(ticks.map(t => [t.trade_id, t]))

        setPositions(prev => prev.map(pos => {
          const tick = tickMap.get((pos as any).trade_id)
          if (!tick) return pos
          return {
            ...pos,
            current_value: tick.current_value ?? (pos as any).current_value,
            pnl_dollars:   tick.pnl_dollars  ?? (pos as any).pnl_dollars,
            pnl_percent:   tick.pnl_percent  ?? (pos as any).pnl_percent,
          } as any
        }))

        setWorkingOrders(prev => prev.map(o => {
          const tick = tickMap.get(o.trade_id || '')
          if (!tick) return o
          return { ...o, current_value: tick.current_value ?? o.current_value }
        }))
        break
      }

      default:
        break
    }
  }, [])

  // ── Subscribe to /ws/spreads (WS-first primary path) ──────────────────
  const { connected: wsConn } = useSpreadWebSocket(handleSpreadEvent)

  useEffect(() => { setWsConnected(wsConn) }, [wsConn])

  // ── Reconciliation poll (5s fallback — keeps state fresh if WS misses events)
  useEffect(() => {
    refresh()  // Initial load
    pollRef.current = setInterval(refresh, 5000)
    return () => { if (pollRef.current) clearInterval(pollRef.current) }
  }, [refresh])

  // ── Derived data ───────────────────────────────────────────────────────
  const openPositions = useMemo(() =>
    positions.filter(p => p.status === 'filled' || p.status === 'closing'), [positions])

  const totalUnrealizedPnl = useMemo(() =>
    openPositions.reduce((sum, p) => sum + (p.pnl_dollars ?? 0), 0), [openPositions])

  const closedToday = useMemo(() => history.filter(t => {
    const ts = t.closed_at || t.close_fill_time
    if (!ts) return true
    const d = new Date(ts)
    const today = new Date()
    return d.toDateString() === today.toDateString()
  }), [history])

  const realizedPnl = useMemo(() => closedToday.reduce((sum, t) => {
    const credit = Math.abs((t as any).open_fill_price || t.net_price || 0)
    const closePrice = t.close_price ?? 0
    const qty = t.quantity ?? 1
    const multiplier = (t as any).multiplier ?? 100
    const isDebit = t.strategy_type === 'straddle' || t.strategy_type === 'strangle'
    if (closePrice > 0) {
      return sum + (isDebit ? (closePrice - credit) * multiplier * qty : (credit - closePrice) * multiplier * qty)
    }
    return sum + (t.realized_pnl ?? t.pnl_dollars ?? 0)
  }, 0), [closedToday])

  const capitalAtRisk = useMemo(() =>
    openPositions.reduce((sum, p) => sum + (p.max_loss ?? 0), 0), [openPositions])

  const maxProfit = useMemo(() =>
    openPositions.reduce((sum, p) => sum + (p.max_profit ?? 0), 0), [openPositions])

  // ── Action handlers ────────────────────────────────────────────────────
  const [actionError, setActionError] = useState<string | null>(null)
  useEffect(() => {
    if (!actionError) return
    const t = setTimeout(() => setActionError(null), 4000)
    return () => clearTimeout(t)
  }, [actionError])

  const handleClose = async (tradeId: string) => {
    try {
      await closeSpread({ trade_id: tradeId, confirm: true })
      refresh()
    } catch (e: any) { setActionError(e?.message || 'Close failed') }
  }

  const handleModify = async (tradeId: string, price: number) => {
    try {
      await modifyCloseOrder({ trade_id: tradeId, new_price: price, confirm: true })
      refresh()
    } catch (e: any) { setActionError(e?.message || 'Modify failed') }
  }

  const handleCancelExit = async (tradeId: string) => {
    try {
      await cancelCloseOrder(tradeId)
      refresh()
    } catch (e: any) { setActionError(e?.message || 'Cancel failed') }
  }

  const handlePlaceExit = async (tradeId: string, targetPrice: number) => {
    // Place a resting close order at targetPrice for a USER_MANAGED position
    try {
      await modifyCloseOrder({ trade_id: tradeId, new_price: targetPrice, confirm: true })
      refresh()
    } catch (e: any) { setActionError(e?.message || 'Place exit failed') }
  }

  const handleCancelOrder = async (tradeId: string) => {
    try {
      await fetch('/api/v2/manual/spread-cancel-open', {
        method: 'POST', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ trade_id: tradeId, confirm: true }),
      })
      refresh()
    } catch (e: any) { setActionError(e?.message || 'Cancel order failed') }
  }

  const handleModifyOrder = async (orderId: string, price: number) => {
    try {
      await fetch('/api/v2/manual/spread-modify-open', {
        method: 'POST', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ trade_id: orderId, new_price: price, confirm: true }),
      })
      refresh()
    } catch (e: any) { setActionError(e?.message || 'Modify order failed') }
  }

  // ── Loading state ──────────────────────────────────────────────────────
  if (loading) {
    return (
      <div style={{
        minHeight: '100vh', background: BG_PAGE,
        display: 'flex', alignItems: 'center', justifyContent: 'center',
        flexDirection: 'column', gap: 12,
      }}>
        <div style={{
          width: 40, height: 40, borderRadius: '50%',
          border: `3px solid ${BORDER}`, borderTopColor: PURPLE,
          animation: 'sm-pulse 1s linear infinite',
        }} />
        <span style={{ fontSize: 11, color: TEXT_DIM, fontFamily: MONO }}>Loading spread terminal...</span>
      </div>
    )
  }

  // ── RENDER ─────────────────────────────────────────────────────────────
  return (
    <div style={{
      minHeight: '100vh', 
      background: `linear-gradient(175deg, ${BG_PAGE} 0%, #030812 100%)`,
      color: TEXT_PRIMARY,
      fontFamily: SANS, fontSize: 15, lineHeight: 1.5,
      padding: '0 24px 48px',
    }}>

      {/* ═══════════ HEADER BAR ═══════════ */}
      <div style={{
        display: 'flex', alignItems: 'center', gap: 16,
        padding: '18px 0', borderBottom: `1px solid ${BORDER}`,
        marginBottom: 24, position: 'sticky', top: 0,
        background: `linear-gradient(180deg, ${BG_PAGE} 80%, transparent)`,
        zIndex: 50,
        backdropFilter: 'blur(12px) saturate(1.3)',
      }}>
        {/* Title */}
        <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
          <div style={{
            width: 36, height: 36, borderRadius: 10,
            background: `linear-gradient(135deg, ${PURPLE}25, ${BLUE}15)`,
            border: `1px solid ${PURPLE}35`,
            display: 'flex', alignItems: 'center', justifyContent: 'center',
            fontSize: 16, boxShadow: `0 0 16px ${PURPLE}15`,
          }}>◈</div>
          <div>
            <div style={{ fontSize: 18, fontWeight: 900, color: TEXT_PRIMARY, letterSpacing: '-0.4px' }}>
              SPREAD COMMAND CENTER
            </div>
            <div style={{ fontSize: 10, color: TEXT_DIM, fontWeight: 600, letterSpacing: '0.5px' }}>
              Multi-Leg Position Control Terminal
            </div>
          </div>
        </div>

        {/* Live indicator */}
        {/* Live indicator — shows WS connection state */}
        <div style={{ display: 'flex', alignItems: 'center', gap: 6, marginLeft: 12 }}>
          <PulseDot color={wsConnected ? GREEN : GOLD} size={6} />
          <span style={{ fontSize: 8, color: wsConnected ? GREEN : GOLD, fontWeight: 700, letterSpacing: '0.5px' }}>
            {wsConnected ? 'LIVE' : 'POLLING'}
          </span>
        </div>

        {/* Spacer */}
        <div style={{ flex: 1 }} />

        {/* Last update — stale warning if > 10s */}
        <span style={{ fontSize: 9, fontFamily: MONO, color: (Date.now() - lastUpdate.getTime() > 10000) ? GOLD : TEXT_MUTED }}>
          {(Date.now() - lastUpdate.getTime() > 10000) ? '⚠ ' : ''}
          {lastUpdate.toLocaleTimeString('en-US', { hour12: false })}
        </span>
        {/* Quick place */}
        <QuickPlaceButton onRefresh={refresh} />

        {/* Refresh */}
        <button className="sm-btn" onClick={refresh} style={{
          padding: '6px 12px', borderRadius: 6,
          background: 'rgba(255,255,255,0.03)', border: `1px solid ${BORDER}`,
          color: TEXT_SECONDARY, fontWeight: 700, fontSize: 9,
          cursor: 'pointer', fontFamily: MONO,
        }}>
          ↻ REFRESH
        </button>
      </div>

      {/* Error toast */}
      {actionError && (
        <div style={{
          padding: '8px 14px', marginBottom: 12, borderRadius: 8,
          background: `${RED}10`, border: `1px solid ${RED}30`,
          color: RED_BRIGHT, fontSize: 10, fontWeight: 700, fontFamily: MONO,
          display: 'flex', alignItems: 'center', gap: 6,
          animation: 'sm-slide-in 0.2s ease',
        }}>
          <span>✗</span> {actionError}
        </div>
      )}

      {/* ═══════════ HERO SECTION — Dashboard Overview ═══════════ */}
      <div style={{
        display: 'grid', gridTemplateColumns: 'repeat(4, 1fr)',
        gap: 12, marginBottom: 20,
      }}>
        <HeroMetric
          label="Open Positions" value={String(openPositions.length)}
          color={PURPLE} icon="📊"
          subtext={openPositions.length > 0 ? `${openPositions.filter(p => !!p.close_order_id).length} with exit orders` : 'No active spreads'}
          glow={openPositions.length > 0}
        />
        <HeroMetric
          label="Unrealized P&L"
          value={`${totalUnrealizedPnl >= 0 ? '+' : ''}$${Math.abs(totalUnrealizedPnl).toFixed(0)}`}
          color={totalUnrealizedPnl >= 0 ? GREEN_BRIGHT : RED_BRIGHT}
          icon={totalUnrealizedPnl >= 0 ? '📈' : '📉'}
          subtext={capitalAtRisk > 0 ? `Risk: $${capitalAtRisk.toFixed(0)}` : undefined}
        />
        <HeroMetric
          label="Closed Today" value={String(closedToday.length)}
          color={BLUE} icon="✓"
          subtext={closedToday.length > 0 ? `P&L: ${realizedPnl >= 0 ? '+' : ''}$${realizedPnl.toFixed(0)}` : 'No fills today'}
        />
        <HeroMetric
          label="Working Orders" value={String(workingOrders.length)}
          color={GOLD} icon="⏳"
          subtext={workingOrders.length > 0 ? 'Pending fill' : 'No pending orders'}
        />
      </div>

      {/* ═══════════ SESSION + P&L + STREAK ROW ═══════════ */}
      <div style={{ display: 'grid', gridTemplateColumns: 'auto 1fr 1fr', gap: 12, marginBottom: 20 }}>
        {/* Session Clock */}
        <div className="sm-panel" style={{
          padding: '14px 20px', borderRadius: 12,
          background: BG_CARD, border: `1px solid ${BORDER}`,
          display: 'flex', alignItems: 'center',
        }}>
          <SessionClock />
        </div>
        {/* P&L Ring */}
        <div className="sm-panel" style={{
          padding: '14px 20px', borderRadius: 12,
          background: BG_CARD, border: `1px solid ${BORDER}`,
        }}>
          <PnlRing unrealized={totalUnrealizedPnl} realized={realizedPnl} maxProfit={maxProfit || 1000} />
        </div>
        {/* Win/Loss Streak */}
        <WinLossStreak trades={history} />
      </div>

      {/* ═══════════ WORKING ORDERS — Always visible ═══════════ */}
      <SectionDivider title="WORKING ORDERS" count={workingOrders.length} icon="⏳" color={BLUE} />
      <div className="sm-panel" style={{
        borderRadius: 10, background: BG_CARD, border: `1px solid ${BORDER}`,
        overflow: 'hidden', marginBottom: 4,
      }}>
        {loading ? (
          <>{Array.from({length: 3}, (_, i) => <SkeletonRow key={i} cols={8} />)}</>
        ) : workingOrders.length === 0 ? (
          <SpreadEmptyState icon="⏳" title="No working spread orders" subtitle={"Place a spread from ⚡ Quick Spread or the Manual Orders page"} />
        ) : (
          <>
            {/* Table header */}
            <div style={{
              display: 'grid', gridTemplateColumns: '68px 48px 42px 148px 40px 68px 68px 52px 68px 78px 128px',
              gap: 5, padding: '8px 12px',
              background: 'rgba(0,0,0,0.3)', borderBottom: `1px solid ${BORDER}`,
            }}>
              {['TRADE', 'SYM', 'DIR', 'LEGS', 'QTY', 'LIMIT', 'CURRENT', 'Δ', 'STATUS', 'TIME', 'ACTIONS'].map(h => (
                <span key={h} style={{
                  fontSize: 9, fontWeight: 900, color: TEXT_MUTED,
                  letterSpacing: '1px', textTransform: 'uppercase',
                }}>{h}</span>
              ))}
            </div>
            {/* Order rows */}
            {workingOrders.map(order => (
              <WorkingOrderRow
                key={order.order_id}
                order={order}
                onCancel={handleCancelOrder}
                onModify={handleModifyOrder}
              />
            ))}
          </>
        )}
      </div>

      {/* ═══════════ OPEN POSITIONS ═══════════ */}
      <SectionDivider
        title="OPEN POSITIONS"
        count={openPositions.length}
        icon="◈"
        color={openPositions.length > 0 ? GREEN : TEXT_DIM}
      />
      {loading ? (
        <><div className="sm-panel" style={{ borderRadius: 12, background: BG_CARD, border: `1px solid ${BORDER}`, overflow: 'hidden', marginBottom: 12 }}>{Array.from({length: 3}, (_, i) => <SkeletonRow key={i} cols={10} />)}</div></>
      ) : openPositions.length === 0 ? (
        <SpreadEmptyState icon="◈" title="No open spread positions" subtitle={"Working orders will appear above when you place a spread"} />
      ) : (
        <>
          {/* Summary table for quick scanning */}
          <div className="sm-panel" style={{
            borderRadius: 12, background: BG_CARD, border: `1px solid ${BORDER}`,
            overflow: 'hidden', marginBottom: 12,
            boxShadow: '0 4px 24px rgba(0,0,0,0.2)',
          }}>
            {/* Table header */}
            <div style={{
              display: 'grid', gridTemplateColumns: '24px 50px 40px 135px 50px 62px 62px 58px 68px 52px 44px 42px 74px 68px 110px',
              gap: 4, padding: '10px 14px',
              background: 'linear-gradient(180deg, rgba(0,0,0,0.4), rgba(0,0,0,0.25))',
              borderBottom: `1px solid rgba(148,163,184,0.06)`,
            }}>
              {['#', 'SYM', 'DIR', 'LEGS', 'QTY', 'CREDIT', 'CURRENT', 'TARGET', 'P&L', 'P&L %', 'HELD', 'BRK', 'ORIGIN', 'STATUS', 'ACTIONS'].map(h => (
                <span key={h} style={{
                  fontSize: 9, fontWeight: 900, color: TEXT_MUTED,
                  letterSpacing: '1px', textTransform: 'uppercase',
                }}>{h}</span>
              ))}
            </div>
            {/* Position rows */}
            {openPositions.map((pos, idx) => (
              <OpenPositionRow
                key={pos.trade_id}
                num={idx + 1}
                pos={pos}
                onClose={handleClose}
                onModify={handleModify}
                onCancelExit={handleCancelExit}
                onPlaceExit={handlePlaceExit}
              />
            ))}
          </div>
        </>
      )}

      {/* ═══════════ CLOSED TRADES ═══════════ */}
      <SectionDivider title="TRADE HISTORY" count={history.length} icon="📋" color={TEXT_DIM} />
      {loading ? (
        <div className="sm-panel" style={{ borderRadius: 12, background: BG_CARD, border: `1px solid ${BORDER}`, overflow: 'hidden' }}>{Array.from({length: 5}, (_, i) => <SkeletonRow key={i} cols={9} />)}</div>
      ) : history.length === 0 ? (
        <SpreadEmptyState icon="≡" title="No completed spread trades yet" subtitle="Your closed spreads will appear here after fills and closures" />
      ) : (
        <div className="sm-panel" style={{
          borderRadius: 12, background: BG_CARD, border: `1px solid ${BORDER}`,
          overflow: 'hidden',
        }}>
          {/* Table header */}
          <div style={{
            display: 'grid', gridTemplateColumns: '24px 50px 40px 135px 62px 62px 72px 46px 44px 40px 90px 60px 76px',
            gap: 6, padding: '8px 12px',
            background: 'rgba(0,0,0,0.3)', borderBottom: `1px solid ${BORDER}`,
          }}>
            {['#', 'SYM', 'DIR', 'LEGS', 'CREDIT', 'CLOSE', 'P&L', 'P&L%', 'HELD', 'BRK', 'EXIT', 'TIME', ''].map(h => (
              <span key={h} style={{
                fontSize: 9, fontWeight: 900, color: TEXT_MUTED,
                letterSpacing: '1px', textTransform: 'uppercase',
              }}>{h}</span>
            ))}
          </div>
          {/* Rows */}
          <div style={{ maxHeight: 400, overflowY: 'auto' }}>
            {history.slice(0, 30).map((trade, idx) => (
              <ClosedTradeRow key={trade.trade_id} num={idx + 1} trade={trade} />
            ))}
          </div>
          {history.length > 30 && (
            <div style={{
              padding: '8px', textAlign: 'center', fontSize: 9, color: TEXT_DIM,
              borderTop: `1px solid ${BORDER}`,
            }}>
              Showing 30 of {history.length} trades
            </div>
          )}
        </div>
      )}
    </div>
  )
}
