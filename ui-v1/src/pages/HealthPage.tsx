import { Fragment, type CSSProperties, type ReactNode, useCallback, useEffect, useMemo, useRef, useState } from 'react'

import { getBarsMulti, getFlow, getFlowHistory, getHealthFull, getOptionReadiness, systemRestart } from '../services/api'
import type { BarsMultiTfEntry, OhlcBar, OptionReadinessResponse } from '../services/api'
import { wsManager } from '../live/wsManager'
import { useInstruments } from '../hooks/useInstruments'
import { AppPageHeader, PageHeaderChip, BuildTag } from '../components/layout/AppPageHeader'
import { useMode } from '../hooks/useModeContext'
import { useActivePageEffect } from '../hooks/usePageActive'
import type {
  FlowPoint,
  FlowSnapshot,
  HealthFullSnapshot,
  HealthSymbolInfo,
} from '../types/api'

type ApiEnvelope<T> = {
  status: string
  reason?: string | null
  timestamp?: string | null
  data?: T
}

function formatPrice(value: number | null | undefined, prefix = ''): string {
  if (value == null) return '—'
  return `${prefix}${value.toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`
}

function formatClock(value?: string | null): string {
  if (!value) return '—'
  const date = new Date(value)
  if (Number.isNaN(date.getTime())) return '—'
  return `${String(date.getHours()).padStart(2, '0')}:${String(date.getMinutes()).padStart(2, '0')}:${String(date.getSeconds()).padStart(2, '0')}`
}

function formatDate(value?: string | null): string {
  if (!value) return ''
  const date = new Date(value)
  if (Number.isNaN(date.getTime())) return ''
  return `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, '0')}-${String(date.getDate()).padStart(2, '0')}`
}

function formatMinute(value?: string | null): string {
  if (!value) return ''
  const date = new Date(value)
  if (Number.isNaN(date.getTime())) return ''
  return `${String(date.getHours()).padStart(2, '0')}:${String(date.getMinutes()).padStart(2, '0')}`
}

function ageSeconds(value: string | null | undefined, nowMs: number): number | null {
  if (!value) return null
  const timestamp = new Date(value).getTime()
  if (Number.isNaN(timestamp)) return null
  return Math.max(0, (nowMs - timestamp) / 1000)
}

function envLabel(environment?: string | null): string {
  if (!environment) return 'PAPER'
  const normalized = environment.toUpperCase()
  if (normalized.startsWith('PAPER')) return 'PAPER'
  if (normalized.startsWith('LIVE')) return 'LIVE'
  return normalized
}

function linePath(values: number[], width: number, height: number) {
  if (values.length < 2) return ''
  const min = Math.min(...values)
  const max = Math.max(...values)
  const range = max - min || 1
  return values.map((value, index) => {
    const x = 4 + (index / Math.max(values.length - 1, 1)) * (width - 8)
    const y = height - 4 - ((value - min) / range) * (height - 8)
    return `${index === 0 ? 'M' : 'L'} ${x.toFixed(2)} ${y.toFixed(2)}`
  }).join(' ')
}

function LegacyPanel({
  title,
  headerRight,
  children,
  bodyStyle,
}: {
  title: string
  headerRight?: ReactNode
  children: ReactNode
  bodyStyle?: CSSProperties
}) {
  return (
    <div className="panel">
      <div className="ph">
        <span className="pt">{title}</span>
        {headerRight ? <span style={{ marginLeft: 'auto' }}>{headerRight}</span> : null}
      </div>
      <div className="pb" style={bodyStyle}>{children}</div>
    </div>
  )
}

function SpinnerDots() {
  return (
    <span style={{ display: 'inline-flex', gap: 3, alignItems: 'center' }}>
      <span style={{ width: 6, height: 6, borderRadius: '50%', background: '#c9a84c', opacity: 0.95 }} />
      <span style={{ width: 6, height: 6, borderRadius: '50%', background: '#c9a84c', opacity: 0.65 }} />
      <span style={{ width: 6, height: 6, borderRadius: '50%', background: '#c9a84c', opacity: 0.35 }} />
    </span>
  )
}

function RuntimeStatusBadge({ health }: { health: HealthFullSnapshot }) {
  const mode = (health as any).mode as string | undefined
  const source = (health as any).source as string | undefined
  const degradedReason = (health as any).degraded_reason as string | null | undefined
  const dataSource = (health as any).data_source as string | undefined
  const runtimeInfo = (health as any).runtime_info as {
    mode?: string
    data_source?: string
    degraded_reason?: string | null
    runtime_link_status?: string
    runtime_event_mode?: string
    modules_wired?: Record<string, boolean>
    sync_ages?: Record<string, number | null>
  } | undefined

  // Use new fields first, fall back to old structure
  const actualMode = mode || runtimeInfo?.mode || 'unknown'
  const actualSource = source || dataSource || runtimeInfo?.data_source || 'unknown'
  const actualDegradedReason = degradedReason || runtimeInfo?.degraded_reason
  const linkStatus = runtimeInfo?.runtime_link_status || 'unknown'
  const eventMode = runtimeInfo?.runtime_event_mode || 'none'
  const syncAges = runtimeInfo?.sync_ages || {}

  if (!actualSource && !runtimeInfo) return null

  // Determine badge colors
  const isRuntimeStore = actualSource === 'runtime_store'
  const isDegraded = actualSource === 'degraded'
  
  const sourceLabel = isRuntimeStore ? 'RUNTIME' : isDegraded ? 'DEGRADED' : 'UNKNOWN'

  // Format sync ages
  const priceAge = syncAges.prices != null ? `${Math.round(syncAges.prices)}s` : '—'
  const optionsAge = syncAges.options != null ? `${Math.round(syncAges.options)}s` : '—'

  return (
    <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
      <PageHeaderChip tone={isRuntimeStore ? 'live' : isDegraded ? 'offline' : 'warn'}>
        Source: {sourceLabel}
      </PageHeaderChip>
      {isDegraded && actualDegradedReason && (
        <span style={{ fontSize: 9, color: '#ef4444', padding: '2px 6px', background: 'rgba(239, 68, 68, 0.1)', borderRadius: 4 }}>
          {actualDegradedReason}
        </span>
      )}
      {isRuntimeStore && (
        <span style={{ fontSize: 8, color: '#64748b', display: 'flex', gap: 4, alignItems: 'center' }}>
          <span>sync: P {priceAge}</span>
          <span>O {optionsAge}</span>
          <span style={{
            color: eventMode === 'continuous' ? '#22c55e' : eventMode === 'none' ? '#ef4444' : '#eab308',
            fontWeight: 700,
          }}>
            {eventMode === 'continuous' ? '● LIVE SYNC' : eventMode === 'none' ? '○ SYNC OFF' : `🔄 ${eventMode}`}
          </span>
        </span>
      )}
    </div>
  )
}

function FlowChart({ points }: { points: FlowPoint[] }) {
  if (points.length < 2) {
    return <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'center', height: '100%', color: '#475569', fontSize: 10 }}>Waiting for data...</div>
  }

  const calls = points.map((point) => point.calls)
  const puts = points.map((point) => point.puts)
  const all = [...calls, ...puts]
  const min = Math.min(...all)
  const max = Math.max(...all)
  const range = max - min || 1

  const fillPath = (values: number[]) => {
    const first = `M 4 56`
    const line = values.map((value, index) => {
      const x = 4 + (index / Math.max(values.length - 1, 1)) * 392
      const y = 56 - ((value - min) / range) * 48
      return `L ${x.toFixed(2)} ${y.toFixed(2)}`
    }).join(' ')
    return `${first} ${line} L 396 56 Z`
  }

  const linePath2 = (values: number[]) => {
    return values.map((value, index) => {
      const x = 4 + (index / Math.max(values.length - 1, 1)) * 392
      const y = 56 - ((value - min) / range) * 48
      return `${index === 0 ? 'M' : 'L'} ${x.toFixed(2)} ${y.toFixed(2)}`
    }).join(' ')
  }

  // Grid lines
  const gridLines = [0.33, 0.66].map(pct => 56 - pct * 48)

  return (
    <svg viewBox="0 0 400 60" style={{ width: '100%', height: '100%' }} preserveAspectRatio="none">
      <defs>
        <linearGradient id="calls-fill" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor="rgba(34,197,94,0.2)" />
          <stop offset="100%" stopColor="rgba(34,197,94,0.02)" />
        </linearGradient>
        <linearGradient id="puts-fill" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor="rgba(239,68,68,0.15)" />
          <stop offset="100%" stopColor="rgba(239,68,68,0.02)" />
        </linearGradient>
      </defs>
      {/* Grid */}
      {gridLines.map((y, i) => (
        <line key={i} x1="4" y1={y} x2="396" y2={y} stroke="#1e293b" strokeWidth="0.3" />
      ))}
      {/* Fills */}
      <path d={fillPath(calls)} fill="url(#calls-fill)" />
      <path d={fillPath(puts)} fill="url(#puts-fill)" />
      {/* Lines — thicker */}
      <path d={linePath2(calls)} fill="none" stroke="#22c55e" strokeWidth="1.2" strokeLinejoin="round" />
      <path d={linePath2(puts)} fill="none" stroke="#ef4444" strokeWidth="1.2" strokeLinejoin="round" />
      {/* End dots */}
      {calls.length > 0 && (() => {
        const lx = 4 + ((calls.length - 1) / Math.max(calls.length - 1, 1)) * 392
        const cy = 56 - ((calls[calls.length - 1] - min) / range) * 48
        const py = 56 - ((puts[puts.length - 1] - min) / range) * 48
        return (<>
          <circle cx={lx} cy={cy} r="2.5" fill="#22c55e" />
          <circle cx={lx} cy={py} r="2.5" fill="#ef4444" />
        </>)
      })()}
    </svg>
  )
}

function FlowMetricBox({
  label,
  value,
  tone,
  valueColor,
  subLabel,
}: {
  label: string
  value: string
  tone: 'calls' | 'puts' | 'neutral'
  valueColor?: string
  subLabel?: string
}) {
  const styleMap = {
    calls: { background: '#22c55e12', border: '1px solid #22c55e33', label: '#22c55e', value: '#4ade80' },
    puts: { background: '#ef444412', border: '1px solid #ef444433', label: '#ef4444', value: '#f87171' },
    neutral: { background: '#1e293b', border: '1px solid transparent', label: '#64748b', value: '#e2e8f0' },
  } as const
  const scheme = styleMap[tone]
  // C/P box is narrower, others flex equally
  const flexStyle = label === 'C/P' ? '0 0 60px' : 1
  return (
    <div style={{ flex: flexStyle, background: scheme.background, border: scheme.border, borderRadius: 4, padding: '3px 4px', textAlign: 'center' }}>
      <div style={{ fontSize: 7, color: scheme.label, fontWeight: 600 }}>{label}</div>
      <div style={{ fontSize: 12, fontWeight: 700, color: valueColor || scheme.value }}>{value}</div>
      {subLabel ? <div style={{ fontSize: 6, color: valueColor || scheme.value }}>{subLabel}</div> : null}
    </div>
  )
}

function MiniMetric({ label, value, color }: { label: string; value: string; color: string }) {
  return (
    <div style={{ flex: 1, background: '#1e293b', borderRadius: 4, padding: '2px 4px', textAlign: 'center' }}>
      <span style={{ fontSize: 7, color: '#64748b' }}>{label} </span>
      <span style={{ fontSize: 9, fontWeight: 600, color }}>{value}</span>
    </div>
  )
}

function FlowPanel({
  symbol,
  atm,
  snapshot,
  history,
  nowMs,
}: {
  symbol: 'ES' | 'SPX'
  atm?: number | null
  snapshot: ApiEnvelope<FlowSnapshot> | null
  history: ApiEnvelope<FlowPoint[]> | null
  nowMs: number
}) {
  const flow = snapshot?.data
  const points = history?.data || []
  const waiting = !snapshot || (snapshot.status !== 'live' && snapshot.status !== 'warming')
  const sampleCount = points.length
  const maxSamples = 300
  const net = flow ? flow.call_premium - flow.put_premium : null
  const ratio = flow?.cp_ratio ?? (flow && flow.put_premium !== 0 ? flow.call_premium / flow.put_premium : null)
  const bias = ratio == null ? 'NEUTRAL' : ratio > 1.1 ? 'BULLISH' : ratio < 0.9 ? 'BEARISH' : 'NEUTRAL'
  const biasColor = ratio == null ? '#94a3b8' : ratio > 1.1 ? '#22c55e' : ratio < 0.9 ? '#ef4444' : '#94a3b8'
  const expiryLabel = flow?.expiry ? `${flow.expiry.slice(4, 6)}/${flow.expiry.slice(6, 8)}` : ''
  const basisLabel = flow?.basis ? `${flow.basis[0].toUpperCase()}${flow.basis.slice(1)}` : 'Mid'
  const waitingIcon = snapshot?.status === 'warming' ? '🔥' : '⏳'
  let waitingReason = snapshot?.reason || 'Waiting for flow data...'
  if (snapshot?.status === 'warming' && flow?.contracts_expected && (flow.contracts_live || 0) === 0) {
    waitingReason = `Waiting for ${symbol} option quotes${atm != null ? ` (ATM ${atm})` : ''}`
  } else if (snapshot?.status === 'warming' && flow?.contracts_expected) {
    waitingReason = `${flow.contracts_live}/${flow.contracts_expected} contracts live`
  }

  return (
    <LegacyPanel
      title={`📊 ${symbol} 0DTE FLOW`}
      headerRight={
        <span style={{ fontSize: 8, color: '#64748b' }}>{expiryLabel ? `${expiryLabel} · ATM±2 · ${basisLabel} · 30s` : `ATM±2 · ${basisLabel} · 30s`}</span>
      }
      bodyStyle={{ padding: '4px 6px' }}
    >
      {waiting ? (
        <div style={{ color: '#64748b', textAlign: 'center', padding: '10px 0', fontSize: 10 }}>
          <span style={{ marginRight: 6 }}>{waitingIcon}</span>{waitingReason}
        </div>
      ) : (
        <div style={{ display: 'grid', gridTemplateColumns: '1fr auto', gap: 6, alignItems: 'center' }}>
          {/* Left: compact chart */}
          <div style={{ height: 50, position: 'relative', background: '#0a0f18', borderRadius: 5, overflow: 'hidden', border: '1px solid #1e293b22' }}>
            <FlowChart points={points} />
            <div style={{ position: 'absolute', top: 3, left: 5, fontSize: 8, fontWeight: 700, color: biasColor, background: `${biasColor}15`, padding: '1px 5px', borderRadius: 3, border: `1px solid ${biasColor}33` }}>{bias}</div>
            <div style={{ position: 'absolute', top: 3, right: 5, fontSize: 7, color: '#475569' }}>{sampleCount}pts</div>
            <div style={{ position: 'absolute', bottom: 3, left: 5, display: 'flex', gap: 6, fontSize: 7 }}>
              <span style={{ color: '#22c55e' }}>● Calls</span>
              <span style={{ color: '#ef4444' }}>● Puts</span>
            </div>
            <div style={{ position: 'absolute', bottom: 3, right: 5, fontSize: 7, color: '#475569' }}>{formatClock(snapshot?.timestamp)}</div>
          </div>
          {/* Right: 4 metric boxes stacked 2×2 */}
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 3, width: 200 }}>
            <FlowMetricBox label="CALLS" value={flow ? `$${flow.call_premium.toFixed(2)}` : '—'} tone="calls" />
            <FlowMetricBox label="PUTS" value={flow ? `$${flow.put_premium.toFixed(2)}` : '—'} tone="puts" />
            <FlowMetricBox label="NET" value={net == null ? '—' : `${net >= 0 ? '+' : ''}${net.toFixed(2)}`} tone="neutral" valueColor={net == null ? '#94a3b8' : net >= 0 ? '#22c55e' : '#ef4444'} />
            <FlowMetricBox label="C/P" value={ratio == null ? '—' : ratio.toFixed(2)} tone="neutral" valueColor={biasColor} subLabel={bias} />
          </div>
        </div>
      )}
    </LegacyPanel>
  )
}

/**
 * InstrumentSparkline — Robinhood-style area/line chart
 * Clean, smooth line with gradient fill. Works consistently for ALL instruments
 * and ALL timeframes (1m, 2m, etc). Handles sparse DXFeed data gracefully.
 * LTTB downsampling ensures smooth rendering even with 300+ bars (SPX/DXFeed).
 */
