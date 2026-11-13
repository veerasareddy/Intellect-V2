/**
 * VixBadge — Elite VIX Fear Gauge
 *
 * Features:
 *  • SVG arc gauge ring around the circle (fills based on VIX 0–40 scale)
 *  • 5-tier color regime: teal → green → amber → orange → red
 *  • Large value with flash-scale animation on every tick
 *  • Directional arrow (▲/▼) + signed delta (e.g. +0.32) — persists until
 *    next change, fades after 8s of no movement
 *  • Mini 12-bar sparkline history at the bottom
 *  • Continuous breathing glow; extreme (>30) gets urgent pulse
 *  • Outer decorative halo ring
 */
import { useEffect, useRef, useState, useCallback } from 'react'
import { useVix } from '../../hooks/useVix'

// ─────────────────────────────────────────────────────────────────────────────
// Keyframes — injected once into <head>
// ─────────────────────────────────────────────────────────────────────────────
const STYLE_ID = 'vix-badge-kf-v3'
if (typeof document !== 'undefined' && !document.getElementById(STYLE_ID)) {
  const s = document.createElement('style')
  s.id = STYLE_ID
  s.textContent = `
    @keyframes vix-num-flash {
      0%   { transform: scale(1.22); }
      55%  { transform: scale(1.05); }
      100% { transform: scale(1); }
    }
    @keyframes vix-delta-in {
      0%   { opacity: 0; transform: translateY(5px) scale(0.75); }
      100% { opacity: 1; transform: translateY(0) scale(1); }
    }
    @keyframes vix-delta-fade {
      0%   { opacity: 1; }
      100% { opacity: 0; }
    }
    @keyframes vix-breathe {
      0%, 100% { opacity: 0.55; }
      50%       { opacity: 1; }
    }
    @keyframes vix-extreme {
      0%, 100% { box-shadow: 0 0 10px 2px rgba(239,68,68,0.45), 0 0 26px 5px rgba(239,68,68,0.18); }
      50%       { box-shadow: 0 0 22px 7px rgba(239,68,68,0.80), 0 0 48px 14px rgba(239,68,68,0.38); }
    }
    @keyframes vix-skeleton-pulse {
      0%, 100% { opacity: 0.35; }
      50%       { opacity: 0.60; }
    }
  `
  document.head.appendChild(s)
}

// ─────────────────────────────────────────────────────────────────────────────
// Regime palette — 5 tiers
// ─────────────────────────────────────────────────────────────────────────────
interface Palette {
  text: string
  border: string
  borderOuter: string
  glow: string
  glowWide: string
  arcColor: string
  label: string
  labelColor: string
  bgGrad: string
  extreme: boolean
  arrowUp: string
  arrowDown: string
}

function palette(v: number): Palette {
  if (v > 30) return {
    text: '#fca5a5', border: 'rgba(239,68,68,0.85)', borderOuter: 'rgba(239,68,68,0.28)',
    glow: 'rgba(239,68,68,0.0)', glowWide: 'rgba(239,68,68,0.0)',
    arcColor: '#ef4444',
    label: 'EXTREME', labelColor: '#fca5a5',
    bgGrad: 'radial-gradient(circle at 38% 32%, rgba(239,68,68,0.30) 0%, rgba(127,29,29,0.20) 55%, rgba(8,14,22,0.97) 100%)',
    extreme: true, arrowUp: '#fca5a5', arrowDown: '#86efac',
  }
  if (v > 25) return {
    text: '#fdba74', border: 'rgba(249,115,22,0.75)', borderOuter: 'rgba(249,115,22,0.22)',
    glow: '0 0 10px 2px rgba(249,115,22,0.40)', glowWide: '0 0 20px 5px rgba(249,115,22,0.28)',
    arcColor: '#f97316',
    label: 'HIGH', labelColor: '#fdba74',
    bgGrad: 'radial-gradient(circle at 38% 32%, rgba(249,115,22,0.24) 0%, rgba(124,45,18,0.16) 55%, rgba(8,14,22,0.97) 100%)',
    extreme: false, arrowUp: '#fdba74', arrowDown: '#86efac',
  }
  if (v > 20) return {
    text: '#fde047', border: 'rgba(234,179,8,0.70)', borderOuter: 'rgba(234,179,8,0.20)',
    glow: '0 0 10px 2px rgba(234,179,8,0.35)', glowWide: '0 0 18px 5px rgba(234,179,8,0.22)',
    arcColor: '#eab308',
    label: 'ELEV', labelColor: '#fde047',
    bgGrad: 'radial-gradient(circle at 38% 32%, rgba(234,179,8,0.22) 0%, rgba(113,63,18,0.14) 55%, rgba(8,14,22,0.97) 100%)',
    extreme: false, arrowUp: '#fde047', arrowDown: '#86efac',
  }
  if (v > 15) return {
    text: '#86efac', border: 'rgba(34,197,94,0.65)', borderOuter: 'rgba(34,197,94,0.18)',
    glow: '0 0 10px 2px rgba(34,197,94,0.30)', glowWide: '0 0 18px 5px rgba(34,197,94,0.18)',
    arcColor: '#22c55e',
    label: 'CALM', labelColor: '#86efac',
    bgGrad: 'radial-gradient(circle at 38% 32%, rgba(34,197,94,0.18) 0%, rgba(20,83,45,0.12) 55%, rgba(8,14,22,0.97) 100%)',
    extreme: false, arrowUp: '#fca5a5', arrowDown: '#86efac',
  }
  return {
    text: '#5eead4', border: 'rgba(20,184,166,0.65)', borderOuter: 'rgba(20,184,166,0.18)',
    glow: '0 0 10px 2px rgba(20,184,166,0.30)', glowWide: '0 0 18px 5px rgba(20,184,166,0.18)',
    arcColor: '#14b8a6',
    label: 'CALM', labelColor: '#5eead4',
    bgGrad: 'radial-gradient(circle at 38% 32%, rgba(20,184,166,0.18) 0%, rgba(19,78,74,0.12) 55%, rgba(8,14,22,0.97) 100%)',
    extreme: false, arrowUp: '#fca5a5', arrowDown: '#5eead4',
  }
}

