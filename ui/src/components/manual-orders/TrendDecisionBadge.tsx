/**
 * TrendDecisionBadge — Live trend direction indicator.
 *
 * Matches VixBadge size (64px) and style.
 * Shows current Trend Decision Gate verdict:
 *   🟢 Green = UP (bullish trend confirmed)
 *   🔴 Red   = DOWN (bearish trend confirmed)
 *   🟡 Amber = CHOP (no directional edge)
 *
 * Polls /api/trend-decision every 10 seconds.
 */
import { useEffect, useState, useRef } from 'react'

interface TrendData {
  direction: string
  confidence: number
  bull_score: number
  bear_score: number
  reason: string
}

const POLL_MS = 10_000
const SIZE = 64

function getColor(dir: string): string {
  if (dir.includes('UP')) return '#22c55e'
  if (dir.includes('DOWN')) return '#ef4444'
  return '#eab308'
}

function getLabel(dir: string): string {
  if (dir.includes('UP')) return '▲'
  if (dir.includes('DOWN')) return '▼'
  return '◆'
}

function getSubLabel(dir: string): string {
  if (dir.includes('STRONG_UP')) return 'STRONG'
  if (dir.includes('STRONG_DOWN')) return 'STRONG'
  if (dir.includes('LEAN_UP')) return 'LEAN'
  if (dir.includes('LEAN_DOWN')) return 'LEAN'
  return 'CHOP'
}

export function TrendDecisionBadge() {
  const [data, setData] = useState<TrendData | null>(null)
  const intervalRef = useRef<ReturnType<typeof setInterval> | null>(null)

  useEffect(() => {
    const doFetch = async () => {
      try {
        const res = await fetch('/api/trend-decision')
        if (res.ok) setData(await res.json())
      } catch { /* silent */ }
    }
    doFetch()
    intervalRef.current = setInterval(doFetch, POLL_MS)
    return () => { if (intervalRef.current) clearInterval(intervalRef.current) }
  }, [])

  if (!data) return null

  const dir = data.direction || 'CHOP'
  const color = getColor(dir)
  const isStrong = dir.includes('STRONG')
  const arrow = getLabel(dir)
  const sub = getSubLabel(dir)
  const conf = Math.round(data.confidence * 100)
  const tooltip = [
    `Trend Decision: ${dir}`,
    `Confidence: ${conf}%`,
    `Bull: ${data.bull_score}  Bear: ${data.bear_score}`,
    data.reason,
  ].join('\n')

  return (
    <div
      title={tooltip}
      style={{
        position: 'relative',
        width: SIZE,
        height: SIZE,
        display: 'inline-flex',
        alignItems: 'center',
        justifyContent: 'center',
        flexShrink: 0,
        cursor: 'default',
      }}
    >
      {/* Outer glow ring */}
      <div style={{
        position: 'absolute',
        inset: 2,
        borderRadius: '50%',
        border: `2.5px solid ${color}`,
        opacity: isStrong ? 0.8 : 0.4,
        boxShadow: `0 0 12px ${color}55, inset 0 0 8px ${color}22`,
        transition: 'all 0.5s ease',
      }} />

      {/* Inner circle */}
      <div style={{
        width: SIZE - 16,
        height: SIZE - 16,
        borderRadius: '50%',
        background: `radial-gradient(circle at 40% 35%, ${color}18, ${color}08)`,
        border: `1.5px solid ${color}66`,
        display: 'flex',
        flexDirection: 'column',
        alignItems: 'center',
        justifyContent: 'center',
        gap: 0,
      }}>
        {/* Arrow */}
        <span style={{
          fontSize: 16,
          lineHeight: 1,
          color,
          fontWeight: 900,
          textShadow: `0 0 8px ${color}88`,
        }}>
          {arrow}
        </span>
        {/* Sub-label */}
        <span style={{
          fontSize: 7,
          fontWeight: 700,
          color,
          opacity: 0.85,
          letterSpacing: 0.3,
          fontFamily: "'SF Mono','Fira Code','Consolas',monospace",
          marginTop: -1,
        }}>
          {sub}
        </span>
      </div>

      {/* Bottom label */}
      <span style={{
        position: 'absolute',
        bottom: 0,
        fontSize: 7,
        fontWeight: 600,
        color: '#64748b',
        letterSpacing: 0.5,
        fontFamily: "'SF Mono','Fira Code','Consolas',monospace",
      }}>
        TREND
      </span>
    </div>
  )
}