function InstrumentSparkline({
  data,
  timestamps,
}: {
  data: number[]
  timestamps: string[]
}) {
  const [hoveredIndex, setHoveredIndex] = useState<number | null>(null)
  // Generate a stable unique ID to avoid SVG gradient conflicts
  const gradientId = useRef(`inst-sparkline-${Math.random().toString(36).slice(2, 8)}`).current

  if (data.length < 2) {
    return <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'center', height: '100%', color: '#475569', fontSize: 11 }}>No data</div>
  }

  // ── Downsample to max ~120 points for smooth Robinhood-style rendering ──
  // Uses LTTB (Largest-Triangle-Three-Buckets) to preserve visual shape.
  // Without this, SPX with 390 1m bars becomes jagged/noisy.
  const MAX_POINTS = 120
  const { sampledData, sampledTimestamps } = (() => {
    if (data.length <= MAX_POINTS) {
      return { sampledData: data, sampledTimestamps: timestamps }
    }
    const n = data.length
    const bucketSize = (n - 2) / (MAX_POINTS - 2)
    const sampled: number[] = [data[0]]
    const sampledTs: string[] = [timestamps[0]]

    let prevIdx = 0
    for (let i = 1; i < MAX_POINTS - 1; i++) {
      const bucketStart = Math.floor((i - 1) * bucketSize) + 1
      const bucketEnd = Math.min(Math.floor(i * bucketSize) + 1, n - 1)
      // Average of next bucket for triangle area calculation
      const nextStart = Math.floor(i * bucketSize) + 1
      const nextEnd = Math.min(Math.floor((i + 1) * bucketSize) + 1, n - 1)
      let avgX = 0, avgY = 0, count = 0
      for (let j = nextStart; j < nextEnd; j++) {
        avgX += j; avgY += data[j]; count++
      }
      if (count > 0) { avgX /= count; avgY /= count }
      else { avgX = nextStart; avgY = data[nextStart] ?? 0 }

      // Find point in current bucket with largest triangle area
      let maxArea = -1, bestIdx = bucketStart
      const prevY = data[prevIdx]
      for (let j = bucketStart; j < bucketEnd; j++) {
        const area = Math.abs((prevIdx - avgX) * (data[j] - prevY) - (prevIdx - j) * (avgY - prevY))
        if (area > maxArea) { maxArea = area; bestIdx = j }
      }
      sampled.push(data[bestIdx])
      sampledTs.push(timestamps[bestIdx] ?? '')
      prevIdx = bestIdx
    }
    // Always include last point
    sampled.push(data[n - 1])
    sampledTs.push(timestamps[n - 1] ?? '')
    return { sampledData: sampled, sampledTimestamps: sampledTs }
  })()

  const min = Math.min(...sampledData)
  const max = Math.max(...sampledData)
  const range = max - min || 1
  const width = 520
  const height = 170
  const padX = 8
  const padY = 8

  const points = sampledData.map((value, index) => {
    const x = padX + (index / Math.max(sampledData.length - 1, 1)) * (width - padX * 2)
    const y = height - padY - ((value - min) / range) * (height - padY * 2)
    return `${x.toFixed(2)},${y.toFixed(2)}`
  }).join(' ')

  const up = sampledData[sampledData.length - 1] >= sampledData[0]
  const color = up ? '#22c55e' : '#ef4444'

  // Live dot position (always show at the rightmost point — Robinhood style)
  const lastX = padX + ((sampledData.length - 1) / Math.max(sampledData.length - 1, 1)) * (width - padX * 2)
  const lastY = height - padY - ((sampledData[sampledData.length - 1] - min) / range) * (height - padY * 2)

  const tooltipIndex = hoveredIndex == null ? null : Math.max(0, Math.min(sampledData.length - 1, hoveredIndex))
  const tooltipX = tooltipIndex == null ? null : padX + (tooltipIndex / Math.max(sampledData.length - 1, 1)) * (width - padX * 2)
  const tooltipY = tooltipIndex == null ? null : height - padY - ((sampledData[tooltipIndex] - min) / range) * (height - padY * 2)
  const change = tooltipIndex == null ? null : sampledData[tooltipIndex] - sampledData[0]
  const changePct = tooltipIndex == null || sampledData[0] === 0 ? null : (change! / sampledData[0]) * 100

  return (
    <div
      style={{ position: 'relative', width: '100%', height: '100%' }}
      onMouseLeave={() => setHoveredIndex(null)}
      onMouseMove={(event) => {
        const rect = event.currentTarget.getBoundingClientRect()
        const x = event.clientX - rect.left
        const index = Math.round(((x - padX) / Math.max(rect.width - padX * 2, 1)) * (sampledData.length - 1))
        setHoveredIndex(Math.max(0, Math.min(sampledData.length - 1, index)))
      }}
    >
      <svg viewBox={`0 0 ${width} ${height}`} style={{ width: '100%', height: '100%' }} preserveAspectRatio="none">
        <defs>
          <linearGradient id={gradientId} x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stopColor={up ? 'rgba(34,197,94,0.25)' : 'rgba(239,68,68,0.25)'} />
            <stop offset="100%" stopColor={up ? 'rgba(34,197,94,0.02)' : 'rgba(239,68,68,0.02)'} />
          </linearGradient>
          <radialGradient id={`${gradientId}-pulse`} cx="50%" cy="50%" r="50%">
            <stop offset="0%" stopColor={color} stopOpacity="0.5" />
            <stop offset="100%" stopColor={color} stopOpacity="0" />
          </radialGradient>
        </defs>
        {/* Area fill — Robinhood gradient */}
        <polygon points={`${padX},${height - padY} ${points} ${width - padX},${height - padY}`} fill={`url(#${gradientId})`} />
        {/* Smooth line */}
        <polyline points={points} fill="none" stroke={color} strokeWidth="2.2" strokeLinejoin="round" strokeLinecap="round" />
        {/* Live pulse dot at the right edge — Robinhood signature element */}
        <circle cx={lastX} cy={lastY} r="6" fill={`url(#${gradientId}-pulse)`} opacity="0.7" />
        <circle cx={lastX} cy={lastY} r="3" fill={color} opacity="0.95" />
        {/* Hover crosshair */}
        {tooltipIndex != null && tooltipX != null && tooltipY != null && (
          <>
            <line x1={tooltipX} y1={padY} x2={tooltipX} y2={height - padY} stroke="#475569" strokeWidth="0.8" />
            <circle cx={tooltipX} cy={tooltipY} r="5" fill="#fff" stroke={color} strokeWidth="2" />
          </>
        )}
      </svg>
      {tooltipIndex != null && tooltipX != null && tooltipY != null ? (
        <div style={{ position: 'absolute', top: 12, right: 12, background: '#111827', border: '1px solid #334155', borderRadius: 6, padding: '6px 10px', fontSize: 11, color: '#e2e8f0', pointerEvents: 'none', whiteSpace: 'nowrap' }}>
          <div style={{ fontWeight: 600, color: '#c9a84c', marginBottom: 2 }}>{formatMinute(sampledTimestamps[tooltipIndex])}</div>
          <div style={{ fontWeight: 700, color: '#f8fafc' }}>{formatPrice(sampledData[tooltipIndex])}</div>
          <div style={{ fontSize: 10, color: change == null || change === 0 ? '#94a3b8' : change > 0 ? '#22c55e' : '#ef4444' }}>
            {change == null || changePct == null ? '—' : `${change >= 0 ? '+' : ''}${change.toFixed(2)} (${changePct >= 0 ? '+' : ''}${changePct.toFixed(2)}%)`}
          </div>
        </div>
      ) : null}
    </div>
  )
}

/** Per-symbol tick age, so "is this price real time?" has a number beside it.
 *
 *  Asked directly: "Why prices are not real time even though i see Live Feed
 *  badge." A single header badge cannot answer that — it collapses seven symbols
 *  into one word. `prices_meta` already carries each symbol's real feed-edge age
 *  (PriceQuote.tick_timestamp) and its provenance, so show it per row.
 *
 *  A value derived from the option chain or a cached bar is labelled, never shown
 *  as a live print. That distinction is the whole point: ES ticking every 200ms
 *  and IWM last printed 40s ago are both normal, and they should not look alike.
 */
function priceAgeCell(m?: { source?: string; age_sec?: number | null }) {
  if (!m || m.source === 'none' || m.source == null) {
    return { text: 'no feed', color: '#64748b', title: 'No market-data source for this symbol' }
  }
  if (m.source !== 'tick') {
    const label = m.source === 'chain_atm' ? 'chain' : m.source === 'bar_close' ? 'bar close' : m.source
    return {
      text: label, color: '#eab308',
      title: `Derived from ${label}, not a live quote — the feed has not printed for this symbol`,
    }
  }
  const age = m.age_sec
  if (age == null) return { text: '—', color: '#64748b', title: '' }
  // Colour by what the number means for trading, not by an arbitrary cliff:
  // sub-2s is what the order path requires, under 30s is a live feed, beyond
  // that the symbol has genuinely gone quiet.
  const color = age <= 2 ? '#22c55e' : age <= 30 ? '#94a3b8' : '#eab308'
  const text = age < 1 ? '<1s' : age < 60 ? `${Math.round(age)}s` : `${Math.round(age / 60)}m`
  return { text, color, title: `Last tick ${age.toFixed(1)}s ago (from the feed, not the page refresh)` }
}

function PricesPanel({ prices, symbols, pricesMeta }: {
  prices: Record<string, number | null>
  symbols: Record<string, HealthSymbolInfo>
  pricesMeta?: Record<string, { source?: string; age_sec?: number | null; stale?: boolean }>
}) {
  const esInfo = symbols?.ES || ({} as HealthSymbolInfo)
  // Show all instruments from the API response (registry-driven).
  // Display order: known order first, then any new instruments alphabetically.
  const displayOrder = ['ES', 'SPX', 'SPY', 'VIX', 'NQ', 'QQQ', 'IWM', 'TQQQ', 'GLD']
  const allSymbols = Object.keys(prices)
  const ordered = [
    ...displayOrder.filter(s => allSymbols.includes(s)),
    ...allSymbols.filter(s => !displayOrder.includes(s)).sort(),
  ]
  return (
    <LegacyPanel title="📈 Prices">
      <div style={{ maxHeight: ordered.length > 10 ? 320 : undefined, overflowY: ordered.length > 10 ? 'auto' : undefined }}>
      <table style={{ width: '100%', borderCollapse: 'collapse' }}>
        <thead>
          <tr style={{ borderBottom: '1px solid #1e293b' }}>
            <th style={{ textAlign: 'left', padding: '4px 8px', fontSize: 9, color: '#475569', fontWeight: 600, letterSpacing: '.8px' }}>SYMBOL</th>
            <th style={{ textAlign: 'right', padding: '4px 8px', fontSize: 9, color: '#475569', fontWeight: 600, letterSpacing: '.8px' }}>PRICE</th>
            <th style={{ textAlign: 'right', padding: '4px 8px', fontSize: 9, color: '#475569', fontWeight: 600, letterSpacing: '.8px' }} title="Time since this symbol's last real market-data tick">AGE</th>
          </tr>
        </thead>
        <tbody>
          {ordered.map((symbol) => {
            const value = prices[symbol]
            const ageCell = priceAgeCell(pricesMeta?.[symbol])
            const displaySymbol = symbol === 'ES' && esInfo.front_month ? esInfo.front_month : (symbol === 'ES' || symbol === 'NQ' ? `/${symbol}` : symbol)
            const symbolColor = symbol === 'ES' || symbol === 'NQ' ? '#c9a84c' : symbol === 'VIX' ? '#d4a843' : symbol === 'IWM' ? '#f97316' : symbol === 'TQQQ' ? '#ef4444' : symbol === 'GLD' ? '#eab308' : '#b0c4d8'
            const valueColor = value == null ? '#475569' : symbol === 'VIX' && value != null ? (value > 25 ? '#ef4444' : value > 20 ? '#eab308' : '#22c55e') : '#e2e8f0'
            const showUnderlying = symbol === 'ES' && esInfo.option_underlying && esInfo.option_underlying !== esInfo.front_month
            return (
              <Fragment key={symbol}>
                <tr style={{ borderBottom: '1px solid #141c2e' }}>
                  <td style={{ padding: '7px 10px', fontWeight: 800, fontSize: 14, color: symbolColor, letterSpacing: '-0.2px' }}>{displaySymbol}</td>
                  <td style={{ padding: '7px 10px', textAlign: 'right', fontWeight: 700, fontSize: 14, color: valueColor, fontVariantNumeric: 'tabular-nums', letterSpacing: '-0.3px' }}>{formatPrice(value)}</td>
                  <td
                    title={ageCell.title}
                    style={{ padding: '7px 10px', textAlign: 'right', fontSize: 10, fontWeight: 600, color: ageCell.color, fontVariantNumeric: 'tabular-nums', whiteSpace: 'nowrap' }}
                  >{ageCell.text}</td>
                </tr>
                {showUnderlying ? (
                  <tr style={{ borderBottom: '1px solid #141c2e', background: '#0f172a' }}>
                    <td style={{ padding: '3px 8px 3px 16px', fontSize: 10, color: '#eab308' }}>└ 0DTE opts: {esInfo.option_underlying}</td>
                    <td style={{ padding: '3px 8px', textAlign: 'right', fontSize: 10, color: '#94a3b8' }}>(see chain ATM)</td>
                    <td />
                  </tr>
                ) : null}
              </Fragment>
            )
          })}
        </tbody>
      </table>
      </div>
    </LegacyPanel>
  )
}

// Display names for the two ROLES a broker can play. Deliberately separate maps:
// "DXFeed" is the name of Tastytrade's market-data transport and is meaningful for
// a data source, but labelling an EXECUTION broker "DXFeed" would be wrong — orders
// go to Tastytrade, not to a quote feed.
const DATA_BROKER_LABEL: Record<string, string> = {
  ibkr: 'IBKR', tastytrade: 'DXFeed', dxfeed: 'DXFeed', tradier: 'Tradier', schwab: 'Schwab',
}
const EXEC_BROKER_LABEL: Record<string, string> = {
  ibkr: 'IBKR', tastytrade: 'Tastytrade', tradier: 'Tradier', schwab: 'Schwab',
}
const labelFor = (map: Record<string, string>, raw?: string) =>
  raw ? (map[raw] ?? raw.toUpperCase()) : ''

/** Compact tinted chip — used for broker roles in the Market Data panel. */
function RoleChip({ text, color, title }: { text: string; color: string; title: string }) {
  return (
    <span
      title={title}
      style={{
        display: 'inline-block',
        padding: '1px 7px',
        borderRadius: 4,
        background: `${color}1f`,
        border: `1px solid ${color}55`,
        color,
        fontSize: 9.5,
        fontWeight: 800,
        letterSpacing: 0.7,
        textTransform: 'uppercase',
        lineHeight: 1.7,
      }}
    >{text}</span>
  )
}