// ─────────────────────────────────────────────────────────────────────────────
// SVG Arc gauge ring
// ─────────────────────────────────────────────────────────────────────────────
function ArcRing({ value, color, size }: { value: number; color: string; size: number }) {
  // VIX range 0–40 mapped to 0–270° arc (starts bottom-left, sweeps clockwise)
  const MAX_VIX = 40
  const ARC_DEG = 270
  const START_DEG = 135 // bottom-left

  const pct = Math.min(1, Math.max(0, value / MAX_VIX))
  const sweepDeg = pct * ARC_DEG

  const r = (size / 2) - 4          // radius
  const cx = size / 2
  const cy = size / 2
  const toRad = (d: number) => (d * Math.PI) / 180

  // Track arc (full 270°)
  const trackStart = polarPoint(cx, cy, r, START_DEG)
  const trackEnd   = polarPoint(cx, cy, r, START_DEG + ARC_DEG)
  const trackPath  = describeArc(cx, cy, r, START_DEG, START_DEG + ARC_DEG)

  // Fill arc
  const fillPath = sweepDeg > 0
    ? describeArc(cx, cy, r, START_DEG, START_DEG + sweepDeg)
    : null

  // Tip dot position
  const tipAngle = START_DEG + sweepDeg
  const tip = polarPoint(cx, cy, r, tipAngle)

  return (
    <svg
      width={size}
      height={size}
      style={{ position: 'absolute', inset: 0, pointerEvents: 'none', overflow: 'visible' }}
    >
      {/* Track */}
      <path d={trackPath} fill="none" stroke="rgba(255,255,255,0.06)" strokeWidth={2.5} strokeLinecap="round" />
      {/* Fill */}
      {fillPath && (
        <path
          d={fillPath}
          fill="none"
          stroke={color}
          strokeWidth={2.5}
          strokeLinecap="round"
          opacity={0.85}
          style={{ filter: `drop-shadow(0 0 3px ${color}99)`, transition: 'stroke 0.5s' }}
        />
      )}
      {/* Tip dot */}
      {sweepDeg > 4 && (
        <circle
          cx={tip.x} cy={tip.y} r={3}
          fill={color}
          opacity={0.95}
          style={{ filter: `drop-shadow(0 0 4px ${color})` }}
        />
      )}
    </svg>
  )
}

function polarPoint(cx: number, cy: number, r: number, angleDeg: number) {
  const rad = ((angleDeg - 90) * Math.PI) / 180
  return { x: cx + r * Math.cos(rad), y: cy + r * Math.sin(rad) }
}

function describeArc(cx: number, cy: number, r: number, startDeg: number, endDeg: number) {
  const start = polarPoint(cx, cy, r, startDeg)
  const end   = polarPoint(cx, cy, r, endDeg)
  const sweep = endDeg - startDeg
  const large = sweep > 180 ? 1 : 0
  return `M ${start.x} ${start.y} A ${r} ${r} 0 ${large} 1 ${end.x} ${end.y}`
}