function MDMPanel({ mdm, greekStreaming, priceCount, marketDataMetrics, brokerRouting }: { mdm: { total: number; limit: number; by_owner: Record<string, number> }; greekStreaming: Record<string, number>; priceCount: number; marketDataMetrics?: HealthFullSnapshot['market_data_metrics']; brokerRouting?: HealthFullSnapshot['broker_routing'] }) {
  const isUnlimited = mdm.limit >= 999
  const dataLabel = labelFor(DATA_BROKER_LABEL, brokerRouting?.data_broker)
  const execLabel = labelFor(EXEC_BROKER_LABEL, brokerRouting?.execution_broker)
  // Unknown is rendered as unknown. Defaulting to "IBKR" here would put a
  // confident wrong broker name on a safety page.
  const routingKnown = Boolean(brokerRouting && dataLabel && execLabel)
  const splitMode = routingKnown && brokerRouting!.data_broker !== brokerRouting!.execution_broker
  // Stabilize slot count — use highest value seen in last 5s to prevent flickering
  const stableSlotsRef = useRef({ value: mdm.total, lastChange: Date.now() })
  if (mdm.total >= stableSlotsRef.current.value) {
    stableSlotsRef.current = { value: mdm.total, lastChange: Date.now() }
  } else if (Date.now() - stableSlotsRef.current.lastChange > 5000) {
    // Only decrease after 5s of lower values (prevents flicker on brief dips)
    stableSlotsRef.current = { value: mdm.total, lastChange: Date.now() }
  }
  const stableSlots = stableSlotsRef.current.value
  const pct = isUnlimited ? Math.min(30, Math.round((stableSlots / 200) * 100)) : (mdm.limit ? Math.round((stableSlots / mdm.limit) * 100) : 0)
  const color = isUnlimited ? '#22c55e' : (
    !mdm.limit ? '#22c55e' :
    stableSlots >= 94 ? '#ef4444' :   // 94–95: red   — critical
    stableSlots >= 91 ? '#f97316' :   // 91–93: orange — warning
    '#22c55e'                          // ≤90:   green  — healthy
  )
  const activeGreeks = Object.entries(greekStreaming).filter(([, v]) => v > 0)
  const totalGreeks = activeGreeks.reduce((a, [, b]) => a + b, 0)
  const sbt = marketDataMetrics?.slots_by_type
  return (
    <LegacyPanel title="📊 Market Data">
      {/* Slot suffix names the CONFIGURED data source. It used to hardcode
          "(DXFeed)" whenever the slot limit was unlimited — inferring the source
          from a side effect, which could contradict the actual setting. */}
      <div className="row"><span className="k">Slots</span><span className="v">{stableSlots}{isUnlimited ? ` · ∞${dataLabel ? ` (${dataLabel})` : ''}` : ` / ${mdm.limit}`}</span></div>
      <div style={{ background: '#131a2b', borderRadius: 3, height: 6, margin: '4px 0', overflow: 'hidden' }}>
        <div style={{ height: '100%', width: `${pct}%`, background: color, borderRadius: 3 }}></div>
      </div>
      {sbt ? (
        <div className="row"><span className="k">Breakdown</span><span className="v" style={{ fontSize: 10, color: '#94a3b8' }}>Prices {sbt.prices} · Greeks {Math.max(sbt.greeks, stableSlots > 200 ? 200 : sbt.greeks)}</span></div>
      ) : null}
      <div className="row"><span className="k">Price Feeds</span><span className="v" style={{ color: priceCount > 0 ? '#22c55e' : '#ef4444' }}>{priceCount} streaming</span></div>
      {activeGreeks.map(([sym, count]) => (
        <div key={sym} className="row"><span className="k">Greeks {sym}</span><span className="v">{count} streaming</span></div>
      ))}
      <div className="row"><span className="k">Total Greeks</span><span className="v">{totalGreeks}</span></div>
      {/* Data source → execution broker → liveness, as chips.
          Role is carried by colour (cyan = feed, gold = orders) plus tooltips and
          an aria-label, rather than by inline caption words which crowded the row.
          Split mode is the case worth seeing at a glance. */}
      <div className="row">
        <span className="k">Data Type</span>
        <span
          className="v"
          style={{ display: 'inline-flex', alignItems: 'center', gap: 6, whiteSpace: 'nowrap' }}
          aria-label={
            routingKnown
              ? (splitMode
                  ? `Market data from ${dataLabel}; orders routed to ${execLabel}; live data`
                  : `${dataLabel} for both market data and orders; live data`)
              : 'Broker routing unknown; live data'
          }
        >
          {routingKnown ? (
            splitMode ? (
              <>
                <RoleChip text={dataLabel} color="#38bdf8" title="Market data source" />
                <span style={{ color: '#3f4c63', fontSize: 10, fontWeight: 700 }}>→</span>
                <RoleChip text={execLabel} color="#c9a84c" title="Order execution broker" />
              </>
            ) : (
              <RoleChip text={dataLabel} color="#38bdf8" title="Market data source and order execution broker" />
            )
          ) : (
            <RoleChip
              text="routing unknown"
              color="#eab308"
              title="config_broker could not be read — the data source and execution broker are unknown, not defaulted to IBKR"
            />
          )}
          <span style={{ color: '#22c55e', fontWeight: 800, fontSize: 11, letterSpacing: 0.6 }}>LIVE</span>
        </span>
      </div>
      {/* ── Extended Market Data Metrics ────────────────────── */}
      {marketDataMetrics ? (
        <>
          <div style={{ height: 1, background: '#1e293b', margin: '5px 0 4px' }} />
          {marketDataMetrics.chain_contracts_live > 0 || marketDataMetrics.chain_contracts_expected > 0 ? (
            <div className="row"><span className="k">Chain Contracts</span><span className="v" style={{ fontVariantNumeric: 'tabular-nums' }}>{marketDataMetrics.chain_contracts_live}{marketDataMetrics.chain_contracts_expected > 0 ? ` / ${marketDataMetrics.chain_contracts_expected}` : ''} live</span></div>
          ) : null}
          <div className="row"><span className="k">Timeframes</span><span className="v" style={{ fontVariantNumeric: 'tabular-nums' }}>{marketDataMetrics.timeframes_active} active</span></div>
          <div className="row"><span className="k">Bars Cached</span><span className="v" style={{ fontVariantNumeric: 'tabular-nums', color: '#64748b' }}>{marketDataMetrics.total_bars_cached.toLocaleString()}</span></div>
        </>
      ) : null}
    </LegacyPanel>
  )
}

function SystemPanel({
  system,
  esGate,
  greekStreaming,
  scannersCount,
  processMetrics,
  brokerMetrics,
}: {
  system: HealthFullSnapshot['data']['system']
  esGate: HealthFullSnapshot['data']['es_gate']
  greekStreaming: Record<string, number>
  scannersCount: number
  processMetrics?: HealthFullSnapshot['process_metrics']
  brokerMetrics?: HealthFullSnapshot['broker_metrics']
}) {
  // Format uptime as compact human-readable
  const uptimeLabel = (() => {
    if (!processMetrics?.uptime_seconds) return null
    const s = processMetrics.uptime_seconds
    if (s < 60) return `${Math.round(s)}s`
    if (s < 3600) return `${Math.floor(s / 60)}m`
    const h = Math.floor(s / 3600)
    const m = Math.floor((s % 3600) / 60)
    return m > 0 ? `${h}h ${m}m` : `${h}h`
  })()

  // Memory: the watchdog's own measurement (physical footprint on macOS, RSS
  // elsewhere) as a share of its restart threshold, both from the backend.
  const memMb = processMetrics ? (processMetrics.memory_mb ?? processMetrics.rss_mb) : 0
  const memRestartMb = processMetrics?.restart_mb ?? 2000
  const memPct = processMetrics ? Math.min(100, Math.round((memMb / memRestartMb) * 100)) : 0
  const memColor = processMetrics?.memory_status === 'critical' ? '#ef4444' : processMetrics?.memory_status === 'warning' ? '#eab308' : '#22c55e'
  const cpuColor = (processMetrics?.cpu_percent ?? 0) > 80 ? '#ef4444' : (processMetrics?.cpu_percent ?? 0) > 50 ? '#eab308' : '#22c55e'
  const latencyColor = (brokerMetrics?.latency_ms ?? 0) > 2000 ? '#ef4444' : (brokerMetrics?.latency_ms ?? 0) > 500 ? '#eab308' : '#94a3b8'

  return (
    <LegacyPanel title="⚙️ System">
      {system.dry_run ? (
        <div style={{ background: '#ca8a0422', border: '1px solid #eab30844', borderRadius: 4, padding: '4px 8px', marginBottom: 6, textAlign: 'center' }}>
          <span style={{ color: '#eab308', fontSize: 10, fontWeight: 700 }}>⚠️ DRY RUN — Orders logged only</span>
        </div>
      ) : null}
      <div className="row"><span className="k">ES Gate</span><span className="v" style={{ color: esGate.open ? '#22c55e' : '#ef4444' }}>{esGate.label}</span></div>
      <div className="row"><span className="k">Running</span><span className="v" style={{ color: system.running ? '#22c55e' : '#ef4444' }}>{system.running ? 'YES' : 'NO'}</span></div>
      <div className="row"><span className="k">PID</span><span className="v">{system.pid || '—'}</span></div>
      <div className="row"><span className="k">Brokers</span><span className="v" style={{ fontSize: 9, display: 'flex', gap: 8 }}>
        <span style={{ display: 'inline-flex', alignItems: 'center', gap: 3 }}>
          <span style={{ width: 5, height: 5, borderRadius: '50%', background: system.broker_connected ? '#c9a84c' : '#334155', boxShadow: system.broker_connected ? '0 0 4px #c9a84c' : 'none' }}/>
          <span style={{ color: system.broker_connected ? '#e2e8f0' : '#475569' }}>TWS</span>
        </span>
        <span style={{ display: 'inline-flex', alignItems: 'center', gap: 3 }}>
          <span style={{ width: 5, height: 5, borderRadius: '50%', background: (system as any).dxfeed_connected ? '#c9a84c' : '#334155', boxShadow: (system as any).dxfeed_connected ? '0 0 4px #c9a84c' : 'none' }}/>
          <span style={{ color: (system as any).dxfeed_connected ? '#e2e8f0' : '#475569' }}>DXFeed</span>
        </span>
        <span style={{ display: 'inline-flex', alignItems: 'center', gap: 3 }}>
          <span style={{ width: 5, height: 5, borderRadius: '50%', background: (system as any).tastytrade_connected ? '#c9a84c' : '#334155', boxShadow: (system as any).tastytrade_connected ? '0 0 4px #c9a84c' : 'none' }}/>
          <span style={{ color: (system as any).tastytrade_connected ? '#e2e8f0' : '#475569' }}>Tastytrade</span>
        </span>
        <span style={{ display: 'inline-flex', alignItems: 'center', gap: 3 }}>
          <span style={{ width: 5, height: 5, borderRadius: '50%', background: (system as any).tradier_connected ? '#c9a84c' : '#334155', boxShadow: (system as any).tradier_connected ? '0 0 4px #c9a84c' : 'none' }}/>
          <span style={{ color: (system as any).tradier_connected ? '#e2e8f0' : '#475569' }}>Tradier</span>
        </span>
        <span style={{ display: 'inline-flex', alignItems: 'center', gap: 3 }}>
          <span style={{ width: 5, height: 5, borderRadius: '50%', background: (system as any).schwab_connected ? '#c9a84c' : '#334155', boxShadow: (system as any).schwab_connected ? '0 0 4px #c9a84c' : 'none' }}/>
          <span style={{ color: (system as any).schwab_connected ? '#e2e8f0' : '#475569' }}>Schwab</span>
        </span>
      </span></div>
      <div className="row"><span className="k">Shutdown</span><span className="v">{system.shutdown ? 'YES' : 'NO'}</span></div>
      <div className="row"><span className="k">Greeks</span><span className="v">{Object.values(greekStreaming).reduce((a, b) => a + (b ?? 0), 0)} streaming</span></div>
      <div className="row"><span className="k">Scanners</span><span className="v">{scannersCount}</span></div>
      {/* ── Process & Broker Metrics ──────────────────────────── */}
      {processMetrics ? (
        <>
          <div style={{ height: 1, background: '#1e293b', margin: '5px 0 4px' }} />
          <div className="row"><span className="k">CPU</span><span className="v" style={{ color: cpuColor, fontVariantNumeric: 'tabular-nums' }}>{processMetrics.cpu_percent}%</span></div>
          <div className="row" style={{ alignItems: 'center' }}>
            <span className="k">Memory</span>
            <span className="v" style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
              <span style={{ display: 'inline-block', width: 40, height: 4, borderRadius: 2, background: '#131a2b', overflow: 'hidden', flexShrink: 0 }}>
                <span style={{ display: 'block', height: '100%', width: `${memPct}%`, background: memColor, borderRadius: 2 }} />
              </span>
              <span style={{ color: memColor, fontVariantNumeric: 'tabular-nums' }} title={processMetrics.memory_source === 'phys_footprint' ? `Physical footprint (RSS ${processMetrics.rss_mb} MB)` : 'RSS'}>{memMb} MB</span>
            </span>
          </div>
          <div className="row"><span className="k">Threads</span><span className="v" style={{ fontVariantNumeric: 'tabular-nums' }}>{processMetrics.threads}</span></div>
          <div className="row"><span className="k">Open FDs</span><span className="v" style={{ fontVariantNumeric: 'tabular-nums' }}>{processMetrics.open_fds ?? '—'}</span></div>
          {uptimeLabel ? (
            <div className="row"><span className="k">Uptime</span><span className="v" style={{ color: '#94a3b8' }}>{uptimeLabel}</span></div>
          ) : null}
          <div className="row"><span className="k">GC Cycles</span><span className="v" style={{ color: '#64748b', fontVariantNumeric: 'tabular-nums' }}>{processMetrics.gc_collections}</span></div>
          {processMetrics.db_size_mb != null ? (
            <div className="row"><span className="k">DB Size</span><span className="v" style={{ color: '#64748b', fontVariantNumeric: 'tabular-nums' }}>{processMetrics.db_size_mb} MB</span></div>
          ) : null}
          {brokerMetrics ? (
            <>
              <div className="row">
                <span className="k">Latency</span>
                <span className="v" style={{ display: 'flex', alignItems: 'center', gap: 5, fontVariantNumeric: 'tabular-nums' }}>
                  {brokerMetrics.latency_ms != null ? (
                    <>
                      <span style={{ color: latencyColor }}>{brokerMetrics.latency_ms}ms</span>
                      {brokerMetrics.last_ping_age_s != null && brokerMetrics.last_ping_age_s > 40 && (
                        <span style={{ color: '#64748b', fontSize: 9 }}>
                          ({Math.round(brokerMetrics.last_ping_age_s)}s ago)
                        </span>
                      )}
                    </>
                  ) : (
                    <span style={{ color: '#475569' }}>
                      {brokerMetrics.last_ping_age_s == null ? '…' : '—'}
                    </span>
                  )}
                </span>
              </div>
            </>
          ) : null}
        </>
      ) : null}
    </LegacyPanel>
  )
}

function InstrumentPanel({
  prices,
  es2mCloses,
  es2mTimestamps,
  scanners,
  primaryTrade,
  configuredTrade,
}: {
  prices: Record<string, number | null>
  es2mCloses: number[]
  es2mTimestamps: string[]
  scanners: string[]
  primaryTrade: string
  configuredTrade?: string
}) {
  const displayTrade = configuredTrade || primaryTrade
  const currentPrice = prices[displayTrade] ?? prices.ES ?? 0
  const openPrice = es2mCloses.length > 0 ? es2mCloses[0] : currentPrice
  const changePct = openPrice > 0 ? ((currentPrice - openPrice) / openPrice) * 100 : 0
  const isUp = currentPrice >= openPrice

  // Instrument metadata lookup — driven by registry, with fallback
  const { instruments: registryInstruments } = useInstruments()
  const INSTRUMENT_META: Record<string, { color: string; description: string }> = useMemo(() => {
    if (registryInstruments.length > 0) {
      const map: Record<string, { color: string; description: string }> = {}
      for (const inst of registryInstruments) {
        map[inst.symbol] = { color: inst.color, description: `${inst.symbol} ${inst.name} (${inst.exchange})` }
      }
      return map
    }
    // Fallback if registry hasn't loaded yet
    return {
      ES:   { color: '#c9a84c', description: 'ES Futures (CME)' },
      SPX:  { color: '#60a5fa', description: 'SPX Index (CBOE)' },
      NQ:   { color: '#3b82f6', description: 'NQ Futures (CME)' },
      SPY:  { color: '#8b5cf6', description: 'SPY ETF (ARCA)' },
      QQQ:  { color: '#ec4899', description: 'QQQ ETF (NASDAQ)' },
      IWM:  { color: '#f97316', description: 'IWM Russell 2000 ETF (ARCA)' },
      TQQQ: { color: '#ef4444', description: 'TQQQ 3× Nasdaq ETF (NASDAQ)' },
      GLD:  { color: '#eab308', description: 'GLD Gold ETF (ARCA)' },
    }
  }, [registryInstruments])
  const meta = INSTRUMENT_META[displayTrade] ?? { color: '#c9a84c', description: displayTrade }
  const labelColor = meta.color
  const description = meta.description

  // Scanner count for this instrument
  const scannerCount = scanners.filter((s) =>
    s.toUpperCase().startsWith(`${displayTrade}_`) || s.toUpperCase().includes(`${displayTrade}-`)
  ).length

  // ATM IV removed — shown in Options Intelligence IV Regime card instead

  return (
    <LegacyPanel title="🎯 Trading Instrument" bodyStyle={{ padding: '5px 8px', minHeight: 150 }}>
      {/* Single row: instrument info left + sparkline right — layout unchanged */}
      <div style={{ display: 'grid', gridTemplateColumns: '140px 1fr', gap: 8, height: '100%' }}>
        <div style={{ display: 'flex', flexDirection: 'column', justifyContent: 'center', padding: '2px 0' }}>
          <div style={{ fontSize: 26, fontWeight: 900, color: labelColor, letterSpacing: 1.5, lineHeight: 1 }}>{displayTrade}</div>
          <div style={{ fontSize: 9, color: '#64748b', marginTop: 2 }}>{description}</div>
          <div style={{ fontSize: 16, fontWeight: 800, color: '#e2e8f0', marginTop: 4 }}>{formatPrice(currentPrice)}</div>
          {changePct !== 0 && (
            <div style={{ fontSize: 10, color: isUp ? '#22c55e' : '#ef4444', marginTop: 2, fontWeight: 700 }}>
              {isUp ? '▲' : '▼'} {Math.abs(changePct).toFixed(2)}%
            </div>
          )}
          <div style={{ fontSize: 9, color: '#64748b', marginTop: 3 }}>{scannerCount} scanners</div>
        </div>
        <div style={{ display: 'flex', flexDirection: 'column', minWidth: 0 }}>
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 3 }}>
            <div style={{ fontSize: 8, color: '#64748b' }}>{displayTrade} 2m trend</div>
            <div style={{ fontSize: 8, color: '#475569' }}>{es2mCloses.length} bars</div>
          </div>
          <div style={{ flex: 1, minHeight: 110, background: '#0a0f18', borderRadius: 4, padding: 4, border: '1px solid #1e293b22' }}>
            {es2mCloses.length > 0 ? (
              <InstrumentSparkline data={es2mCloses} timestamps={es2mTimestamps} />
            ) : (
              <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'center', height: '100%', color: '#475569', fontSize: 11 }}>No chart data</div>
            )}
          </div>
        </div>
      </div>
    </LegacyPanel>
  )
}