// ─────────────────────────────────────────────────────────────────────────────
// Mini sparkline — last N bars as tiny columns
// ─────────────────────────────────────────────────────────────────────────────
function Sparkline({ history, color }: { history: number[]; color: string }) {
  if (history.length < 2) return null
  const W = 46, H = 8, BAR_W = 2, GAP = 1
  const min = Math.min(...history)
  const max = Math.max(...history)
  const range = max - min || 0.01
  const bars = history.slice(-Math.floor(W / (BAR_W + GAP)))

  return (
    <svg width={W} height={H} style={{ display: 'block', overflow: 'visible' }}>
      {bars.map((v, i) => {
        const h = Math.max(1, ((v - min) / range) * H)
        const x = i * (BAR_W + GAP)
        const isLast = i === bars.length - 1
        return (
          <rect
            key={i}
            x={x} y={H - h} width={BAR_W} height={h}
            rx={0.5}
            fill={isLast ? color : `${color}55`}
            style={isLast ? { filter: `drop-shadow(0 0 2px ${color})` } : undefined}
          />
        )
      })}
    </svg>
  )
}

// ─────────────────────────────────────────────────────────────────────────────
// Skeleton
// ─────────────────────────────────────────────────────────────────────────────
function VixSkeleton() {
  const SIZE = 64
  return (
    <div style={{
      position: 'relative', width: SIZE, height: SIZE, flexShrink: 0,
      display: 'inline-flex', alignItems: 'center', justifyContent: 'center',
      animation: 'vix-skeleton-pulse 1.6s ease-in-out infinite',
    }}>
      <div style={{
        width: SIZE, height: SIZE, borderRadius: '50%',
        background: 'radial-gradient(circle, rgba(30,41,59,0.85) 0%, rgba(10,16,24,0.95) 100%)',
        border: '1.5px solid rgba(71,85,105,0.35)',
        display: 'flex', flexDirection: 'column', alignItems: 'center', justifyContent: 'center',
        gap: 2,
        fontFamily: "'SF Mono','Fira Code',Consolas,monospace",
      }}>
        <span style={{ fontSize: 7, color: '#334155', fontWeight: 900, letterSpacing: '1px' }}>VIX</span>
        <span style={{ fontSize: 16, color: '#1e293b', fontWeight: 900 }}>—</span>
      </div>
    </div>
  )
}

// ─────────────────────────────────────────────────────────────────────────────
// Main component
// ─────────────────────────────────────────────────────────────────────────────
const HISTORY_MAX = 20
const DELTA_FADE_MS = 8000
const SIZE = 64

export function VixBadge() {
  const { value: vixValue } = useVix()

  // History ring buffer for sparkline
  const [history, setHistory] = useState<number[]>([])

  // Direction + delta
  const prevRef = useRef<number | null>(null)
  const [direction, setDirection] = useState<'up' | 'down' | null>(null)
  const [delta, setDelta] = useState<number>(0)
  const [deltaVisible, setDeltaVisible] = useState(false)
  const [deltaKey, setDeltaKey] = useState(0)   // remount arrow to re-trigger animation

  // Number flash
  const [flash, setFlash] = useState(false)
  const [flashKey, setFlashKey] = useState(0)

  // Timers
  const fadeTimerRef  = useRef<ReturnType<typeof setTimeout> | null>(null)
  const flashTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null)

  const clearTimers = useCallback(() => {
    if (fadeTimerRef.current)  clearTimeout(fadeTimerRef.current)
    if (flashTimerRef.current) clearTimeout(flashTimerRef.current)
  }, [])

  useEffect(() => {
    if (vixValue == null) return

    // Append to sparkline history
    setHistory((h) => {
      const next = [...h, vixValue]
      return next.length > HISTORY_MAX ? next.slice(-HISTORY_MAX) : next
    })

    if (prevRef.current != null && vixValue !== prevRef.current) {
      const diff = vixValue - prevRef.current
      setDirection(diff > 0 ? 'up' : 'down')
      setDelta(diff)
      setDeltaVisible(true)
      setDeltaKey((k) => k + 1)

      // Flash the number
      setFlash(false)
      setFlashKey((k) => k + 1)
      requestAnimationFrame(() => setFlash(true))
      clearTimers()
      flashTimerRef.current = setTimeout(() => setFlash(false), 450)

      // Fade delta after 8s of no movement
      fadeTimerRef.current = setTimeout(() => setDeltaVisible(false), DELTA_FADE_MS)
    }

    prevRef.current = vixValue
    return clearTimers
  }, [vixValue, clearTimers])

  if (vixValue == null) return <VixSkeleton />

  const p = palette(vixValue)
  const displayValue = vixValue.toFixed(2)
  const arrowColor = direction === 'up' ? p.arrowUp : p.arrowDown
  const deltaSign   = delta >= 0 ? '+' : ''
  const deltaStr    = `${deltaSign}${delta.toFixed(2)}`

  return (
    <div
      title={`VIX ${displayValue} — ${p.label}${deltaVisible && direction ? ` · ${direction === 'up' ? '▲' : '▼'} ${deltaStr}` : ''}`}
      style={{
        position: 'relative',
        width: SIZE,
        height: SIZE,
        flexShrink: 0,
        display: 'inline-flex',
        alignItems: 'center',
        justifyContent: 'center',
        cursor: 'default',
        userSelect: 'none',
      }}
    >
      {/* ── Outer halo ring ── */}
      <div style={{
        position: 'absolute',
        inset: -5,
        borderRadius: '50%',
        border: `1px solid ${p.borderOuter}`,
        pointerEvents: 'none',
        animation: 'vix-breathe 3s ease-in-out infinite',
      }} />

      {/* ── SVG arc gauge ── */}
      <ArcRing value={vixValue} color={p.arcColor} size={SIZE} />

      {/* ── Circle body ── */}
      <div style={{
        position: 'absolute',
        inset: 5,
        borderRadius: '50%',
        background: p.bgGrad,
        border: `1.5px solid ${p.border}`,
        boxShadow: p.extreme ? undefined : `${p.glow}, inset 0 1px 0 rgba(255,255,255,0.06)`,
        animation: p.extreme ? 'vix-extreme 1.8s ease-in-out infinite' : undefined,
        transition: 'border-color 0.5s, background 0.5s',
      }} />

      {/* ── Content stack ── */}
      <div style={{
        position: 'relative',
        zIndex: 1,
        display: 'flex',
        flexDirection: 'column',
        alignItems: 'center',
        justifyContent: 'center',
        gap: 0,
        fontFamily: "'SF Mono','Fira Code',Consolas,monospace",
        lineHeight: 1,
      }}>

        {/* VIX label */}
        <span style={{
          fontSize: 7,
          fontWeight: 900,
          letterSpacing: '1.4px',
          textTransform: 'uppercase',
          color: '#475569',
          marginBottom: 1,
        }}>
          VIX
        </span>

        {/* Value */}
        <span
          key={flashKey}
          style={{
            fontSize: 16,
            fontWeight: 900,
            color: p.text,
            letterSpacing: '-0.5px',
            textShadow: `0 0 14px ${p.text}99`,
            fontVariantNumeric: 'tabular-nums',
            animation: flash ? 'vix-num-flash 0.45s cubic-bezier(0.22,1,0.36,1) forwards' : undefined,
            display: 'block',
          }}
        >
          {displayValue}
        </span>

        {/* Arrow + delta row */}
        <div style={{
          display: 'flex',
          alignItems: 'center',
          gap: 2,
          marginTop: 1,
          height: 11,
          overflow: 'hidden',
        }}>
          {deltaVisible && direction != null ? (
            <span
              key={deltaKey}
              style={{
                display: 'inline-flex',
                alignItems: 'center',
                gap: 1,
                animation: 'vix-delta-in 0.28s cubic-bezier(0.22,1,0.36,1) forwards',
              }}
            >
              {/* Arrow glyph */}
              <span style={{
                fontSize: 7,
                fontWeight: 900,
                color: arrowColor,
                textShadow: `0 0 5px ${arrowColor}bb`,
                lineHeight: 1,
              }}>
                {direction === 'up' ? '▲' : '▼'}
              </span>
              {/* Signed delta */}
              <span style={{
                fontSize: 7,
                fontWeight: 800,
                color: arrowColor,
                opacity: 0.90,
                letterSpacing: '-0.2px',
                fontVariantNumeric: 'tabular-nums',
              }}>
                {deltaStr}
              </span>
            </span>
          ) : (
            /* Fear label when no recent tick */
            <span style={{
              fontSize: 7,
              fontWeight: 800,
              color: p.labelColor,
              letterSpacing: '0.5px',
              opacity: 0.80,
            }}>
              {p.label}
            </span>
          )}
        </div>

        {/* Sparkline */}
        <div style={{ marginTop: 2 }}>
          <Sparkline history={history} color={p.arcColor} />
        </div>

      </div>
    </div>
  )
}