function DeltaCard({
  side,
  data,
  info,
}: {
  side: 'C' | 'P'
  data: HealthSymbolInfo['delta50']['C'] | HealthSymbolInfo['delta50']['P'] | undefined
  info: HealthSymbolInfo
}) {
  const isCall = side === 'C'
  const exact = data && data.strike != null && ['live', 'exact', 'approx', 'near_atm'].includes(data.status)
  const accent = isCall ? '#22c55e' : '#ef4444'
  const title = `${isCall ? 'CALL' : 'PUT'} Δ50`
  const strikeColor = isCall ? '#7fb8a0' : '#d4807a'
  let reason = 'Waiting for live ATM greeks'
  if (data?.status === 'outside_rth' || info?.session_active === false) reason = 'Outside RTH'
  else if (data?.status === 'no_chain') reason = 'No chain loaded'
  else if (data?.status === 'no_atm') reason = 'No ATM price'
  else if (data?.status === 'stale_greeks') reason = 'Stale greeks (>120s)'
  else if (data?.status === 'near_atm') reason = 'Near ATM quote'
  else if (data?.status === 'approx') reason = 'Approx Δ50'
  else if (data?.status === 'unavailable') reason = 'Unavailable'

  // Determine freshness indicator
  const ageSec = data?.age_sec ?? null
  const isFresh = ageSec != null && ageSec < 5
  const isStale = ageSec != null && ageSec > 30
  const ageColor = isFresh ? '#22c55e' : isStale ? '#ef4444' : '#eab308'

  return (
    <div style={{ flex: 1, background: '#131a2b', borderRadius: 6, padding: '6px 8px', borderLeft: `3px solid ${exact ? accent : '#eab30866'}`, opacity: exact ? 1 : 0.85, display: 'flex', flexDirection: 'column', justifyContent: 'space-between' }}>
      <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 4 }}>
        <div style={{ fontSize: 9, color: exact ? accent : '#eab308', textTransform: 'uppercase', letterSpacing: '.6px', fontWeight: 700 }}>{title}</div>
        {exact && ageSec != null && (
          <div style={{ fontSize: 7, color: ageColor, display: 'flex', alignItems: 'center', gap: 2 }}>
            <span style={{ width: 4, height: 4, borderRadius: '50%', background: ageColor, animation: isFresh ? 'pulse 1s infinite' : 'none' }} />
            {ageSec.toFixed(1)}s
          </div>
        )}
      </div>
      {exact ? (
        <>
          <div style={{ fontSize: 18, fontWeight: 900, color: strikeColor, margin: '1px 0 2px', fontVariantNumeric: 'tabular-nums', lineHeight: 1 }}>{data.strike}</div>
          <div style={{ fontSize: 8, color: '#94a3b8', marginBottom: 4, fontWeight: 600 }}>δ {data.delta != null ? data.delta.toFixed(3) : '—'}</div>
          <div style={{ display: 'flex', gap: 4, background: '#0f172a', borderRadius: 3, padding: '4px 6px', marginBottom: 4 }}>
            <div style={{ flex: 1 }}>
              <div style={{ fontSize: 7, color: '#64748b', textTransform: 'uppercase', letterSpacing: '.5px', fontWeight: 600, marginBottom: 1 }}>Bid</div>
              <div style={{ fontSize: 11, fontWeight: 800, color: '#22c55e', fontVariantNumeric: 'tabular-nums' }}>
                {data.bid != null ? `$${data.bid.toFixed(2)}` : '—'}
              </div>
            </div>
            <div style={{ width: 1, background: '#334155' }} />
            <div style={{ flex: 1, textAlign: 'right' }}>
              <div style={{ fontSize: 7, color: '#64748b', textTransform: 'uppercase', letterSpacing: '.5px', fontWeight: 600, marginBottom: 1 }}>Ask</div>
              <div style={{ fontSize: 11, fontWeight: 800, color: '#ef4444', fontVariantNumeric: 'tabular-nums' }}>
                {data.ask != null ? `$${data.ask.toFixed(2)}` : '—'}
              </div>
            </div>
          </div>
          {data.bid != null && data.ask != null && (
            <div style={{ fontSize: 7, color: '#94a3b8', textAlign: 'center', background: '#0a0f18', borderRadius: 3, padding: '2px 4px', fontWeight: 600 }}>
              spread ${(data.ask - data.bid).toFixed(2)}
            </div>
          )}
        </>
      ) : (
        <>
          <div style={{ fontSize: 11, color: '#94a3b8', margin: '6px 0', fontWeight: 500 }}>{reason}</div>
          {info?.greeks_range && info?.atm_band?.atm ? (
            <div style={{ fontSize: 8, color: '#475569' }}>
              cached: {info.greeks_range} · ATM: {info.atm_band.atm}
            </div>
          ) : null}
        </>
      )}
    </div>
  )
}

function ChainPanel({ symbol, info }: { symbol: string; info: HealthSymbolInfo }) {
  const isFutures = symbol === 'ES' || symbol === 'NQ'
  const isEquity = symbol === 'SPX' || symbol === 'SPY' || symbol === 'QQQ'
  const emoji = isFutures ? '🟡' : isEquity ? '🔵' : '🟢'
  const label = symbol === 'ES' && info.front_month ? info.front_month : symbol
  const showOptUnderlying = symbol === 'ES' && info.option_underlying && info.option_underlying !== info.front_month
  return (
    // flex: 1 + overflow: hidden — NO scroll, content sized to fit
    <div className="panel" style={{ flex: 1, minHeight: 0, display: 'flex', flexDirection: 'column', overflow: 'hidden' }}>
      <div className="ph">
        <span className="pt">{emoji} {symbol} Options Chain</span>
        <span style={{ marginLeft: 'auto', fontSize: 8, color: '#475569' }}>{info.trading_class || ''}</span>
      </div>
      <div className="pb" style={{ flex: 1, minHeight: 0, overflowY: 'hidden', padding: '6px 8px', display: 'flex', flexDirection: 'column', gap: 6 }}>
        {/* Compact header bar */}
        <div style={{
          fontSize: 9, fontWeight: 700, color: '#60a5fa',
          padding: '3px 6px', background: '#131a2b', borderRadius: 3,
          display: 'flex', alignItems: 'center', gap: 5, flexWrap: 'wrap',
        }}>
          <span>{label}</span>
          {showOptUnderlying && <span style={{ fontSize: 7, color: '#eab308', fontWeight: 600 }}>(opts: {info.option_underlying})</span>}
          <span style={{ fontSize: 7, color: '#94a3b8' }}>{info.trading_class || ''} · exp {info.expiry || '—'}</span>
          <span style={{ fontSize: 7, color: info.chain_loaded ? '#22c55e' : '#ef4444', marginLeft: 'auto' }}>
            {info.chain_loaded ? '✓ LOADED' : '✗ NO CHAIN'}
          </span>
        </div>
        {/* 3 key stats in a tight row */}
        <div style={{ display: 'flex', gap: 4 }}>
          {[
            { k: 'Strikes', v: `${info.strikes || 0}${info.strike_range ? ` (${info.strike_range})` : ''}` },
            { k: 'Greeks', v: `${info.greeks_count || 0}${info.greeks_range ? ` (${info.greeks_range})` : ''}` },
            { k: 'ATM', v: info.atm_band?.atm ? `${info.atm_band.atm} ${info.atm_band?.ready ? '✓' : '…'}` : '—' },
          ].map(({ k, v }) => (
            <div key={k} style={{ flex: 1, background: '#0d1525', borderRadius: 3, padding: '3px 5px', border: '1px solid #1e293b' }}>
              <div style={{ fontSize: 7, color: '#475569', textTransform: 'uppercase', letterSpacing: 0.6 }}>{k}</div>
              <div style={{ fontSize: 9, fontWeight: 700, color: '#c8d4e0', fontVariantNumeric: 'tabular-nums', marginTop: 1 }}>{v}</div>
            </div>
          ))}
        </div>
        {/* Delta50 cards — expanded to fill remaining space */}
        <div style={{ display: 'flex', gap: 6, flex: 1, minHeight: 0 }}>
          <DeltaCard side="C" data={info.delta50?.C} info={info} />
          <DeltaCard side="P" data={info.delta50?.P} info={info} />
        </div>
      </div>
    </div>
  )
}

/* ─────────────────────────────────────────────────────────────────
   Multi-timeframe candle chart grid for the Health page.
   Shows 1m → 2m → 5m → 10m mini candlestick charts per instrument.
   Fetches once per symbol on mount and auto-refreshes every 15s.
───────────────────────────────────────────────────────────────── */

const CHART_SYMBOLS_FALLBACK = ['ES', 'SPX', 'SPY', 'NQ', 'QQQ', 'VIX', 'IWM', 'TQQQ', 'GLD'] as const
// Fallback used before useInstruments() hook resolves in components.
const CHART_SYMBOLS = CHART_SYMBOLS_FALLBACK
const CHART_TFS = ['1m', '2m', '5m', '10m'] as const
const TF_FETCH = '1 min,2 mins,5 mins,10 mins'
const MONO_FONT = "'SF Mono','Fira Code','Consolas',monospace"

function fmtCandleTime(t: string): string {
  const d = new Date(t)
  if (Number.isNaN(d.getTime())) return ''
  return `${String(d.getHours()).padStart(2,'0')}:${String(d.getMinutes()).padStart(2,'0')}`
}

/** Tiny SVG candlestick chart — fixed viewBox, no deps */
function MiniCandleChart({ candles, isLive, warming }: { candles: OhlcBar[]; isLive?: boolean; warming?: boolean }) {
  const [hIdx, setHIdx] = useState<number | null>(null)

  if (warming) {
    // REQ-6.3 / REQ-2.3: Symbol bar subscriptions not yet active — show Warming spinner.
    return (
      <div style={{ display:'flex', alignItems:'center', justifyContent:'center',
        height:'100%', color:'#c9a84c', fontSize:8, gap:3 }}>
        <span style={{ opacity:0.7 }}>⏳</span>
        <span>Warming</span>
      </div>
    )
  }

  if (candles.length < 2) {
    // REQ-2.2: Confirmed empty (fetched but no bars) — distinct from warming.
    return (
      <div style={{ display:'flex', alignItems:'center', justifyContent:'center',
        height:'100%', color:'#1e293b', fontSize:8 }}>
        no data
      </div>
    )
  }

  const W = 280; const H = 80
  const PAD_T = 4; const PAD_B = 12; const PAD_L = 2; const PAD_R = 2
  const chartW = W - PAD_L - PAD_R
  const chartH = H - PAD_T - PAD_B
  const n = candles.length

  const priceMin = Math.min(...candles.map(c => c.l))
  const priceMax = Math.max(...candles.map(c => c.h))
  const priceRange = priceMax - priceMin || 1

  const slotW = chartW / n
  const bodyW = Math.max(1.5, Math.min(slotW * 0.72, 8))
  const toY = (p: number) => PAD_T + chartH - ((p - priceMin) / priceRange) * chartH
  const toX = (i: number) => PAD_L + (i + 0.5) * slotW

  // Time labels — at most 4 evenly spaced
  const labelStep = Math.max(1, Math.floor(n / 4))
  const timeLabels = Array.from({length: Math.ceil(n / labelStep)}, (_,k) => k * labelStep).filter(i => i < n)

  const ti = hIdx == null ? null : Math.max(0, Math.min(n-1, hIdx))
  const hc = ti == null ? null : candles[ti]

  return (
    <div
      style={{ position:'relative', width:'100%', height:'100%' }}
      onMouseLeave={() => setHIdx(null)}
      onMouseMove={e => {
        const r = e.currentTarget.getBoundingClientRect()
        setHIdx(Math.max(0, Math.min(n-1,
          Math.floor(((e.clientX - r.left - PAD_L) / Math.max(r.width - PAD_L - PAD_R, 1)) * n)
        )))
      }}
    >
      <svg viewBox={`0 0 ${W} ${H}`} style={{ width:'100%', height:'100%' }} preserveAspectRatio="none">
        {/* Grid */}
        {[0.33, 0.67].map((p, i) => (
          <line key={i} x1={PAD_L} y1={PAD_T + (1-p)*chartH} x2={W-PAD_R} y2={PAD_T + (1-p)*chartH}
            stroke="#0f172a" strokeWidth="0.5" strokeDasharray="2,3" />
        ))}
        {/* Hover highlight */}
        {ti != null && (
          <rect x={toX(ti)-slotW/2} y={PAD_T} width={slotW} height={chartH}
            fill="rgba(255,255,255,0.04)" />
        )}
        {/* Candles */}
        {candles.map((c, i) => {
          const up = c.c >= c.o
          const color = up ? '#22c55e' : '#ef4444'
          const cx = toX(i)
          const bodyTop = toY(Math.max(c.o, c.c))
          const bodyBot = toY(Math.min(c.o, c.c))
          const bodyH = Math.max(1, bodyBot - bodyTop)
          return (
            <g key={i}>
              <line x1={cx} y1={toY(c.h)} x2={cx} y2={bodyTop} stroke={color} strokeWidth={0.8} />
              <line x1={cx} y1={bodyBot} x2={cx} y2={toY(c.l)} stroke={color} strokeWidth={0.8} />
              <rect x={cx-bodyW/2} y={bodyTop} width={bodyW} height={bodyH}
                fill={color} opacity={0.85} rx="0.3" />
            </g>
          )
        })}
        {/* Live dot on last candle */}
        {isLive && (() => {
          const lx = toX(n-1)
          const ly = toY(candles[n-1].c)
          return (
            <circle cx={lx} cy={ly} r="2.5" fill="#facc15" opacity="0.95" />
          )
        })()}
        {/* Time axis */}
        {timeLabels.map(i => (
          <text key={i} x={toX(i)} y={H-2}
            textAnchor="middle" fontSize="6" fill="#334155" fontFamily={MONO_FONT}>
            {fmtCandleTime(candles[i].t)}
          </text>
        ))}
      </svg>
      {/* Hover tooltip */}
      {hc && ti != null && (
        <div style={{
          position:'absolute', top:2,
          ...(ti > n*0.6 ? {left:2} : {right:2}),
          background:'rgba(10,15,24,0.95)',
          border:`1px solid ${hc.c>=hc.o?'#22c55e44':'#ef444444'}`,
          borderRadius:3, padding:'2px 5px',
          pointerEvents:'none', whiteSpace:'nowrap', zIndex:10,
        }}>
          <div style={{fontSize:6, color:'#c9a84c', fontWeight:600}}>{fmtCandleTime(hc.t)}</div>
          {([['O',hc.o],['H',hc.h],['L',hc.l],['C',hc.c]] as [string,number][]).map(([k,v]) => (
            <div key={k} style={{display:'flex', gap:4, fontSize:7}}>
              <span style={{color:'#475569'}}>{k}</span>
              <span style={{color:'#e2e8f0', fontFamily:MONO_FONT, fontWeight:700}}>{v.toFixed(2)}</span>
            </div>
          ))}
        </div>
      )}
    </div>
  )
}

/** One instrument row: symbol label + 4 timeframe candle charts */
function SymbolCandleRow({
  symbol, data, loading,
}: {
  symbol: string
  data: Record<string, BarsMultiTfEntry> | null
  loading: boolean
}) {
  const symColor = symbol === 'ES' || symbol === 'NQ' ? '#c9a84c'
    : symbol === 'SPX' ? '#60a5fa'
    : symbol === 'VIX' ? '#d4a843'
    : '#b0c4d8'

  return (
    <div style={{ display:'grid', gridTemplateColumns:'36px 1fr 1fr 1fr 1fr', gap:4, alignItems:'stretch', minHeight:0 }}>
      {/* Symbol label */}
      <div style={{ display:'flex', alignItems:'center', justifyContent:'center',
        background:'#0d1525', borderRadius:4, border:'1px solid #1e293b' }}>
        <span style={{ fontSize:8, fontWeight:900, color:symColor, letterSpacing:0.5, writingMode:'vertical-rl',
          transform:'rotate(180deg)', lineHeight:1 }}>{symbol}</span>
      </div>

      {/* 4 timeframe charts */}
      {CHART_TFS.map(tf => {
        const entry = data?.[tf]
        const candles = entry?.candles ?? []
        const label = entry?.actual_tf ? entry.actual_tf.replace(' mins','m').replace(' min','m').replace(' hour','h').replace(' hours','h') : tf
        const barCount = entry?.bars ?? 0
        // REQ-2.2 / REQ-6.3: distinguish "still loading" from "confirmed no bars".
        // loading=true with no data yet → warming. loading=false with 0 bars → "no data".
        const isWarming = (loading && barCount === 0) || (data === null && barCount === 0)
        return (
          <div key={tf} style={{ display:'flex', flexDirection:'column', background:'#070d1a',
            border:'1px solid #1a2540', borderRadius:4, overflow:'hidden', minHeight:0 }}>
            {/* Timeframe header */}
            <div style={{ display:'flex', justifyContent:'space-between', alignItems:'center',
              padding:'2px 4px', borderBottom:'1px solid #0d1424', flexShrink:0 }}>
              <span style={{ fontSize:7, fontWeight:700, color:'#2a4a6e', fontFamily:MONO_FONT }}>{label}</span>
              <span style={{ fontSize:7, color: barCount > 0 ? '#334155' : '#1e293b', fontFamily:MONO_FONT }}>
                {isWarming ? '…' : `${barCount}b`}
              </span>
            </div>
            {/* Chart area */}
            <div style={{ flex:1, minHeight:0 }}>
              <MiniCandleChart candles={candles} isLive={barCount > 0} warming={isWarming} />
            </div>
          </div>
        )
      })}
    </div>
  )
}

/** The full candle chart panel — fetches all 6 symbols, refreshes every 10s */
function CandleChartsPanel() {
  const { scannable } = useInstruments()
  const chartSymbols = scannable.length > 0
    ? scannable.map(i => i.symbol)
    : [...CHART_SYMBOLS]

  const [data, setData] = useState<Record<string, Record<string, BarsMultiTfEntry>>>({})
  const [loading, setLoading] = useState<Record<string, boolean>>(
    Object.fromEntries(chartSymbols.map(s => [s, true]))
  )
  // Track how many symbols still have 0 bars across all timeframes (warming detection)
  const warmingRef = useRef<number>(chartSymbols.length)

  const fetchAll = useCallback(async () => {
    await Promise.all(
      chartSymbols.map(async sym => {
        try {
          const res = await getBarsMulti(sym, TF_FETCH, 60)
          setData(prev => ({ ...prev, [sym]: res.timeframes }))
          // Count how many symbols got real bars
          const gotBars = Object.values(res.timeframes || {}).some((tf: unknown) => ((tf as BarsMultiTfEntry).bars ?? 0) > 0)
          if (gotBars) warmingRef.current = Math.max(0, warmingRef.current - 1)
        } catch { /* keep old data on error */ }
        setLoading(prev => ({ ...prev, [sym]: false }))
      })
    )
  }, [])

  useEffect(() => {
    void fetchAll()
    // Start at 2s retry interval while bars are warming (0b), then slow to 10s
    let intervalMs = 2_000
    let timer: ReturnType<typeof setTimeout>
    const schedule = () => {
      if (warmingRef.current <= 0) intervalMs = 10_000
      timer = setTimeout(() => {
        void fetchAll().then(() => schedule())
      }, intervalMs)
    }
    schedule()
    return () => clearTimeout(timer)
  }, [fetchAll])

  return (
    <div className="panel" style={{ flex:1, minHeight:0, display:'flex', flexDirection:'column' }}>
      <div className="ph">
        <span className="pt">🕯️ Multi-TF Candles — 1m · 2m · 5m · 10m</span>
        <span style={{ marginLeft:'auto', fontSize:8, color:'#475569', fontFamily:MONO_FONT }}>
          10s refresh
        </span>
      </div>
      {/* Column headers */}
      <div style={{ display:'grid', gridTemplateColumns:'36px 1fr 1fr 1fr 1fr',
        gap:4, padding:'3px 8px 2px', flexShrink:0 }}>
        <div />
        {CHART_TFS.map(tf => (
          <div key={tf} style={{ textAlign:'center', fontSize:8, fontWeight:700,
            color:'#334155', letterSpacing:0.5 }}>{tf}</div>
        ))}
      </div>
      {/* Symbol rows */}
      <div style={{ flex:1, minHeight:0, overflowY:'auto', padding:'0 8px 6px',
        display:'flex', flexDirection:'column', gap:5 }}>
        {chartSymbols.map(sym => (
          <div key={sym} style={{ flex:1, minHeight:92, maxHeight:120 }}>
            <SymbolCandleRow
              symbol={sym}
              data={data[sym] ?? null}
              loading={loading[sym] ?? true}
            />
          </div>
        ))}
      </div>
    </div>
  )
}

function CandlesPanel({ candles }: { candles: Array<{ symbol: string; timeframe: string; bars: number; ok: boolean; age_sec?: number | null; status?: string }> }) {
  const { scannable } = useInstruments()
  const CANDLE_SYMBOLS = scannable.length > 0
    ? scannable.map(i => i.symbol)
    : ['ES', 'SPX', 'SPY', 'QQQ', 'NQ', 'VIX', 'IWM', 'TQQQ', 'GLD']

  // Timeframe sort order — lower bars first
  const TF_ORDER: Record<string, number> = {
    '1 min': 1, '2 mins': 2, '5 mins': 3, '10 mins': 4,
    '15 mins': 5, '30 mins': 6, '1 hour': 7, '4 hours': 8,
    '1 day': 9, '1 week': 10,
  }

  const focus = candles.filter((item) => CANDLE_SYMBOLS.includes(item.symbol))
  const grouped = focus.reduce<Record<string, typeof focus>>((acc, item) => {
    if (!acc[item.symbol]) acc[item.symbol] = []
    acc[item.symbol].push(item)
    return acc
  }, {})

  // Sort each symbol's timeframes low-to-high
  for (const sym of Object.keys(grouped)) {
    grouped[sym].sort((a, b) => (TF_ORDER[a.timeframe] ?? 99) - (TF_ORDER[b.timeframe] ?? 99))
  }

  const symbols = CANDLE_SYMBOLS.filter((s) => grouped[s])

  const getStatusColor = (ok: boolean, bars: number, _ageSec?: number | null, _timeframe?: string): string => {
    // Dot color is determined solely by the backend's `ok` flag (from bar_cache.get_for_health).
    // The backend applies well-tuned freshness thresholds per timeframe that account for
    // IBKR pacing, token-bucket constraints, and priority-spec scheduling. A redundant
    // client-side age check caused premature yellow dots for non-priority symbols (SPY, QQQ,
    // IWM, TQQQ, VIX) whose refresh intervals are legitimately longer due to token budget.
    if (bars === 0) return '#ef4444'   // red: no data at all
    if (!ok) return '#eab308'          // yellow: backend says stale
    return '#22c55e'                   // green: backend says fresh
  }

  const fmtAge = (s?: number | null) => {
    if (s == null) return ''
    if (s < 60) return `${Math.round(s)}s`
    if (s < 3600) return `${Math.round(s / 60)}m`
    return `${Math.round(s / 3600)}h`
  }

  const SymbolBlock = ({ sym }: { sym: string }) => (
    <div style={{ marginBottom: 10 }}>
      <div style={{
        fontSize: 11, fontWeight: 900, color: '#60a5fa',
        padding: '4px 6px', background: '#131a2b', borderRadius: 3,
        marginBottom: 6, letterSpacing: 1, textTransform: 'uppercase',
      }}>{sym}</div>
      {grouped[sym].map((item) => {
        const dot = getStatusColor(item.ok, item.bars, item.age_sec, item.timeframe)
        const age = fmtAge(item.age_sec)
        return (
          <div key={`${sym}-${item.timeframe}`} style={{
            display: 'flex', justifyContent: 'space-between', alignItems: 'center',
            padding: '5px 6px', borderBottom: '1px solid #0a0f1a',
          }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
              <span style={{ width: 5, height: 5, borderRadius: '50%', background: dot, display: 'inline-block', flexShrink: 0 }} />
              <span style={{ color: '#94a3b8', fontSize: 10, minWidth: 40, fontWeight: 600, textTransform: 'uppercase', letterSpacing: 0.2 }}>{item.timeframe}</span>
            </div>
            <span style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
              <span style={{ fontSize: 10, color: item.bars > 0 ? '#cbd5e1' : '#64748b', fontVariantNumeric: 'tabular-nums', fontWeight: 600 }}>{item.bars}</span>
              {age && <span style={{ fontSize: 9, color: '#64748b', fontWeight: 500, minWidth: 28, textAlign: 'right' }}>{age}</span>}
            </span>
          </div>
        )
      })}
    </div>
  )

  return (
    <div className="panel" style={{ flex: 1, minHeight: 0, display: 'flex', flexDirection: 'column' }}>
      <div className="ph">
        <span className="pt">🕯️ Candles</span>
        <span style={{ marginLeft: 'auto', fontSize: 9, color: '#22c55e', display: 'flex', alignItems: 'center', gap: 4, fontWeight: 700 }}>
          <span style={{ width: 5, height: 5, borderRadius: '50%', background: '#22c55e', animation: 'pulse 2s infinite' }} />
          WS LIVE
        </span>
      </div>
      <div className="pb" style={{ flex: 1, minHeight: 0, overflowY: 'auto', padding: '6px 10px' }}>
        {symbols.length === 0 ? (
          <div style={{ color: '#64748b', textAlign: 'center', padding: 16, fontSize: 11 }}>No candle data</div>
        ) : (
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr 1fr', gap: '10px 8px', alignItems: 'start' }}>
            {symbols.map(sym => <SymbolBlock key={sym} sym={sym} />)}
          </div>
        )}
      </div>
    </div>
  )
}



// ── Pipeline Health Strip ──────────────────────────────────────────────
// Minimal single-line strip. Dot + short label per check. Hover = detail.
//   true  → green glow   (healthy/ok)
//   null  → dim slate    (loading / not started — never alarming)
//   false → amber        (confirmed failure — red only if trading blocked)

interface PipelineComponent { status: string; details: string; last_check: number }
type TriState = boolean | null
type DotItem = { label: string; state: TriState; tip: string }

function PipelineHealthPanel({ health }: { health: HealthFullSnapshot | null }) {
  const [pipelineData, setPipelineData] = useState<{
    trading_safe: boolean
    components: Record<string, PipelineComponent>
  } | null>(null)

  // v2_engine fallback: poll once via REST if WS hasn't delivered it yet
  const [v2Rest, setV2Rest] = useState<{ running: boolean; active_trade_count: number; shadow_mode: boolean } | null>(null)

  // REST polls run only while the page is visible (KIRO-06).
  useActivePageEffect(() => {
    let alive = true
    const poll = async () => {
      try { const r = await fetch('/api/health/pipeline'); if (r.ok && alive) setPipelineData(await r.json()) } catch {/* */}
    }
    const pollFull = async () => {
      try {
        const r = await fetch('/api/health/full')
        if (r.ok && alive) {
          const d = await r.json()
          if (d.v2_engine) setV2Rest(d.v2_engine)
          if (d.pipeline_monitor?.components && !pipelineData) setPipelineData(d.pipeline_monitor)
        }
      } catch {/* */}
    }
    poll(); pollFull()
    const t = setInterval(poll, 15_000)
    const t2 = setInterval(pollFull, 10_000)
    return () => { alive = false; clearInterval(t); clearInterval(t2) }
  }, [])

  const pipeline  = health?.pipeline_monitor ?? pipelineData
  const pc        = (pipeline as any)?.components as Record<string, PipelineComponent> | undefined
  const safe      = (pipeline as any)?.trading_safe ?? true

  const sym       = (health?.data?.instrument?.configured_trade || health?.data?.instrument?.primary_trade || 'ES').toUpperCase()
  const sw        = health?.sync_worker   // null = backend hasn't pushed it yet
  const swOk      = sw != null
  const greeks    = health?.data?.greek_streaming ?? {}
  const chains    = health?.data?.symbols ?? {}
  const chainInfo = chains[sym]
  const v2        = health?.v2_engine ?? v2Rest  // WS preferred, REST fallback

  // Total greek count across all symbols — proxy for "market data / scanners active"
  const totalGreeks = Object.values(greeks).reduce((a, b) => a + (b ?? 0), 0)

  // ── colour map ────────────────────────────────────────────────────────
  // true  → green
  // null  → muted slate (dim, readable, never alarming)
  // false → amber/orange (failed, but only true RED if trading is blocked)
  const dotColor  = (st: TriState) => st === true ? '#22c55e' : st === null ? '#374151' : (safe ? '#f59e0b' : '#ef4444')
  const textColor = (st: TriState) => st === true ? '#22c55e' : st === null ? '#4b5563' : (safe ? '#fbbf24' : '#f87171')
  const dotGlow   = (st: TriState) => st === true ? '0 0 5px rgba(34,197,94,.45)' : 'none'

  // ── safe null-guard helpers ───────────────────────────────────────────
  // Only mark false when we HAVE data confirming failure; null when still loading
  const loaded = health != null  // health snapshot has arrived at least once

  const swState = (key: 'prices' | 'options' | 'positions'): TriState =>
    swOk ? (sw!.types?.[key]?.healthy === true ? true : sw!.types?.[key]?.healthy === false ? false : null) : null

  const swTip = (key: 'prices' | 'options' | 'positions'): string =>
    swOk && sw!.types?.[key]?.age_ms != null ? `${sw!.types[key].age_ms}ms ago` : 'loading'

  // ── groups ────────────────────────────────────────────────────────────
  // Pipeline: use actual component data if available, else null (loading)
  // When broker is disconnected, IBKR pipeline components show as grey (not applicable)
  const brokerConnected = health?.data?.system?.broker_connected === true
  const pipelineDots: DotItem[] = (pc && Object.keys(pc).length > 0)
    ? Object.entries(pc).map(([k, v]) => ({
        label: k === 'ib_connection' ? 'ib' : k === 'order_status_cache' ? 'orders' : k === 'portfolio_cache' ? 'portfolio' : k === 'fill_dispatcher' ? 'fills' : k === 'execution_pipeline' ? 'exec pipeline' : k.replace(/_/g, ' '),
        state: v.status === 'HEALTHY' ? true : v.status === 'DEGRADED' ? null : (!brokerConnected ? null : false),
        tip: !brokerConnected ? 'N/A (broker offline)' : (v.details || v.status),
      }))
    : brokerConnected
      ? [
          { label: 'ib',        state: null as TriState, tip: 'loading' },
          { label: 'orders',    state: null as TriState, tip: 'loading' },
          { label: 'portfolio', state: null as TriState, tip: 'loading' },
          { label: 'fills',     state: null as TriState, tip: 'loading' },
        ]
      : [
          { label: 'ib',        state: null as TriState, tip: 'broker offline' },
        ]

  const syncDots: DotItem[] = [
    { label: 'heartbeat', state: brokerConnected ? (swOk ? (sw!.heartbeat_alive ? true : false) : null) : null, tip: brokerConnected ? (swOk ? `${sw!.heartbeat_age_ms ?? '—'}ms` : 'loading') : 'N/A (DXFeed)' },
    { label: 'prices',    state: swState('prices'),    tip: swTip('prices') },
    { label: 'options',   state: swState('options'),   tip: swTip('options') },
    { label: 'positions', state: brokerConnected ? swState('positions') : null, tip: brokerConnected ? swTip('positions') : 'N/A (DXFeed)' },
  ]

  const instrDots: DotItem[] = [
    {
      label: 'greeks',
      state: loaded ? ((greeks[sym] ?? 0) > 0 ? true : false) : null,
      tip: `${greeks[sym] ?? 0} streaming`,
    },
    {
      label: 'chain',
      state: chainInfo != null ? !!(chainInfo.chain_loaded && (chainInfo.greeks_count ?? 0) > 0) : (loaded ? false : null),
      tip: chainInfo ? `${chainInfo.strikes ?? 0} strikes · ${chainInfo.greeks_count ?? 0} greeks` : 'not loaded',
    },
  ]

  const backendDots: DotItem[] = [
    {
      label: 'v2',
      // v2 being null means it's not in the response yet — grey, not red
      state: (v2 != null) ? (v2.running ? true : false) : null,
      tip: v2 ? `${v2.active_trade_count} trades${v2.shadow_mode ? ' · shadow' : ''}` : 'not started',
    },
    {
      // "mkt data" = any greek streaming active — confirms scanner/signal pipeline is alive
      // strategy_scanners[] can be empty when legacy scanner signals aren't bridged;
      // total greek count is the reliable proxy
      label: 'mkt data',
      state: loaded ? (totalGreeks > 0 ? true : false) : null,
      tip: `${totalGreeks} greeks streaming across all symbols`,
    },
  ]

  // ── sub-components ────────────────────────────────────────────────────
  const D = ({ d }: { d: DotItem }) => (
    <span title={`${d.label}: ${d.tip}`} style={{ display: 'inline-flex', alignItems: 'center', gap: 4, cursor: 'default', whiteSpace: 'nowrap' }}>
      <span style={{
        width: 6, height: 6, borderRadius: '50%', flexShrink: 0, display: 'inline-block',
        backgroundColor: dotColor(d.state), boxShadow: dotGlow(d.state),
      }} />
      <span style={{ color: textColor(d.state), fontWeight: d.state === true ? 500 : 400, fontSize: 10.5 }}>
        {d.label}
      </span>
    </span>
  )

  const Pipe = () => <span style={{ width: 1, height: 10, background: '#1f2937', flexShrink: 0 }} />

  const Tag = ({ t }: { t: string }) => (
    <span style={{ fontSize: 9, color: '#374151', textTransform: 'uppercase', letterSpacing: 1, fontWeight: 700, flexShrink: 0 }}>{t}</span>
  )

  return (
    <div style={{
      display: 'flex', alignItems: 'center', gap: 7, flexWrap: 'wrap',
      padding: '5px 12px', minHeight: 26,
      background: '#080d14', borderRadius: 7, border: '1px solid #111c2a',
      fontSize: 10.5, lineHeight: 1,
    }}>
      {/* TRADING SAFE pill */}
      <span style={{
        fontSize: 9.5, padding: '2px 7px', borderRadius: 3, fontWeight: 700, letterSpacing: 0.4,
        background: safe ? 'rgba(20,83,45,.55)' : 'rgba(127,29,29,.55)',
        color: safe ? '#4ade80' : '#fca5a5',
        border: `1px solid ${safe ? '#14532d' : '#7f1d1d'}`,
        whiteSpace: 'nowrap', flexShrink: 0,
      }}>
        {safe ? 'TRADING SAFE' : 'TRADING BLOCKED'}
      </span>

      <Pipe /><Tag t="TWS" />{brokerConnected
        ? pipelineDots.map(d => <D key={d.label} d={d} />)
        : <span style={{ fontSize: 9, color: '#334155' }}>offline</span>
      }
      <Pipe /><Tag t="DXFeed" />{(health?.data?.system as any)?.dxfeed_connected
        ? [
            { label: 'prices', state: (swState('prices') ?? null) as TriState, tip: 'streaming' },
            { label: 'greeks', state: (loaded ? ((greeks[sym] ?? 0) > 0 ? true : false) : null) as TriState, tip: `${greeks[sym] ?? 0}` },
            { label: 'chain', state: (chainInfo != null ? !!(chainInfo.chain_loaded) : null) as TriState, tip: chainInfo ? `${chainInfo.strikes ?? 0} strikes` : '' },
          ].map(d => <D key={d.label} d={d} />)
        : <span style={{ fontSize: 9, color: '#334155' }}>offline</span>
      }
      <Pipe /><Tag t="Tastytrade" />{(health?.data?.system as any)?.tastytrade_connected
        ? [
            { label: 'exec', state: true as TriState, tip: 'order gateway ready' },
            { label: 'account', state: true as TriState, tip: 'connected' },
          ].map(d => <D key={d.label} d={d} />)
        : <span style={{ fontSize: 9, color: '#334155' }}>offline</span>
      }
      <Pipe /><Tag t={sym} />{instrDots.map(d => <D key={d.label} d={d} />)}
      <Pipe /><Tag t="engine" />{backendDots.map(d => <D key={d.label} d={d} />)}
    </div>
  )
}

// ── Option Bars Readiness Badge ───────────────────────────────────────────────
// Polls /health/option-readiness every 30s and shows a compact strip item.
// Green = 100% ready, yellow = warming (ETA shown), red = <50% ready.
function OptionBarsReadinessBadge() {
  const [data, setData] = useState<OptionReadinessResponse | null>(null)

  useActivePageEffect(() => {
    let cancelled = false
    const fetch = async () => {
      try {
        const res = await getOptionReadiness()
        if (!cancelled) setData(res)
      } catch { /* silent — don't break health page if endpoint missing */ }
    }
    fetch()
    const iv = setInterval(fetch, 30_000)
    return () => { cancelled = true; clearInterval(iv) }
  }, [])

  if (!data || data.strikes_total === 0) return null

  const pct  = data.pct_ready
  const sym  = data.symbol
  const eta  = data.eta_minutes

  let cls   = 'ready'
  let label = `${sym} Bars: ${pct.toFixed(0)}%`
  if (pct >= 100) {
    label = `${sym} Bars: Ready`
  } else if (pct >= 80) {
    cls   = 'loading'   // yellow
    label = `${sym} Bars: ${pct.toFixed(0)}%${eta ? ` (~${eta}m)` : ''}`
  } else {
    cls   = 'error'     // red
    label = `${sym} Bars: ${pct.toFixed(0)}% ⚠${eta ? ` ~${eta}m` : ''}`
  }

  const tip = `${data.strikes_ready}/${data.strikes_total} strikes ready` +
    (data.strikes_warming > 0 ? `, ${data.strikes_warming} warming` : '') +
    (data.strikes_empty   > 0 ? `, ${data.strikes_empty} not started` : '') +
    (eta ? ` — ETA ~${eta} min` : '')

  return (
    <span className="r-item" title={tip}>
      <span className={`r-val ${cls}`}>{label}</span>
    </span>
  )
}

export function HealthPage() {
  const { mode } = useMode()
  const [health, setHealthRaw] = useState<HealthFullSnapshot | null>(() => {
    // Instant render from localStorage cache — zero flicker on page load
    // Use a 5-minute TTL to cover backend restart windows (system takes 30-60s to start)
    try {
      const cached = localStorage.getItem('intellect_health_cache')
      if (cached) {
        const parsed = JSON.parse(cached)
        // Use cache if less than 5 minutes old (covers restart gap)
        if (Date.now() - (parsed._cachedAt || 0) < 300000) {
          return parsed as HealthFullSnapshot
        }
      }
    } catch { /* ignore */ }
    return null
  })
  // Throttle display updates to 1s — prices arrive up to 4x/second via WS,
  // causing DOM flicker. We keep the latest data in a ref and only flush to
  // state (triggering a re-render) once per second.
  const _pendingHealth = useRef<HealthFullSnapshot | null>(null)
  const _healthThrottleTimer = useRef<ReturnType<typeof setTimeout> | null>(null)
  const setHealth = (data: HealthFullSnapshot | null) => {
    setHealthRaw(data)
    if (data) {
      try { localStorage.setItem('intellect_health_cache', JSON.stringify({ ...data, _cachedAt: Date.now() })) } catch { /* quota */ }
    }
  }
  const [flowSnapshot, setFlowSnapshot] = useState<ApiEnvelope<FlowSnapshot> | null>(null)
  const [flowHistory, setFlowHistory] = useState<ApiEnvelope<FlowPoint[]> | null>(null)
  const [flowTimeframe] = useState<'10m'>('10m')
  const [error, setError] = useState<string | null>(null)
  const [now, setNow] = useState(Date.now())
  const [reloadNonce, setReloadNonce] = useState(0)
  const [isRecovering, setIsRecovering] = useState(false)

  // Restart state persisted in localStorage so it survives page refresh during restart
  const [restartPending, setRestartPendingRaw] = useState(() => {
    try {
      const stored = localStorage.getItem('intellect_restart')
      if (stored) {
        const parsed = JSON.parse(stored)
        // Expire after 90 seconds (restart shouldn't take longer)
        if (Date.now() - parsed.ts < 90000) return true
        localStorage.removeItem('intellect_restart')
      }
    } catch { /* ignore */ }
    return false
  })
  const [restartNotice, setRestartNoticeRaw] = useState<string | null>(() => {
    try {
      const stored = localStorage.getItem('intellect_restart')
      if (stored) {
        const parsed = JSON.parse(stored)
        if (Date.now() - parsed.ts < 90000) return parsed.notice || '⏳ Restart in progress…'
        localStorage.removeItem('intellect_restart')
      }
    } catch { /* ignore */ }
    return null
  })

  // Wrappers that sync to localStorage
  const setRestartPending = (v: boolean) => {
    setRestartPendingRaw(v)
    if (v) {
      try { localStorage.setItem('intellect_restart', JSON.stringify({ ts: Date.now(), notice: '⏳ Restart in progress…' })) } catch { /* ignore */ }
    } else {
      try { localStorage.removeItem('intellect_restart') } catch { /* ignore */ }
    }
  }
  const setRestartNotice = (v: string | null) => {
    setRestartNoticeRaw(v)
    if (v && !v.startsWith('✓')) {
      try { localStorage.setItem('intellect_restart', JSON.stringify({ ts: Date.now(), notice: v })) } catch { /* ignore */ }
    } else if (!v || v.startsWith('✓')) {
      // Clear on success or null
      try { localStorage.removeItem('intellect_restart') } catch { /* ignore */ }
    }
  }
  const hasHealthRef = useRef(false)
  const flowSymbol = (health?.data.instrument?.configured_trade || health?.data.instrument?.primary_trade || 'ES') as string

  // Page clock: ticks only while the page is visible and resumes at its normal
  // 1 s tick on return, so ages are never more than one tick behind (KIRO-06).
  useActivePageEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 1000)
    return () => clearInterval(timer)
  }, [])

  // Resume restart polling if page reloaded during a restart
  useEffect(() => {
    if (!restartPending) return
    let cancelled = false
    const resumePoll = async () => {
      setRestartNotice('⏳ Reconnecting after restart…')
      const maxAttempts = 25
      let attempts = 0
      while (attempts < maxAttempts && !cancelled) {
        try {
          const result = await getHealthFull()
          if (cancelled) return
          const d = result?.data || {}
          const sys = d.system || {}
          const prices = d.prices || {}
          const symbols = d.symbols || {}
          const status = result?.status || (d as any).status || 'unknown'
          const connected = sys.broker_connected === true
          const hasPrices = !!(prices.ES || prices.SPX)
          const spxChain = symbols.SPX?.chain_loaded === true
          const esChain = symbols.ES?.chain_loaded === true
          const anyChain = spxChain || esChain
          const spxGreeks = (symbols.SPX?.greeks_count || 0) > 0
          const esGreeks = (symbols.ES?.greeks_count || 0) > 0

          const steps: string[] = []
          steps.push(connected ? '✓ IBKR' : '… IBKR')
          steps.push(hasPrices ? '✓ Prices' : '… Prices')
          steps.push(anyChain ? `✓ Chains${spxChain ? ' (SPX)' : ''}${esChain ? ' (ES)' : ''}` : '… Chains')
          if (anyChain) steps.push((spxGreeks || esGreeks) ? '✓ Greeks' : '… Greeks')

          if (status === 'live' && connected && hasPrices) {
            setHealth(result)
            setError(null)
            setIsRecovering(false)
            setRestartPending(false)
            setRestartNotice(`✓ Restart complete — waiting for frontend…`)
            // Wait until frontend is reachable before refreshing
            const waitForFrontend = async () => {
              for (let i = 0; i < 15; i++) {
                try {
                  await fetch('/', { method: 'HEAD', cache: 'no-store' })
                  setRestartNotice(`✓ Restart complete — refreshing page…`)
                  setTimeout(() => window.location.reload(), 1000)
                  return
                } catch { /* frontend not ready yet */ }
                await new Promise((r) => setTimeout(r, 2000))
              }
              // Fallback: refresh anyway after 30s
              window.location.reload()
            }
            void waitForFrontend()
            return
          }
          const elapsed = (attempts + 1) * 2
          setRestartNotice(`⏳ Warming up (${elapsed}s) — ${steps.join('  ')}`)
        } catch {
          const elapsed = (attempts + 1) * 2
          setRestartNotice(`⏳ Waiting for backend… (${elapsed}s)`)
        }
        attempts++
        await new Promise((r) => setTimeout(r, 2000))
      }
      if (!cancelled) {
        setRestartNotice('✗ Restart timed out — check logs/main.log')
        setRestartPending(false)
      }
    }
    void resumePoll()
    return () => { cancelled = true }
  }, []) // eslint-disable-line react-hooks/exhaustive-deps

  // /ws/health/full (only this page subscribes) is open only while the page is
  // visible; on return it reopens and the snapshot is refetched at once (KIRO-06).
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
        const result = await getHealthFull()
        if (!active) return
        clearRetry()
        hasHealthRef.current = true
        setHealth(result)
        setError(null)
        setIsRecovering(false)
      } catch (err) {
        if (!active) return
        const message = err instanceof Error ? err.message : String(err)
        setError(message)
        setIsRecovering(true)
        scheduleRetry(hasHealthRef.current ? 5_000 : 2_500)
      }
    }

    void load()

    const dispose = wsManager.open('health-full', {
      path: '/ws/health/full',
      onMessage: (message) => {
        if (!active) return
        clearRetry()
        hasHealthRef.current = true
        // Throttle re-renders to 1s — backend pushes up to 4x/sec on price ticks.
        // Store latest in ref, flush to state at most every 1000ms so the DOM
        // doesn't flicker on every sub-second price update.
        _pendingHealth.current = message as HealthFullSnapshot
        if (!_healthThrottleTimer.current) {
          _healthThrottleTimer.current = setTimeout(() => {
            _healthThrottleTimer.current = null
            if (_pendingHealth.current && active) {
              setHealth(_pendingHealth.current)
              _pendingHealth.current = null
            }
          }, 1000)
        }
        setError(null)
        setIsRecovering(false)
      },
    })

    return () => {
      active = false
      clearRetry()
      // A pending 1 s flush belongs to this subscription; drop it with the socket.
      if (_healthThrottleTimer.current) {
        clearTimeout(_healthThrottleTimer.current)
        _healthThrottleTimer.current = null
      }
      _pendingHealth.current = null
      dispose()
    }
  }, [reloadNonce])

  useEffect(() => {
    let active = true

    setFlowSnapshot(null)
    setFlowHistory(null)

    // 10-minute chart: request full history on load
    const historyLimit = 300
    Promise.all([getFlow(flowSymbol), getFlowHistory(flowSymbol, historyLimit)])
      .then(([snapshot, history]) => {
        if (!active) return
        setFlowSnapshot(snapshot)
        setFlowHistory(history)
      })
      .catch((err) => {
        if (!active) return
        setFlowSnapshot({ status: 'failed', reason: String(err) })
        setFlowHistory({ status: 'failed', reason: String(err), data: [] })
      })

    const maxSamples = 300
    let lastChartUpdate = 0
    const CHART_UPDATE_INTERVAL = 30000 // Update chart every 30 seconds
    
    const dispose = wsManager.open(`health-flow-${flowSymbol}`, {
      path: `/ws/flow/${flowSymbol}`,
      onMessage: (message) => {
        if (!active) return
        const next = message as ApiEnvelope<FlowSnapshot>
        setFlowSnapshot(next)
        if (!next.data) return

        // Throttle chart updates to every 2 seconds
        const now = Date.now()
        if (now - lastChartUpdate < CHART_UPDATE_INTERVAL) return
        lastChartUpdate = now

        const nextPoint: FlowPoint = {
          ts: next.timestamp || new Date().toISOString(),
          calls: next.data.call_premium,
          puts: next.data.put_premium,
          net: next.data.net_premium,
        }

        setFlowHistory((current) => {
          const existing = current?.data || []
          const lastPoint = existing[existing.length - 1]
          const merged = lastPoint?.ts === nextPoint.ts
            ? [...existing.slice(0, -1), nextPoint]
            : [...existing, nextPoint]

          return {
            status: 'live',
            timestamp: next.timestamp || current?.timestamp || null,
            data: merged.slice(-maxSamples),
          }
        })
      },
    })

    return () => {
      active = false
      dispose()
    }
  }, [flowSymbol])

  const statusInfo = useMemo(() => {
    if (!health) return { cls: 'offline', label: 'OFFLINE', text: 'No data', ageSec: null as number | null }
    // Age of the health PAYLOAD — how old this page's data is.
    const ageSec = Math.max(0, (now - new Date(health.timestamp).getTime()) / 1000)
    if (!health.data.system.running || health.data.system.shutdown || ageSec > 60) {
      return { cls: 'offline', label: 'OFFLINE', text: formatClock(health.timestamp), ageSec }
    }

    // ── "Feed STALE" must describe the FEED, not this page's refresh age ──────
    // This used to be `if (ageSec > 3) → STALE`, i.e. it labelled the health
    // payload's own age as feed staleness. The payload is regenerated on a poll
    // cycle, so it is routinely 4-5s old on a perfectly healthy feed:
    //
    //     Generated 13:34:03 · 4s ago     →  Feed STALE
    //     IBKR Connected · ● LIVE SYNC       (while ES ticked normally)
    //
    // It therefore flipped STALE→LIVE→STALE on almost every cycle, on the Health
    // page, the Manual page and everywhere else that reused this badge. Nothing
    // was wrong with the data.
    //
    // The real per-symbol answer already exists: health_service builds
    // `prices_meta` from PriceQuote.tick_timestamp — the time the market-data
    // event was observed at the feed edge — and marks a quote stale when it is
    // not a live tick or is older than the configured threshold. Use that.
    const meta = (health.data as { prices_meta?: Record<string, { source?: string; age_sec?: number | null; stale?: boolean }> })?.prices_meta
    if (meta && Object.keys(meta).length > 0) {
      // Only real ticks count. A chain-ATM or cached-bar value is not a feed.
      const ticks = Object.entries(meta)
        .filter(([, m]) => m?.source === 'tick' && m?.age_sec != null)
        .map(([sym, m]) => ({ sym, age: m!.age_sec as number }))

      if (ticks.length === 0) {
        return { cls: 'offline', label: 'NO DATA', text: 'no live ticks from any symbol', ageSec }
      }

      // "Is the feed alive?" is answered by the FRESHEST tick anywhere, not by
      // each symbol independently. The per-symbol `stale` flag uses
      // stale_after_seconds, which defaults to 5 — correct for gating an order
      // price, far too strict for this badge. IWM, VIX and QQQ routinely go
      // longer than 5s between prints, and so does ES on a slow tape, so a
      // per-symbol reading made the badge flap even after the payload-age bug
      // was fixed. FEED_ALIVE_SEC is deliberately generous: this answers
      // "is data flowing", not "may I price an order with this".
      const FEED_ALIVE_SEC = 30
      const freshest = ticks.reduce((a, b) => (a.age <= b.age ? a : b))
      const flowing = ticks.filter(t => t.age <= FEED_ALIVE_SEC)

      if (flowing.length === 0) {
        return {
          cls: 'stale', label: 'STALE',
          text: `last tick ${Math.round(freshest.age)}s ago (${freshest.sym})`,
          ageSec,
        }
      }
      return {
        cls: 'live', label: '',
        text: `${flowing.length}/${ticks.length} symbols ticking · freshest ${freshest.age < 1 ? '<1' : Math.round(freshest.age)}s`,
        ageSec,
      }
    }

    // No provenance in the payload (older backend) — fall back to payload age,
    // but with a threshold above the poll interval so it cannot flap.
    if (ageSec > 30) {
      return { cls: 'stale', label: 'STALE', text: `${formatClock(health.timestamp)} (${Math.round(ageSec)}s ago)`, ageSec }
    }
    return { cls: 'live', label: '', text: `${formatClock(health.timestamp)} · seq ${health.seq}`, ageSec }
  }, [health, now])

  if (!health) {
    return (
      <div className="health-page" style={{ padding: '16px 14px', fontFamily: "'SF Mono', 'Fira Code', 'Consolas', monospace", fontSize: 12 }}>
        <AppPageHeader
          title="System Health"
          subtitle={restartPending ? "System is restarting safely. Live services are coming back online one by one." : "Connecting to live services…"}
        />
        <div className="panel" style={{ maxWidth: 760, margin: '18px auto' }}>
          <div className="ph">
            <span className="pt">{restartPending ? 'System Startup' : 'Connecting'}</span>
          </div>
          <div className="pb" style={{ padding: 24, textAlign: 'center' }}>
            <div style={{ fontSize: 20, color: '#c9a84c', marginBottom: 12 }}>
              <SpinnerDots />
            </div>
            <div style={{ fontSize: 16, fontWeight: 700, color: '#c9a84c', marginBottom: 8 }}>
              {restartPending ? 'Loading live dashboard data' : 'Connecting to health services'}
            </div>
            <div style={{ color: '#94a3b8', marginBottom: 14 }}>
              {error
                ? (restartPending
                    ? 'System restart in progress. Health services are reconnecting automatically.'
                    : 'Unable to connect. Retrying automatically.')
                : (restartPending
                    ? 'Connecting to the core services and warming live feeds.'
                    : 'Fetching live system status…')}
            </div>
            <button
              type="button"
              onClick={() => setReloadNonce((value) => value + 1)}
              style={{
                background: '#1e293b',
                border: '1px solid #334155',
                borderRadius: 8,
                padding: '8px 16px',
                cursor: 'pointer',
                color: '#c9a84c',
                fontSize: 12,
                fontWeight: 700,
                fontFamily: 'inherit',
              }}
            >
              Retry Now
            </button>
          </div>
        </div>
      </div>
    )
  }

  const { system, prices, symbols, instrument, mdm, es_gate, es_2m_closes, greek_streaming, strategy_scanners, candles } = health.data
  const esInfo = symbols.ES || ({} as HealthSymbolInfo)
  const spxInfo = symbols.SPX || ({} as HealthSymbolInfo)
  const primaryInfo = (symbols[flowSymbol] || {}) as HealthSymbolInfo
  // `health.timestamp` is rendered by the subtitle prefix below as a full
  // date + clock. This string used to repeat it as `generated <clock>`, so the
  // header read:
  //     Generated 2026-08-28 13:24:57 · seq … · generated 13:24:57 · 1s ago · …
  // One value, two composition sites, printed twice. The age and the local clock
  // are the parts that add information here, so only they remain.
  const heartbeat = `seq ${health.seq} · ${Math.round(statusInfo.ageSec || 0)}s ago · local ${formatClock(new Date(now).toISOString())}`
  const flowSamples = flowHistory?.data?.length || 0

  // Configured instrument — show its chain status in the feeds bar
  const configuredSym = (instrument?.configured_trade || 'ES').toUpperCase()
  const configuredInfo = symbols[configuredSym] || ({} as HealthSymbolInfo)

  const chainReadyStatus = (info: HealthSymbolInfo, sym: string) => {
    if (info.delta50?.C?.status === 'outside_rth' || info.session_active === false)
      return { cls: 'closed', label: 'Outside RTH' }
    if (info.chain_loaded)
      return { cls: 'ready', label: 'Ready' }
    if (info.greeks_count > 0)
      return { cls: 'loading', label: 'Warming' }
    return { cls: 'loading', label: 'Loading' }
  }

  const esChainReady = chainReadyStatus(esInfo, 'ES')
  const spxChainReady = chainReadyStatus(spxInfo, 'SPX')
  // Configured instrument chain status (shown when not ES or SPX)
  const configuredChainReady = chainReadyStatus(configuredInfo, configuredSym)

  const flowReady = flowSnapshot?.status === 'failed' || flowSnapshot?.status === 'error'
    ? { cls: 'failed', label: 'No data' }
    : flowSamples > 10
      ? { cls: 'ready', label: 'Ready' }
      : flowSamples > 0 || flowSnapshot?.status === 'warming'
        ? { cls: 'loading', label: `Warming (${flowSamples || (flowSnapshot?.data?.sample_count ?? 0)})` }
        : { cls: 'loading', label: 'Loading' }

  const buttonBase: CSSProperties = {
    display: 'flex',
    alignItems: 'center',
    gap: 4,
    padding: '5px 10px',
    borderRadius: 14,
    border: 'none',
    fontSize: 9,
    fontWeight: 600,
    fontFamily: 'inherit',
    letterSpacing: '0.3px',
  }

  const restartEnv = system.environment?.toLowerCase().startsWith('live') ? 'live' : 'paper'

  const handleRestart = async () => {
    setRestartPending(true)
    setRestartNotice('⏳ Stopping services…')
    try {
      await systemRestart()
      setRestartNotice('⏳ Services stopped — waiting for backend…')
      const pollUntilBack = async () => {
        const maxAttempts = 30
        let attempts = 0
        await new Promise((r) => setTimeout(r, 3000))
        setRestartNotice('⏳ Stopping services…')
        while (attempts < maxAttempts) {
          try {
            const result = await getHealthFull()
            const d = result?.data || {}
            const sys = d.system || {}
            const prices = d.prices || {}
            const symbols = d.symbols || {}
            const status = result?.status || (d as any).status || 'unknown'
            const connected = sys.broker_connected === true
            const env = sys.environment || ''
            const dryRun = sys.dry_run

            // Build progress checklist
            const hasPrices = !!(prices.ES || prices.SPX)
            const spxChain = symbols.SPX?.chain_loaded === true
            const esChain = symbols.ES?.chain_loaded === true
            const spxGreeks = (symbols.SPX?.greeks_count || 0) > 0
            const esGreeks = (symbols.ES?.greeks_count || 0) > 0
            const anyChain = spxChain || esChain
            const anyGreeks = spxGreeks || esGreeks

            const elapsed = (attempts + 2) * 2
            const steps = [
              connected ? '✅ IBKR connected' : '⏳ Connecting to IBKR…',
              hasPrices ? '✅ Prices live' : (connected ? '⏳ Loading prices…' : '⬜ Prices'),
              anyChain ? `✅ Chains loaded${spxChain && esChain ? ' (ES + SPX)' : spxChain ? ' (SPX)' : ' (ES)'}` : (hasPrices ? '⏳ Loading chains…' : '⬜ Chains'),
              anyGreeks ? '✅ Greeks streaming' : (anyChain ? '⏳ Warming greeks…' : '⬜ Greeks'),
            ].join('  ·  ')

            if (status === 'live' && connected && hasPrices) {
              setHealth(result)
              setError(null)
              setIsRecovering(false)
              setRestartPending(false)
              const envTag = env.startsWith('live') ? (dryRun ? '🟡 LIVE·DRY' : '🔴 LIVE') : '🔵 PAPER'
              setRestartNotice(`✅ System ready — ${envTag}  ·  ${steps}`)
              const waitForFe = async () => {
                for (let i = 0; i < 15; i++) {
                  try {
                    await fetch('/', { method: 'HEAD', cache: 'no-store' })
                    setRestartNotice(`✅ All systems go — refreshing…`)
                    setTimeout(() => window.location.reload(), 1500)
                    return
                  } catch { /* frontend not ready yet */ }
                  await new Promise((r) => setTimeout(r, 2000))
                }
                window.location.reload()
              }
              void waitForFe()
              return
            }

            setRestartNotice(`⏳ Starting up (${elapsed}s)  ·  ${steps}`)
            attempts++
            await new Promise((r) => setTimeout(r, 2000))
          } catch {
            attempts++
            const elapsed = (attempts + 2) * 2
            if (elapsed <= 10) {
              setRestartNotice(`⏳ Waiting for backend… (${elapsed}s)`)
            } else if (elapsed <= 30) {
              setRestartNotice(`⏳ Backend starting up… (${elapsed}s)`)
            } else {
              setRestartNotice(`⏳ Still loading — this can take up to 60s (${elapsed}s)`)
            }
            await new Promise((r) => setTimeout(r, 2000))
          }
        }
        setRestartNotice('✗ Restart timed out — check logs/main.log')
        setRestartPending(false)
      }
      void pollUntilBack()
    } catch (err) {
      setRestartNotice(`✗ ${err instanceof Error ? err.message : 'Restart failed'}`)
      setRestartPending(false)
    }
  }

  // ── Always show full Health diagnostics (operator's favorite page) ──
  // If no health data yet (first load, no cache), show elegant loading
  if (!health && !error && !restartPending) {
    return (
      <div className="health-page" style={{
        padding: '6px 12px', fontFamily: "'SF Mono', 'Fira Code', 'Consolas', monospace",
        fontSize: 12, display: 'flex', alignItems: 'center', justifyContent: 'center',
        height: '100vh', color: '#475569',
      }}>
        <div style={{ textAlign: 'center' }}>
          <div style={{ fontSize: 24, marginBottom: 12, opacity: 0.5 }}>⚡</div>
          <div style={{ fontSize: 11, letterSpacing: '1px' }}>INITIALIZING SYSTEM HEALTH</div>
          <div style={{ fontSize: 9, color: '#334155', marginTop: 6 }}>Connecting to data feeds...</div>
        </div>
      </div>
    )
  }

  return (
    <div className="health-page" style={{
      padding: '6px 12px',
      fontFamily: "'SF Mono', 'Fira Code', 'Consolas', monospace",
      fontSize: 12,
      marginLeft: 0,
      display: 'flex',
      flexDirection: 'column',
      height: '100vh',
      boxSizing: 'border-box',
      overflow: 'hidden',
    }}>
      {restartNotice ? (
        <div style={{
          position: 'sticky',
          top: isRecovering && error ? 48 : 8,
          zIndex: 10000,
          margin: '0 auto 10px',
          maxWidth: 1400,
          background: restartNotice.startsWith('✓') ? '#0f2518' : restartNotice.startsWith('✗') ? '#2a1220' : '#0c1a2e',
          border: `1px solid ${restartNotice.startsWith('✓') ? '#166534' : restartNotice.startsWith('✗') ? '#7f1d1d' : '#1e3a5f'}`,
          borderRadius: 10,
          padding: '12px 16px',
          color: restartNotice.startsWith('✓') ? '#86efac' : restartNotice.startsWith('✗') ? '#fca5a5' : '#93c5fd',
          fontSize: 12,
          display: 'flex',
          alignItems: 'center',
          gap: 10,
          fontWeight: 500,
          transition: 'all 0.3s ease',
        }}>
          {restartNotice.startsWith('⏳') ? <SpinnerDots /> : null}
          <span>{restartNotice}</span>
        </div>
      ) : null}

      {isRecovering && error ? (
        <div style={{ position: 'sticky', top: 8, zIndex: 10000, margin: '0 auto 10px', maxWidth: 1400, background: '#2a1220', border: '1px solid #7f1d1d', borderRadius: 10, padding: '8px 12px', color: '#fca5a5', fontSize: 11 }}>
          System restart in progress. Showing the last good health snapshot while services recover safely.
        </div>
      ) : null}

      {/* Top-level LIVE MODE banner — only when live + real orders */}
      {restartEnv === 'live' && !system.dry_run ? (
        <div style={{
          position: 'sticky',
          top: restartNotice ? 52 : (isRecovering && error ? 48 : 8),
          zIndex: 9999,
          margin: '0 auto 8px',
          maxWidth: 1400,
          background: 'linear-gradient(135deg, #2a0a0a 0%, #1a0505 100%)',
          border: '1px solid #dc2626',
          borderRadius: 10,
          padding: '8px 16px',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          gap: 10,
        }}>
          <span style={{ width: 8, height: 8, borderRadius: '50%', background: '#ef4444', display: 'inline-block', animation: 'pulse 2s infinite' }}></span>
          <span style={{ color: '#fca5a5', fontSize: 11, fontWeight: 700, letterSpacing: 1 }}>LIVE MODE — REAL ORDERS ACTIVE</span>
          <span style={{ width: 8, height: 8, borderRadius: '50%', background: '#ef4444', display: 'inline-block', animation: 'pulse 2s infinite' }}></span>
        </div>
      ) : null}

      <div style={{ position: 'fixed', top: 8, right: 14, display: 'flex', alignItems: 'center', gap: 8, zIndex: 10001, background: 'linear-gradient(135deg, #0f172a 0%, #1e293b 100%)', padding: '6px 12px', borderRadius: 14, border: '1px solid #334155', boxShadow: '0 4px 20px rgba(0,0,0,0.4)' }}>
        {/* Environment + Status pill */}
        <div style={{
          display: 'flex',
          alignItems: 'center',
          gap: 6,
          padding: '4px 10px',
          borderRadius: 10,
          fontSize: 10,
          fontWeight: 700,
          letterSpacing: 0.8,
          background: restartEnv === 'live'
            ? (system.dry_run ? 'rgba(234,179,8,0.12)' : 'rgba(239,68,68,0.12)')
            : 'rgba(59,130,246,0.12)',
          border: `1px solid ${restartEnv === 'live' ? (system.dry_run ? 'rgba(234,179,8,0.3)' : 'rgba(239,68,68,0.3)') : 'rgba(59,130,246,0.3)'}`,
          color: restartEnv === 'live'
            ? (system.dry_run ? '#fbbf24' : '#f87171')
            : '#60a5fa',
        }}>
          <span style={{
            width: 6, height: 6, borderRadius: '50%',
            background: restartEnv === 'live' ? (system.dry_run ? '#eab308' : '#ef4444') : '#3b82f6',
            boxShadow: `0 0 6px ${restartEnv === 'live' ? (system.dry_run ? '#eab308' : '#ef4444') : '#3b82f6'}`,
            animation: system.running ? 'pulse 2s ease-in-out infinite' : 'none',
          }}></span>
          {restartEnv === 'live'
            ? (system.dry_run ? 'LIVE · DRY RUN' : 'LIVE')
            : 'PAPER'}
          <span style={{ width: 1, height: 12, background: '#334155', margin: '0 2px' }}></span>
          <span style={{
            width: 6, height: 6, borderRadius: '50%',
            background: system.running ? '#22c55e' : '#ef4444',
            boxShadow: system.running ? '0 0 6px #22c55e' : '0 0 6px #ef4444',
            animation: system.running ? 'pulse 2s ease-in-out infinite' : 'none',
          }}></span>
          <span style={{ fontSize: 9, color: '#94a3b8', fontWeight: 500 }}>{system.running ? 'Online' : 'Offline'}</span>
        </div>

        {/* Dry Run status + toggle */}
        {system.dry_run ? (
          <>
            <span style={{
              padding: '4px 10px', borderRadius: 10, fontSize: 10, fontWeight: 700,
              background: 'rgba(234,179,8,0.15)', border: '1px solid rgba(234,179,8,0.4)',
              color: '#fbbf24', letterSpacing: 0.3,
            }}>
              🛡️ DRY RUN ACTIVE
            </span>
            <button
              disabled={restartPending}
              onClick={async () => {
                if (!confirm('⚠️ Switch to LIVE mode?\n\nReal orders will be placed with real money.')) return
                if (!confirm('🔴 CONFIRM AGAIN: You are about to enable REAL order execution.\n\nAre you absolutely sure?')) return
                try {
                  await fetch('/api/system/dry-run?enabled=false', { method: 'POST' })
                  const fresh = await getHealthFull()
                  if (fresh) setHealth(fresh)
                } catch (e) {
                  console.error('Failed to toggle dry_run:', e)
                }
              }}
              style={{
                ...buttonBase, cursor: 'pointer', padding: '4px 10px', borderRadius: 10,
                fontSize: 9, fontWeight: 600,
                background: 'rgba(239,68,68,0.1)', border: '1px solid rgba(239,68,68,0.3)',
                color: '#f87171', opacity: 0.7,
              }}
              title="Disable dry run — real orders will execute"
            >
              🔴 Go Live
            </button>
          </>
        ) : (
          <>
            <span style={{
              padding: '4px 10px', borderRadius: 10, fontSize: 10, fontWeight: 700,
              background: 'rgba(239,68,68,0.18)', border: '1px solid rgba(239,68,68,0.5)',
              color: '#f87171', letterSpacing: 0.3, animation: 'pulse 2s ease-in-out infinite',
            }}>
              🔴 LIVE — REAL ORDERS
            </span>
            <button
              disabled={restartPending}
              onClick={async () => {
                try {
                  await fetch('/api/system/dry-run?enabled=true', { method: 'POST' })
                  const fresh = await getHealthFull()
                  if (fresh) setHealth(fresh)
                } catch (e) {
                  console.error('Failed to toggle dry_run:', e)
                }
              }}
              style={{
                ...buttonBase, cursor: 'pointer', padding: '4px 10px', borderRadius: 10,
                fontSize: 10, fontWeight: 700,
                background: 'linear-gradient(135deg, rgba(234,179,8,0.2) 0%, rgba(234,179,8,0.3) 100%)',
                border: '1px solid rgba(234,179,8,0.5)',
                color: '#fbbf24',
              }}
              title="Enable dry run — stop real orders immediately"
            >
              🛡️ Enable Dry Run
            </button>
          </>
        )}

        {/* Restart + Shutdown icons */}
        <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
          <button
            disabled={restartPending}
            onClick={handleRestart}
            title={restartPending ? 'Restarting…' : 'Restart System'}
            style={{
              ...buttonBase,
              cursor: restartPending ? 'progress' : 'pointer',
              width: 28, height: 28,
              padding: 0,
              borderRadius: 8,
              justifyContent: 'center',
              background: restartPending
                ? 'linear-gradient(135deg, rgba(234,179,8,0.15) 0%, rgba(202,138,4,0.2) 100%)'
                : 'linear-gradient(135deg, rgba(59,130,246,0.15) 0%, rgba(37,99,235,0.2) 100%)',
              border: restartPending
                ? '1px solid rgba(234,179,8,0.4)'
                : '1px solid rgba(59,130,246,0.4)',
              color: restartPending ? '#fbbf24' : '#60a5fa',
            }}
          >
            {restartPending
              ? <span style={{ fontSize: 12 }}>⏳</span>
              : <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.5" strokeLinecap="round" strokeLinejoin="round">
                  <polyline points="23 4 23 10 17 10" />
                  <polyline points="1 20 1 14 7 14" />
                  <path d="M3.51 9a9 9 0 0 1 14.85-3.36L23 10M1 14l4.64 4.36A9 9 0 0 0 20.49 15" />
                </svg>
            }
          </button>
          <button
            onClick={async () => {
              if (!confirm('⚠️ Shutdown the system?\n\nAll services will stop.')) return
              try { await fetch('/api/system/stop', { method: 'POST' }) } catch { /* server going down */ }
            }}
            title="Shutdown System"
            style={{
              ...buttonBase,
              cursor: 'pointer',
              width: 28, height: 28,
              padding: 0,
              borderRadius: 8,
              justifyContent: 'center',
              background: 'rgba(239,68,68,0.08)',
              border: '1px solid rgba(239,68,68,0.3)',
              color: '#f87171',
            }}
          >
            <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.5" strokeLinecap="round" strokeLinejoin="round">
              <path d="M18.36 6.64a9 9 0 1 1-12.73 0" />
              <line x1="12" y1="2" x2="12" y2="12" />
            </svg>
          </button>
        </div>

        {/* ── User strip — display name + sign out ─────────────── */}
        {(() => {
          let name = ''
          try {
            const stored = localStorage.getItem('intellect_auth_user') ?? ''
            const token  = localStorage.getItem('intellect_auth_token') ?? ''
            name = stored || (token ? (JSON.parse(atob(token)).sub ?? '') : '')
          } catch { /* ignore */ }
          if (!name) return null
          return (
            <>
              <div style={{ width: 1, height: 18, background: '#334155', flexShrink: 0, marginLeft: 4 }} />
              <div style={{
                width: 22, height: 22, borderRadius: '50%', flexShrink: 0,
                background: 'linear-gradient(135deg, rgba(201,168,76,0.25), rgba(201,168,76,0.08))',
                border: '1px solid rgba(201,168,76,0.5)',
                display: 'flex', alignItems: 'center', justifyContent: 'center',
                fontSize: 9, fontWeight: 900, color: '#e2c87a',
              }}>
                {name[0]?.toUpperCase()}
              </div>
              <span style={{
                fontSize: 10, fontWeight: 700, color: '#cbd5e1',
                letterSpacing: '0.2px', lineHeight: 1,
                maxWidth: 110, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap',
              }}>
                {name}
              </span>
              <button
                type="button"
                title="Sign out"
                onClick={() => {
                  try {
                    ['intellect_auth_token','intellect_auth_user','intellect_auth_env','intellect_auth_expiry']
                      .forEach(k => localStorage.removeItem(k))
                  } catch { /* ignore */ }
                  window.history.replaceState(null, '', '/login')
                  window.location.reload()
                }}
                style={{
                  display: 'flex', alignItems: 'center', justifyContent: 'center',
                  width: 26, height: 26, borderRadius: 6, cursor: 'pointer', flexShrink: 0,
                  background: 'rgba(201,168,76,0.12)',
                  border: '1px solid rgba(201,168,76,0.4)',
                  color: '#c9a84c', transition: 'all 0.15s ease',
                  animation: 'signout-pulse 3s ease-in-out infinite',
                }}
                onMouseEnter={e => {
                  e.currentTarget.style.color = '#f87171'
                  e.currentTarget.style.borderColor = 'rgba(248,113,113,0.35)'
                  e.currentTarget.style.background = 'rgba(248,113,113,0.08)'
                  e.currentTarget.style.animation = 'none'
                }}
                onMouseLeave={e => {
                  e.currentTarget.style.color = '#c9a84c'
                  e.currentTarget.style.borderColor = 'rgba(201,168,76,0.4)'
                  e.currentTarget.style.background = 'rgba(201,168,76,0.12)'
                  e.currentTarget.style.animation = 'signout-pulse 3s ease-in-out infinite'
                }}
              >
                <svg width={11} height={11} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={2.2}>
                  <path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4"/>
                  <polyline points="16 17 21 12 16 7"/>
                  <line x1="21" y1="12" x2="9" y2="12"/>
                </svg>
              </button>
            </>
          )
        })()}
      </div>

      <AppPageHeader
        title="System Health"
        environment={envLabel(system.environment)}
        subtitle={`Generated ${formatDate(health.timestamp)} ${formatClock(health.timestamp)} · ${heartbeat}`}
      >
        <PageHeaderChip tone={system.running && !system.shutdown ? 'live' : 'offline'}>
          {system.running && !system.shutdown ? 'Runtime Running' : 'Runtime Stopped'}
        </PageHeaderChip>
        <PageHeaderChip tone={system.broker_connected ? 'live' : (health?.data?.prices?.ES || health?.data?.prices?.SPX) ? 'live' : 'offline'}>
          {system.broker_connected ? 'IBKR Connected' : (health?.data?.prices?.ES || health?.data?.prices?.SPX) ? 'DXFeed Live' : 'No Broker'}
        </PageHeaderChip>
        <PageHeaderChip tone={statusInfo.cls === 'live' ? 'live' : statusInfo.cls === 'stale' ? 'warn' : 'offline'}>
          Feed {statusInfo.cls === 'live' ? 'LIVE' : statusInfo.cls.toUpperCase()}
        </PageHeaderChip>
        <RuntimeStatusBadge health={health} />
        <BuildTag />
      </AppPageHeader>

      <div className="readiness-strip" style={{ marginBottom: 4, marginTop: 2 }}>
        <span className="label">FEEDS:</span>
        <span className="r-item">Price: <span className={`r-val ${prices.ES != null || prices.SPX != null ? 'ready' : 'loading'}`}>{prices.ES != null || prices.SPX != null ? 'Ready' : 'Loading'}</span></span>
        <span className="r-item">ES Chain: <span className={`r-val ${esChainReady.cls}`}>{esChainReady.label}</span></span>
        <span className="r-item">SPX Chain: <span className={`r-val ${spxChainReady.cls}`}>{spxChainReady.label}</span></span>
        {configuredSym !== 'ES' && configuredSym !== 'SPX' && (
          <span className="r-item">{configuredSym} Chain: <span className={`r-val ${configuredChainReady.cls}`}>{configuredChainReady.label}</span></span>
        )}
        <span className="r-item">0DTE Flow: <span className={`r-val ${flowReady.cls}`}>{flowReady.label}</span></span>
        <OptionBarsReadinessBadge />
      </div>

      {/* ── MAIN LAYOUT: 3-row viewport-filling grid ── */}
      <div style={{
        flex: 1,
        display: 'grid',
        gridTemplateRows: 'minmax(auto, 42%) 1fr auto auto',
        gap: 6,
        minHeight: 0,
        overflow: 'hidden',
      }}>

        {/* ROW 1 — Status strip: Prices | MDM | System | Instrument (compact) */}
        <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr 1fr 1.7fr', gap: 8, alignItems: 'stretch', minHeight: 0, overflow: 'hidden' }}>
          <PricesPanel
            prices={prices}
            symbols={symbols}
            pricesMeta={(health.data as { prices_meta?: Record<string, { source?: string; age_sec?: number | null; stale?: boolean }> })?.prices_meta}
          />
          <MDMPanel mdm={mdm} greekStreaming={greek_streaming} priceCount={Object.keys(prices).filter(k => prices[k] != null && prices[k]! > 0).length} marketDataMetrics={health.market_data_metrics} brokerRouting={health.broker_routing} />
          <SystemPanel system={system} esGate={es_gate} greekStreaming={greek_streaming} scannersCount={strategy_scanners.length} processMetrics={health.process_metrics} brokerMetrics={health.broker_metrics} />
          <InstrumentPanel prices={prices} es2mCloses={es_2m_closes} es2mTimestamps={health.data.es_2m_timestamps} scanners={strategy_scanners} primaryTrade={instrument.primary_trade} configuredTrade={instrument.configured_trade} />
        </div>

        {/* ROW 2 — Main content: Chain (left) | Candles (right, scrollable) */}
        <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 8, minHeight: 0, overflow: 'hidden' }}>

          {/* Left: Options Chain — stretches to fill row height */}
          <div style={{ display: 'flex', flexDirection: 'column', minHeight: 0, overflow: 'hidden' }}>
            <ChainPanel symbol={configuredSym} info={configuredInfo} />
          </div>

          {/* Right: Candles — scrollable, 3-col grid, all 6 symbols visible */}
          <div style={{ display: 'flex', flexDirection: 'column', minHeight: 0, overflow: 'hidden' }}>
            <CandlesPanel candles={candles} />
          </div>
        </div>

        {/* ROW 3 — Flow panel: full width, compact */}
        <FlowPanel symbol={(flowSymbol === 'SPX' ? 'SPX' : 'ES') as 'ES' | 'SPX'} atm={primaryInfo?.atm_band?.atm} snapshot={flowSnapshot} history={flowHistory} nowMs={now} />

        {/* ROW 4 — Pipeline health strip */}
        <PipelineHealthPanel health={health} />
      </div>
    </div>
  )
}

export default HealthPage