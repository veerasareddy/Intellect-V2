/**
 * QuickChart — split 1m sparkline (top) + 5m candlestick (bottom)
 * Real-time via /ws/bars WebSocket, falls back to REST polling on disconnect.
 * The currently-forming candle updates tick-by-tick via live_candle_5m.
 */
import { memo, useEffect, useRef, useState, useCallback, useMemo } from 'react'
import { getBars1m, getBars5m, getMoxyData } from '../../services/api'
import type { OhlcBar, MoxyBar } from '../../services/api'
import { moxyHistColorFromLabel } from '../../utils/moxyColors'
import { wsUrl } from '../../config'

interface QuickChartProps {
  symbol: string
  currentPrice: number | null
}

// OhlcBar extended with optional live flag for the forming candle
interface LiveOhlcBar extends OhlcBar {
  live?: boolean
}

const MONO = "'SF Mono', 'Fira Code', 'Consolas', monospace"

function fmt(v: number | null | undefined): string {
  if (v == null) return '—'
  return v.toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 })
}

function fmtTime(value?: string | null): string {
  if (!value) return ''
  const d = new Date(value)
  if (Number.isNaN(d.getTime())) return ''
  return `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`
}

/* ─────────────────────────────────────────────────────────────────
   TOP: 1-min area sparkline
   livePrice: current tick price — appended as a synthetic "now" point
   so the chart always reflects the latest price between bar completions.
───────────────────────────────────────────────────────────────── */
function Sparkline1m({ data, timestamps, livePrice }: { data: number[]; timestamps: string[]; livePrice: number | null }) {
  const [hIdx, setHIdx] = useState<number | null>(null)
  // Unique gradient ID to prevent SVG conflicts across multiple chart instances
  const gradientId = useRef(`qc-sp-${Math.random().toString(36).slice(2, 8)}`).current

  // Merge live price as a synthetic last point if it differs from the last bar close
  const displayData = (() => {
    if (livePrice == null || data.length === 0) return data
    const last = data[data.length - 1]
    // Use a relative threshold (0.005% of price) so SPX at 5400 needs a 0.27pt
    // move before appending, while ES at 5400 needs the same. This prevents
    // a jagged right edge from micro-ticks while still showing meaningful moves.
    const threshold = Math.max(0.05, last * 0.00005)
    if (Math.abs(livePrice - last) < threshold) return data
    return [...data, livePrice]
  })()
  const displayTimestamps = (() => {
    if (displayData.length > data.length) {
      return [...timestamps, new Date().toISOString()]
    }
    return timestamps
  })()

  if (displayData.length < 2) return (
    <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'center', height: '100%', color: '#334155', fontSize: 9 }}>
      {displayData.length === 0 ? 'collecting 1m bars…' : ''}
    </div>
  )

  // ── Downsample to max ~120 points for smooth Robinhood-style rendering ──
  // Uses LTTB (Largest-Triangle-Three-Buckets) to preserve visual shape
  const MAX_POINTS = 120
  const { sampledData, sampledTimestamps, sampledIndices } = (() => {
    if (displayData.length <= MAX_POINTS) {
      return { sampledData: displayData, sampledTimestamps: displayTimestamps, sampledIndices: displayData.map((_, i) => i) }
    }
    const n = displayData.length
    const bucketSize = (n - 2) / (MAX_POINTS - 2)
    const sampled: number[] = [displayData[0]]
    const sampledTs: string[] = [displayTimestamps[0]]
    const indices: number[] = [0]

    let prevIdx = 0
    for (let i = 1; i < MAX_POINTS - 1; i++) {
      const bucketStart = Math.floor((i - 1) * bucketSize) + 1
      const bucketEnd = Math.min(Math.floor(i * bucketSize) + 1, n - 1)
      // Average of next bucket for triangle area calculation
      const nextStart = Math.floor(i * bucketSize) + 1
      const nextEnd = Math.min(Math.floor((i + 1) * bucketSize) + 1, n - 1)
      let avgX = 0, avgY = 0, count = 0
      for (let j = nextStart; j < nextEnd; j++) {
        avgX += j; avgY += displayData[j]; count++
      }
      if (count > 0) { avgX /= count; avgY /= count }
      else { avgX = nextStart; avgY = displayData[nextStart] ?? 0 }

      // Find point in current bucket with largest triangle area
      let maxArea = -1, bestIdx = bucketStart
      const prevX = prevIdx, prevY = displayData[prevIdx]
      for (let j = bucketStart; j < bucketEnd; j++) {
        const area = Math.abs((prevX - avgX) * (displayData[j] - prevY) - (prevX - j) * (avgY - prevY))
        if (area > maxArea) { maxArea = area; bestIdx = j }
      }
      sampled.push(displayData[bestIdx])
      sampledTs.push(displayTimestamps[bestIdx] ?? '')
      indices.push(bestIdx)
      prevIdx = bestIdx
    }
    // Always include last point
    sampled.push(displayData[n - 1])
    sampledTs.push(displayTimestamps[n - 1] ?? '')
    indices.push(n - 1)
    return { sampledData: sampled, sampledTimestamps: sampledTs, sampledIndices: indices }
  })()

  const W = 400; const H = 100
  const padX = 4; const padY = 4
  const min = Math.min(...sampledData); const max = Math.max(...sampledData)
  const range = max - min || 1

  const pts = sampledData.map((v, i) => [
    padX + (i / Math.max(sampledData.length - 1, 1)) * (W - padX * 2),
    H - padY - ((v - min) / range) * (H - padY * 2),
  ] as [number, number])

  const polyline = pts.map(([x, y]) => `${x.toFixed(1)},${y.toFixed(1)}`).join(' ')
  const fill = `${padX},${H - padY} ${polyline} ${W - padX},${H - padY}`
  const up = sampledData[sampledData.length - 1] >= sampledData[0]
  const color = up ? '#22c55e' : '#ef4444'
  // Live dot always shows at the rightmost point — Robinhood signature element
  const hasLiveDot = displayData.length > data.length

  const ti = hIdx == null ? null : Math.max(0, Math.min(sampledData.length - 1, hIdx))
  const tx = ti == null ? null : pts[ti][0]
  const ty = ti == null ? null : pts[ti][1]
  const hChg = ti == null ? null : sampledData[ti] - sampledData[0]
  const hPct = ti == null || sampledData[0] === 0 ? null : (hChg! / sampledData[0]) * 100

  return (
    <div
      style={{ position: 'relative', width: '100%', height: '100%' }}
      onMouseLeave={() => setHIdx(null)}
      onMouseMove={(e) => {
        const r = e.currentTarget.getBoundingClientRect()
        setHIdx(Math.max(0, Math.min(sampledData.length - 1,
          Math.round(((e.clientX - r.left - padX) / Math.max(r.width - padX * 2, 1)) * (sampledData.length - 1))
        )))
      }}
    >
      <svg viewBox={`0 0 ${W} ${H}`} style={{ width: '100%', height: '100%' }} preserveAspectRatio="none">
        <defs>
          <linearGradient id={gradientId} x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stopColor={up ? 'rgba(34,197,94,0.28)' : 'rgba(239,68,68,0.28)'} />
            <stop offset="100%" stopColor="rgba(0,0,0,0)" />
          </linearGradient>
          <radialGradient id={`${gradientId}-pulse`} cx="50%" cy="50%" r="50%">
            <stop offset="0%" stopColor={color} stopOpacity="0.6" />
            <stop offset="100%" stopColor={color} stopOpacity="0" />
          </radialGradient>
        </defs>
        {/* subtle grid */}
        {[0.25, 0.5, 0.75].map((p, i) => (
          <line key={i} x1={padX} y1={padY + (1 - p) * (H - padY * 2)} x2={W - padX} y2={padY + (1 - p) * (H - padY * 2)}
            stroke="#0f1a2e" strokeWidth="0.5" />
        ))}
        {/* Area gradient fill — Robinhood style */}
        <polygon points={fill} fill={`url(#${gradientId})`} />
        {/* Smooth line */}
        <polyline points={polyline} fill="none" stroke={color} strokeWidth="1.8" strokeLinejoin="round" strokeLinecap="round" />
        {/* Live dot at end — pulse ring when showing real-time tick (Robinhood signature) */}
        {(() => {
          const [lx, ly] = pts[pts.length - 1]
          return (
            <>
              <circle cx={lx} cy={ly} r="6" fill={`url(#${gradientId}-pulse)`} opacity="0.7" />
              <circle cx={lx} cy={ly} r="2.5" fill={color} opacity="0.95" />
            </>
          )
        })()}
      </svg>

      {ti != null && tx != null && ty != null && (
        <>
          <div style={{ position: 'absolute', top: 0, bottom: 0, left: `${(tx / W) * 100}%`, width: 1, background: '#334155', pointerEvents: 'none' }} />
          <div style={{
            position: 'absolute', left: `${(tx / W) * 100}%`, top: `${(ty / H) * 100}%`,
            width: 7, height: 7, borderRadius: '50%', background: '#fff', border: `2px solid ${color}`,
            transform: 'translate(-50%,-50%)', pointerEvents: 'none',
          }} />
          <div style={{
            position: 'absolute', top: 4,
            ...(ti > sampledData.length * 0.6 ? { left: 4 } : { right: 4 }),
            background: 'rgba(10,15,24,0.95)', border: `1px solid ${color}44`,
            borderRadius: 4, padding: '3px 7px', pointerEvents: 'none', whiteSpace: 'nowrap', zIndex: 10,
          }}>
            <div style={{ fontSize: 7, color: '#c9a84c', fontWeight: 600 }}>
              {fmtTime(sampledTimestamps[ti])}
              {ti === sampledData.length - 1 && hasLiveDot && (
                <span style={{ color: '#22c55e', marginLeft: 4 }}>● live</span>
              )}
            </div>
            <div style={{ fontSize: 11, color: '#f8fafc', fontWeight: 700, fontFamily: MONO }}>{fmt(sampledData[ti])}</div>
            {hChg != null && hPct != null && (
              <div style={{ fontSize: 8, color: hChg === 0 ? '#64748b' : hChg > 0 ? '#22c55e' : '#ef4444' }}>
                {hChg >= 0 ? '+' : ''}{hChg.toFixed(2)} ({hPct >= 0 ? '+' : ''}{hPct.toFixed(2)}%)
              </div>
            )}
          </div>
        </>
      )}
    </div>
  )
}

/* ─────────────────────────────────────────────────────────────────
   BOTTOM: 5-min OHLC candlestick — IBKR style
   liveCandle: the currently-forming bar, updated tick-by-tick.
   It is appended as the last candle with a distinct "live" style
   (dashed outline, pulsing dot on the close wick tip).
───────────────────────────────────────────────────────────────── */
function CandleChart5m({ candles, tf, liveCandle }: { candles: OhlcBar[]; tf?: string; liveCandle?: LiveOhlcBar | null }) {
  const [hIdx, setHIdx] = useState<number | null>(null)
  const [showEMA, setShowEMA] = useState(false)
  const [showEMA100, setShowEMA100] = useState(false)
  const [showVWAP, setShowVWAP] = useState(false)
  const [showHA, setShowHA] = useState(() => {
    try { return localStorage.getItem('intellect_ha_mode') === '1' } catch { return false }
  })

  // Merge live candle: if its timestamp matches the last completed candle, replace it;
  // otherwise append as a new forming candle.
  const displayCandles: LiveOhlcBar[] = (() => {
    if (!liveCandle) return candles
    if (candles.length === 0) return [liveCandle]
    const last = candles[candles.length - 1]
    // Compare bar slot: same minute-aligned slot → update in place
    const lastSlot = new Date(last.t).getTime()
    const liveSlot = new Date(liveCandle.t).getTime()
    if (liveSlot === lastSlot) {
      // Merge: keep completed bar's open, extend high/low, update close
      const merged: LiveOhlcBar = {
        t: last.t,
        o: last.o,
        h: Math.max(last.h, liveCandle.h),
        l: Math.min(last.l, liveCandle.l),
        c: liveCandle.c,
        live: true,
      }
      return [...candles.slice(0, -1), merged]
    }
    // New bar slot — append as forming candle
    return [...candles, liveCandle]
  })()

  // Persist HA preference (must be before any conditional return — React hooks rule)
  useEffect(() => {
    try { localStorage.setItem('intellect_ha_mode', showHA ? '1' : '0') } catch {}
  }, [showHA])

  if (displayCandles.length < 2) return (
    <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'center', height: '100%', color: '#334155', fontSize: 9 }}>
      {displayCandles.length === 0 ? `collecting ${tf || '5m'} candles…` : ''}
    </div>
  )

  // ── Heikin Ashi conversion (optional) ──────────────────────────────────
  // Calculate HA on ALL available bars for proper warm-up, then slice
  // to display only the most recent portion (avoids inaccurate early candles).
  const DISPLAY_BARS = 80
  const renderCandles: LiveOhlcBar[] = (() => {
    if (!showHA) {
      // Regular candles: show last DISPLAY_BARS
      return displayCandles.length > DISPLAY_BARS
        ? displayCandles.slice(-DISPLAY_BARS)
        : displayCandles
    }
    // HA: compute on full history, then take last DISPLAY_BARS
    const ha: LiveOhlcBar[] = []
    for (let i = 0; i < displayCandles.length; i++) {
      const c = displayCandles[i]
      const prevHA = i > 0 ? ha[i - 1] : null
      const haClose = (c.o + c.h + c.l + c.c) / 4
      const haOpen = prevHA ? (prevHA.o + prevHA.c) / 2 : (c.o + c.c) / 2
      const haHigh = Math.max(c.h, haOpen, haClose)
      const haLow = Math.min(c.l, haOpen, haClose)
      ha.push({ t: c.t, o: haOpen, h: haHigh, l: haLow, c: haClose, live: (c as LiveOhlcBar).live })
    }
    return ha.length > DISPLAY_BARS ? ha.slice(-DISPLAY_BARS) : ha
  })()

  const W = 400; const H = 120
  const PAD_T = 22; const PAD_B = 16; const PAD_L = 2; const PAD_R = 2
  const chartW = W - PAD_L - PAD_R
  const chartH = H - PAD_T - PAD_B
  const n = renderCandles.length

  const allH = renderCandles.map(c => c.h); const allL = renderCandles.map(c => c.l)
  const priceMin = Math.min(...allL); const priceMax = Math.max(...allH)
  const priceRange = priceMax - priceMin || 1

  const slotW = chartW / n
  const bodyW = Math.max(2, Math.min(slotW * 0.72, 10))

  const toY = (p: number) => PAD_T + chartH - ((p - priceMin) / priceRange) * chartH
  const toX = (i: number) => PAD_L + (i + 0.5) * slotW

  const labelCount = Math.min(5, n)
  const labelStep = Math.max(1, Math.floor(n / labelCount))
  const timeLabels = Array.from({ length: Math.ceil(n / labelStep) }, (_, k) => k * labelStep)
    .filter(i => i < n)

  const gridPrices = [0.2, 0.5, 0.8].map(p => priceMin + p * priceRange)

  const ti = hIdx == null ? null : Math.max(0, Math.min(n - 1, hIdx))
  const hc = ti == null ? null : renderCandles[ti]

  // ── 21 EMA (optional overlay — slope-colored) ───────────────────────
  const EMA_PERIOD = 21
  const emaValues: (number | null)[] = (() => {
    // Compute on FULL displayCandles for accuracy, then take last N for display
    const src = displayCandles
    const srcLen = src.length
    if (srcLen < EMA_PERIOD) return new Array(n).fill(null)
    const k = 2 / (EMA_PERIOD + 1)
    const fullResult: (number | null)[] = new Array(srcLen).fill(null)
    let ema = src.slice(0, EMA_PERIOD).reduce((a, c) => a + c.c, 0) / EMA_PERIOD
    fullResult[EMA_PERIOD - 1] = ema
    for (let i = EMA_PERIOD; i < srcLen; i++) {
      ema = src[i].c * k + ema * (1 - k)
      fullResult[i] = ema
    }
    // Slice to match renderCandles (last DISPLAY_BARS)
    return fullResult.slice(-n)
  })()
  const validEmaValues = emaValues.filter((v): v is number => v !== null)
  const emaSlope = validEmaValues.length >= 2
    ? validEmaValues[validEmaValues.length - 1] - validEmaValues[validEmaValues.length - 2]
    : 0
  const emaColor = emaSlope >= 0 ? '#38bdf8' : '#fb7185'
  const emaPoints = emaValues
    .map((v, i) => v != null ? `${toX(i).toFixed(1)},${toY(v).toFixed(1)}` : null)
    .filter((p): p is string => p !== null)
    .join(' ')

  // ── 100 EMA (optional overlay — purple, thick) ───────────────────────
  const EMA100_PERIOD = 100
  const ema100Values: (number | null)[] = (() => {
    // Compute on FULL displayCandles for accuracy, then take last N for display
    const src = displayCandles
    const srcLen = src.length
    if (srcLen < 20) return new Array(n).fill(null)
    const seedLen = Math.min(EMA100_PERIOD, srcLen)
    const k = 2 / (EMA100_PERIOD + 1)
    const fullResult: (number | null)[] = new Array(srcLen).fill(null)
    let ema = src.slice(0, seedLen).reduce((a, c) => a + c.c, 0) / seedLen
    fullResult[seedLen - 1] = ema
    for (let i = seedLen; i < srcLen; i++) {
      ema = src[i].c * k + ema * (1 - k)
      fullResult[i] = ema
    }
    // Slice to match renderCandles (last DISPLAY_BARS)
    return fullResult.slice(-n)
  })()
  const ema100Points = ema100Values
    .map((v, i) => v != null ? `${toX(i).toFixed(1)},${toY(v).toFixed(1)}` : null)
    .filter((p): p is string => p !== null)
    .join(' ')

  // ── VWAP (volume-weighted average price, using bar range as volume proxy) ──
  const vwapValues: (number | null)[] = (() => {
    if (n < 2) return new Array(n).fill(null)
    let cumTPV = 0
    let cumV = 0
    return renderCandles.map(c => {
      const tp = (c.h + c.l + c.c) / 3
      const vol = Math.max(c.h - c.l, 0.01)
      cumTPV += tp * vol
      cumV += vol
      return cumV > 0 ? cumTPV / cumV : null
    })
  })()
  const vwapPoints = vwapValues
    .map((v, i) => v != null ? `${toX(i).toFixed(1)},${toY(v).toFixed(1)}` : null)
    .filter((p): p is string => p !== null)
    .join(' ')

  return (
    <div
      style={{ position: 'relative', width: '100%', height: '100%' }}
      onMouseLeave={() => setHIdx(null)}
      onMouseMove={(e) => {
        const r = e.currentTarget.getBoundingClientRect()
        setHIdx(Math.max(0, Math.min(n - 1,
          Math.floor(((e.clientX - r.left - PAD_L) / Math.max(r.width - PAD_L - PAD_R, 1)) * n)
        )))
      }}
    >
      {/* EMA toggle badge */}
      <div
        onClick={() => setShowEMA(v => !v)}
        title={showEMA ? 'Hide 21 EMA' : 'Show 21 EMA'}
        style={{
          position: 'absolute', top: 4, right: 6, zIndex: 10,
          fontSize: 9, fontFamily: MONO, fontWeight: 700,
          color: showEMA ? '#fff' : '#4a6080',
          border: `1px solid ${showEMA ? emaColor : '#1e3450'}`,
          borderRadius: 4, padding: '2px 6px',
          cursor: 'pointer', userSelect: 'none',
          background: showEMA ? `${emaColor}22` : 'rgba(10,20,35,0.8)',
          transition: 'all 0.15s',
        }}
      >
        21
      </div>
      {/* EMA100 toggle badge */}
      <div
        onClick={() => setShowEMA100(v => !v)}
        title={showEMA100 ? 'Hide 100 EMA' : 'Show 100 EMA'}
        style={{
          position: 'absolute', top: 4, right: 34, zIndex: 10,
          fontSize: 9, fontFamily: MONO, fontWeight: 700,
          color: showEMA100 ? '#fff' : '#4a6080',
          border: `1px solid ${showEMA100 ? '#a78bfa' : '#1e3450'}`,
          borderRadius: 4, padding: '2px 6px',
          cursor: 'pointer', userSelect: 'none',
          background: showEMA100 ? 'rgba(167,139,250,0.2)' : 'rgba(10,20,35,0.8)',
          transition: 'all 0.15s',
        }}
      >
        100
      </div>
      {/* VWAP toggle badge */}
      <div
        onClick={() => setShowVWAP(v => !v)}
        title={showVWAP ? 'Hide VWAP' : 'Show VWAP'}
        style={{
          position: 'absolute', top: 4, right: 68, zIndex: 10,
          fontSize: 9, fontFamily: MONO, fontWeight: 700,
          color: showVWAP ? '#fbbf24' : '#4a6080',
          border: `1px solid ${showVWAP ? '#fbbf24' : '#1e3450'}`,
          borderRadius: 4, padding: '2px 6px',
          cursor: 'pointer', userSelect: 'none',
          background: showVWAP ? 'rgba(251,191,36,0.15)' : 'rgba(10,20,35,0.8)',
          transition: 'all 0.15s',
        }}
      >
        VW
      </div>
      {/* Heikin Ashi toggle */}
      <div
        onClick={() => setShowHA(v => !v)}
        title={showHA ? 'Switch to normal candles' : 'Switch to Heikin Ashi'}
        style={{
          position: 'absolute', top: 4, right: 100, zIndex: 10,
          fontSize: 9, fontFamily: MONO, fontWeight: 700,
          color: showHA ? '#34d399' : '#4a6080',
          border: `1px solid ${showHA ? '#34d399' : '#1e3450'}`,
          borderRadius: 4, padding: '2px 6px',
          cursor: 'pointer', userSelect: 'none',
          background: showHA ? 'rgba(52,211,153,0.15)' : 'rgba(10,20,35,0.8)',
          transition: 'all 0.15s',
        }}
      >
        HA
      </div>
      <svg viewBox={`0 0 ${W} ${H}`} style={{ width: '100%', height: '100%' }} preserveAspectRatio="none">
        <defs>
        </defs>

        {/* Grid */}
        {gridPrices.map((p, i) => (
          <line key={i} x1={PAD_L} y1={toY(p)} x2={W - PAD_R} y2={toY(p)}
            stroke="#0f1a2e" strokeWidth="0.6" strokeDasharray="3,4" />
        ))}

        {/* Hover column */}
        {ti != null && (
          <rect x={toX(ti) - slotW / 2} y={PAD_T} width={slotW} height={chartH}
            fill="rgba(255,255,255,0.035)" />
        )}

        {/* Candles */}
        {renderCandles.map((c, i) => {
          const isLive = !!(c as LiveOhlcBar).live
          const up = c.c >= c.o
          // Live candle is same color family as closed — no special amber/orange tint
          const bullColor = '#22c55e'
          const bearColor = '#ef4444'
          const color = up ? bullColor : bearColor
          const cx = toX(i)
          const bodyTop = toY(Math.max(c.o, c.c))
          const bodyBot = toY(Math.min(c.o, c.c))
          const bodyH = Math.max(1.5, bodyBot - bodyTop)
          const isHovered = ti === i
          const closeY = toY(c.c)

          return (
            <g key={i}>
              {/* Wick — high */}
              <line x1={cx} y1={toY(c.h)} x2={cx} y2={bodyTop}
                stroke={color} strokeWidth={isHovered ? 1.5 : 1} />
              {/* Wick — low */}
              <line x1={cx} y1={bodyBot} x2={cx} y2={toY(c.l)}
                stroke={color} strokeWidth={isHovered ? 1.5 : 1} />
              {/* Body — identical rendering for live and closed */}
              <rect
                x={cx - bodyW / 2} y={bodyTop}
                width={bodyW} height={bodyH}
                fill={color}
                opacity={isHovered ? 1 : 0.88}
                rx="0.5"
              />
              {/* Live candle: single 1px dot at close tip — barely visible, no distraction */}
              {isLive && (
                <circle cx={cx} cy={closeY} r="1.5" fill={color} opacity="0.7" />
              )}
            </g>
          )
        })}

        {/* 21 EMA overlay — slope-colored, toggleable */}
        {showEMA && emaPoints.length > 0 && (
          <polyline
            points={emaPoints}
            fill="none"
            stroke={emaColor}
            strokeWidth="1.2"
            strokeLinejoin="round"
            strokeLinecap="round"
            opacity="0.82"
          />
        )}

        {/* VWAP overlay — gold/yellow, toggleable */}
        {showVWAP && vwapPoints.length > 0 && (
          <polyline
            points={vwapPoints}
            fill="none"
            stroke="#fbbf24"
            strokeWidth="1.2"
            strokeLinejoin="round"
            strokeLinecap="round"
            opacity="0.82"
          />
        )}

        {/* 100 EMA overlay — purple, toggleable */}
        {showEMA100 && ema100Points.length > 0 && (
          <polyline
            points={ema100Points}
            fill="none"
            stroke="#a78bfa"
            strokeWidth="2"
            strokeLinejoin="round"
            strokeLinecap="round"
            opacity="0.85"
          />
        )}

        {/* Time axis */}
        {timeLabels.map(i => (
          <text key={i} x={toX(i)} y={H - 3}
            textAnchor="middle" fontSize="7.5" fill="#334155" fontFamily={MONO}>
            {fmtTime(renderCandles[i].t)}
          </text>
        ))}
      </svg>

      {/* Hover tooltip */}
      {hc != null && ti != null && (
        <div style={{
          position: 'absolute', top: 4,
          ...(ti > n * 0.55 ? { left: 4 } : { right: 4 }),
          background: 'rgba(10,15,24,0.95)',
          border: `1px solid ${(hc as LiveOhlcBar).live ? '#fbbf2444' : hc.c >= hc.o ? '#22c55e44' : '#ef444444'}`,
          borderRadius: 4, padding: '3px 7px',
          pointerEvents: 'none', whiteSpace: 'nowrap', zIndex: 10,
        }}>
          <div style={{ fontSize: 8, color: '#c9a84c', fontWeight: 600 }}>
            {fmtTime(hc.t)}
            {(hc as LiveOhlcBar).live && (
              <span style={{ color: '#facc15', marginLeft: 4 }}>● live</span>
            )}
          </div>
          <div style={{ fontSize: 11, color: hc.c >= hc.o ? '#22c55e' : '#ef4444', fontFamily: MONO, fontWeight: 700 }}>
            {fmt(hc.c)}
          </div>
        </div>
      )}
    </div>
  )
}

/* ─────────────────────────────────────────────────────────────────
   VEERA MOXY PANEL — for the underlying instrument chart
   Same visual as MoxyPanel in OptionChartModal: histogram + cyan/yellow lines
   Data: /api/charts/moxy?symbol=ES&timeframe=5+mins (server-side TOS-exact math)
   Polls every 10s and re-fetches when symbol or timeframe changes.
───────────────────────────────────────────────────────────────── */
function useQuickMoxy(symbol: string, timeframe: string) {
  const [bars, setBars] = useState<MoxyBar[]>([])
  const timerRef = useRef<ReturnType<typeof setTimeout> | null>(null)
  const mountedRef = useRef(true)

  const fetch = useCallback(async () => {
    if (!mountedRef.current) return
    try {
      const res = await getMoxyData(symbol, timeframe, 200)
      if (!mountedRef.current) return
      setBars(res.bars ?? [])
    } catch { /* ignore — chart shows stale data silently */ }
  }, [symbol, timeframe])

  useEffect(() => {
    mountedRef.current = true
    setBars([])
    void fetch()
    const poll = () => {
      if (!mountedRef.current) return
      void fetch().then(() => {
        if (mountedRef.current) timerRef.current = setTimeout(poll, 10_000)
      })
    }
    timerRef.current = setTimeout(poll, 10_000)
    return () => {
      mountedRef.current = false
      if (timerRef.current) clearTimeout(timerRef.current)
    }
  }, [fetch])

  return bars
}

function QuickMoxyPanel({ bars }: { bars: MoxyBar[] }) {
  const [hIdx, setHIdx] = useState<number | null>(null)

  // Today's session only — same logic as MoxyPanel in OptionChartModal
  const display = useMemo(() => {
    const nowUtc = new Date()
    const todayStart = new Date(Date.UTC(
      nowUtc.getUTCFullYear(), nowUtc.getUTCMonth(), nowUtc.getUTCDate(), 6, 0, 0
    ))
    const today = bars.filter(b => b.timestamp && new Date(b.timestamp) >= todayStart)
    return today.length >= 10 ? today : bars.slice(-200)
  }, [bars])

  const n = display.length

  // W=400 matches the QuickChart SVG viewBox width used in CandleChart5m
  const W = 400; const H = 72
  const PAD_T = 14; const PAD_B = 4; const PAD_L = 2; const PAD_R = 2
  const chartW = W - PAD_L - PAD_R
  const chartH = H - PAD_T - PAD_B

  const warmBars = display.filter(b => b.is_warm)
  const scaleVals = warmBars.flatMap(b => [b.momentum_value, b.signal_value, b.hist_value]).filter(isFinite)

  if (n < 2 || scaleVals.length === 0) {
    return (
      <div style={{ height: H, display: 'flex', alignItems: 'center', justifyContent: 'center', color: '#334155', fontSize: 8, fontFamily: MONO }}>
        {n === 0 ? 'Moxy warming up…' : 'Collecting…'}
      </div>
    )
  }

  const absMax = Math.max(Math.max(...scaleVals.map(Math.abs)) * 1.1, 0.01)
  const slotW  = chartW / n
  const toY    = (v: number) => PAD_T + chartH / 2 - (v / absMax) * (chartH / 2)
  const toX    = (i: number) => PAD_L + (i + 0.5) * slotW
  const zeroY  = toY(0)

  const ti = hIdx != null ? Math.max(0, Math.min(n - 1, hIdx)) : null
  const hp = ti != null ? display[ti] : null
  const lastWarm = [...display].reverse().find(b => b.is_warm) ?? display[n - 1]

  const moxyPoints = (vals: (number | null)[]) =>
    vals.map((v, i) => v != null && isFinite(v) ? `${toX(i).toFixed(1)},${toY(v).toFixed(1)}` : null)
        .filter((p): p is string => p !== null).join(' ')

  return (
    <div
      style={{ position: 'relative', width: '100%', height: H }}
      onMouseLeave={() => setHIdx(null)}
      onMouseMove={e => {
        const r = e.currentTarget.getBoundingClientRect()
        setHIdx(Math.max(0, Math.min(n - 1, Math.floor(((e.clientX - r.left - PAD_L) / Math.max(r.width - PAD_L - PAD_R, 1)) * n))))
      }}
    >
      {/* State badges — top-left, same as OptionChartModal MoxyPanel */}
      <div style={{ position: 'absolute', top: 2, left: 4, zIndex: 10, display: 'flex', gap: 3, alignItems: 'center' }}>
        {lastWarm && ([
          { label: lastWarm.mom_state === 'BULL' ? 'MOM: BULL' : 'MOM: BEAR', on: lastWarm.mom_state === 'BULL', onC: '#86efac', offC: '#fca5a5', onBg: 'rgba(34,197,94,0.18)', offBg: 'rgba(239,68,68,0.18)', onBd: 'rgba(34,197,94,0.4)', offBd: 'rgba(239,68,68,0.4)' },
          { label: lastWarm.accel_state === 'UP' ? 'ACCEL: UP' : 'ACCEL: DOWN', on: lastWarm.accel_state === 'UP', onC: '#6ee7b7', offC: '#fca5a5', onBg: 'rgba(34,197,94,0.12)', offBg: 'rgba(239,68,68,0.12)', onBd: 'rgba(34,197,94,0.3)', offBd: 'rgba(239,68,68,0.3)' },
          { label: lastWarm.zero_state === 'ABOVE' ? 'ZERO: ABOVE' : 'ZERO: BELOW', on: lastWarm.zero_state === 'ABOVE', onC: '#4ade80', offC: '#94a3b8', onBg: 'rgba(74,222,128,0.12)', offBg: 'rgba(100,116,139,0.12)', onBd: 'rgba(74,222,128,0.3)', offBd: 'rgba(100,116,139,0.25)' },
        ] as Array<{ label: string; on: boolean; onC: string; offC: string; onBg: string; offBg: string; onBd: string; offBd: string }>)
          .map(b => (
            <span key={b.label} style={{ fontSize: 6, fontFamily: MONO, fontWeight: 800, padding: '1px 3px', borderRadius: 2, background: b.on ? b.onBg : b.offBg, color: b.on ? b.onC : b.offC, border: `1px solid ${b.on ? b.onBd : b.offBd}` }}>
              {b.label}
            </span>
          ))}
        {lastWarm?.is_warm && (
          <span style={{ fontSize: 6, fontFamily: MONO, color: '#475569', marginLeft: 2 }}>
            <span style={{ color: '#22d3ee' }}>{lastWarm.momentum_value.toFixed(4)}</span>
            {' '}<span style={{ color: '#facc15' }}>{lastWarm.signal_value.toFixed(4)}</span>
          </span>
        )}
      </div>

      <svg viewBox={`0 0 ${W} ${H}`} style={{ width: '100%', height: '100%' }} preserveAspectRatio="none">
        {/* Zero line */}
        <line x1={PAD_L} y1={zeroY} x2={W - PAD_R} y2={zeroY} stroke="rgba(148,163,184,0.2)" strokeWidth={0.7} />

        {/* Hover column */}
        {ti != null && (
          <rect x={toX(ti) - slotW / 2} y={PAD_T} width={slotW} height={chartH} fill="rgba(255,255,255,0.03)" />
        )}

        {/* Histogram bars — 4-color via shared moxyHistColorFromLabel */}
        {display.map((b, i) => {
          if (!isFinite(b.hist_value)) return null
          const cx = toX(i); const bw = Math.max(1, slotW * 0.72)
          const y0 = zeroY; const y1 = toY(b.hist_value)
          return (
            <rect key={i}
              x={cx - bw / 2} y={Math.min(y0, y1)} width={bw} height={Math.max(1, Math.abs(y1 - y0))}
              fill={moxyHistColorFromLabel(b.hist_color)} opacity={b.is_warm ? 0.75 : 0.2}
            />
          )
        })}

        {/* Momentum line — cyan, warm bars only */}
        <polyline
          points={moxyPoints(display.map(b => b.is_warm ? b.momentum_value : null))}
          fill="none" stroke="#22d3ee" strokeWidth={1.2} strokeLinejoin="round" strokeLinecap="round" opacity={0.95}
        />

        {/* Signal line — yellow, warm bars only */}
        <polyline
          points={moxyPoints(display.map(b => b.is_warm ? b.signal_value : null))}
          fill="none" stroke="#facc15" strokeWidth={1.0} strokeLinejoin="round" strokeLinecap="round" opacity={0.9}
        />
      </svg>

      {/* Hover tooltip */}
      {hp != null && ti != null && hp.is_warm && (
        <div style={{
          position: 'absolute', bottom: 2,
          ...(ti > n * 0.55 ? { left: 4 } : { right: 4 }),
          background: 'rgba(8,12,22,0.96)', border: '1px solid rgba(148,163,184,0.2)',
          borderRadius: 3, padding: '2px 5px', pointerEvents: 'none', zIndex: 20,
          fontSize: 7, fontFamily: MONO, color: '#94a3b8', display: 'flex', gap: 5,
        }}>
          <span><span style={{ color: '#22d3ee' }}>M</span> {hp.momentum_value.toFixed(4)}</span>
          <span><span style={{ color: '#facc15' }}>S</span> {hp.signal_value.toFixed(4)}</span>
          <span><span style={{ color: '#64748b' }}>H</span> {hp.hist_value.toFixed(4)}</span>
        </div>
      )}
    </div>
  )
}

/* ─────────────────────────────────────────────────────────────────
   WS hook — /ws/bars with REST fallback
───────────────────────────────────────────────────────────────── */
function useBarsWS(symbol: string, timeframe: string = '5 mins') {
  const [bars1m, setBars1m] = useState<{ closes: number[]; timestamps: string[] }>({ closes: [], timestamps: [] })
  const [bars5m, setBars5m] = useState<OhlcBar[]>([])
  const [tf5m, setTf5m] = useState<string>('5m')
  const [livePrice, setLivePrice] = useState<number | null>(null)
  const [liveCandle5m, setLiveCandle5m] = useState<LiveOhlcBar | null>(null)
  const [connected, setConnected] = useState(false)
  const [loading, setLoading] = useState(true)

  const wsRef = useRef<WebSocket | null>(null)
  const pollRef = useRef<ReturnType<typeof setInterval> | null>(null)
  const reconnRef = useRef<ReturnType<typeof setTimeout> | null>(null)
  const backoffRef = useRef(2000)
  const mountedRef = useRef(true)
  const symbolRef = useRef(symbol)
  const timeframeRef = useRef(timeframe)

  // Expose sendMessage so parent can send timeframe changes
  const sendMessage = useCallback((msg: Record<string, any>) => {
    const ws = wsRef.current
    if (ws && ws.readyState === WebSocket.OPEN) {
      ws.send(JSON.stringify(msg))
    }
  }, [])

  // Compact timeframe label: "5 mins" → "5m", "10 mins" → "10m", "2 mins" → "2m"
  const fmtTf = (tf: string) => tf.replace(' mins', 'm').replace(' min', 'm')

  const stopPoll = useCallback(() => {
    if (pollRef.current) { clearInterval(pollRef.current); pollRef.current = null }
  }, [])

  const startPoll = useCallback(() => {
    stopPoll()
    const sym = symbolRef.current
    const run = () => {
      Promise.all([getBars1m(sym), getBars5m(sym)]).then(([r1, r5]) => {
        if (!mountedRef.current || symbolRef.current !== sym) return
        setBars1m({ closes: r1.closes || [], timestamps: r1.timestamps || [] })
        setBars5m(r5.candles || [])
        setTf5m(fmtTf(r5.timeframe || '5m'))
        setLoading(false)
      }).catch(() => { if (mountedRef.current) setLoading(false) })
    }
    run()
    pollRef.current = setInterval(run, 3_000)
  }, [stopPoll]) // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    mountedRef.current = true
    symbolRef.current = symbol
    setBars1m({ closes: [], timestamps: [] })
    setBars5m([])
    setTf5m('5m')
    setLivePrice(null)
    setLiveCandle5m(null)
    setLoading(true)
    backoffRef.current = 2000

    // ── Immediate REST pre-fetch ─────────────────────────────────────────
    // Start a REST poll right away so bars show up even while WS is connecting
    // or when BarCache is warming. WS will take over (and stop the poll) once
    // it delivers real data. This eliminates the "collecting bars…" blank state.
    startPoll()

    const connect = () => {
      if (!mountedRef.current) return
      const ws = new WebSocket(wsUrl('/ws/bars'))
      wsRef.current = ws

      ws.onopen = () => {
        if (!mountedRef.current) { ws.close(); return }
        ws.send(JSON.stringify({ symbol: symbolRef.current, timeframe: timeframeRef.current }))
        setConnected(true)
        backoffRef.current = 2000
        // Don't stop REST poll yet — keep it running until WS delivers real bars
      }

      ws.onmessage = (ev) => {
        if (!mountedRef.current) return
        try {
          const msg = JSON.parse(ev.data)

          // ── TICK message: live candle + price only (50ms cadence) ──────
          // Tiny payload — just update the forming candle and live price.
          // This is what makes the current candle update tick-by-tick.
          if (msg.type === 'tick') {
            if (msg.live_price != null) setLivePrice(msg.live_price as number)
            setLiveCandle5m(msg.live_candle_5m ?? null)
            setLoading(false)
            return
          }

          // ── BARS message: full bar arrays (500ms cadence) ───────────────
          if (msg.type !== 'bars') return
          const b1 = (msg.bars_1m || []) as OhlcBar[]
          setBars1m({
            closes: b1.map((b: OhlcBar) => b.c),
            timestamps: b1.map((b: OhlcBar) => b.t),
          })
          setBars5m(msg.bars_5m || [])
          if (msg.tf_5m) setTf5m(fmtTf(msg.tf_5m))
          if (msg.live_price != null) setLivePrice(msg.live_price as number)
          setLiveCandle5m(msg.live_candle_5m ?? null)
          setLoading(false)
          // WS delivered real bars — stop the REST fallback poll
          if ((msg.bars_1m || []).length > 0 || (msg.bars_5m || []).length > 0) {
            stopPoll()
          }
        } catch { /* ignore */ }
      }

      ws.onclose = () => {
        if (!mountedRef.current) return
        setConnected(false)
        startPoll()
        const delay = Math.min(backoffRef.current, 30_000)
        backoffRef.current = delay * 2
        reconnRef.current = setTimeout(connect, delay)
      }

      ws.onerror = () => { /* onclose fires after */ }
    }

    connect()

    return () => {
      mountedRef.current = false
      stopPoll()
      if (reconnRef.current) clearTimeout(reconnRef.current)
      if (wsRef.current) { wsRef.current.onclose = null; wsRef.current.close() }
    }
  }, [symbol, startPoll, stopPoll])

  // Send timeframe change to backend when it changes
  useEffect(() => {
    timeframeRef.current = timeframe
    const ws = wsRef.current
    if (ws && ws.readyState === WebSocket.OPEN) {
      ws.send(JSON.stringify({ timeframe }))
    }
  }, [timeframe])

  return { bars1m, bars5m, tf5m, livePrice, liveCandle5m, connected, loading, sendMessage }
}

/* ─────────────────────────────────────────────────────────────────
   MAIN EXPORT
───────────────────────────────────────────────────────────────── */
// Memoised: props are primitives (symbol, currentPrice), so a Manual page
// re-render that leaves them unchanged skips the chart. The chart's own
// /ws/bars socket and polls still drive its updates (KIRO-06).
export const QuickChart = memo(function QuickChart({ symbol, currentPrice }: QuickChartProps) {
  const [selectedTf, setSelectedTf] = useState<string>(() => {
    try { return localStorage.getItem('intellect_chart_tf') || '5 mins' } catch { return '5 mins' }
  })
  const [showMoxy, setShowMoxy] = useState(() => {
    try { return localStorage.getItem('intellect_chart_moxy') !== '0' } catch { return true }
  })
  const { bars1m, bars5m, tf5m, livePrice: wsLivePrice, liveCandle5m, connected, loading, sendMessage } = useBarsWS(symbol, selectedTf)
  const moxyBars = useQuickMoxy(symbol, selectedTf)

  const handleTfChange = (tf: string) => {
    setSelectedTf(tf)
    try { localStorage.setItem('intellect_chart_tf', tf) } catch {}
    // Send to WS so backend switches timeframe immediately
    sendMessage({ timeframe: tf })
  }

  const handleMoxyToggle = () => {
    const next = !showMoxy
    setShowMoxy(next)
    try { localStorage.setItem('intellect_chart_moxy', next ? '1' : '0') } catch {}
  }

  // Prefer live_price from /ws/bars (RuntimeStore tick), fall back to currentPrice prop
  const livePrice = wsLivePrice ?? currentPrice

  const openPrice = bars1m.closes.length > 0 ? bars1m.closes[0] : null
  const displayPrice = livePrice ?? currentPrice
  const change = displayPrice != null && openPrice != null ? displayPrice - openPrice : null
  const changePct = change != null && openPrice != null && openPrice !== 0 ? (change / openPrice) * 100 : null
  const isUp = change != null ? change >= 0 : true

  const symbolColor = symbol === 'ES' || symbol === 'NQ' ? '#c9a84c'
    : symbol === 'SPX' ? '#60a5fa'
    : symbol === 'VIX' ? '#d4a843'
    : '#b0c4d8'

  return (
    <div style={{
      background: '#070d1a',
      border: '1px solid #1a2540',
      borderRadius: 6,
      display: 'flex',
      flexDirection: 'column',
      height: '100%',
      minHeight: 0,
      overflow: 'hidden',
    }}>
      {/* ── Header ── */}
      <div style={{
        display: 'flex',
        alignItems: 'center',
        gap: 6,
        padding: '5px 8px 4px',
        flexShrink: 0,
        borderBottom: '1px solid #0f172a',
      }}>
        <span style={{ fontSize: 9, fontWeight: 800, color: symbolColor, letterSpacing: 0.5 }}>
          {symbol}
        </span>
        <span style={{ fontSize: 13, fontWeight: 800, color: '#e2e8f0', fontFamily: MONO }}>
          {fmt(displayPrice)}
        </span>
        {changePct != null && (
          <span style={{ fontSize: 9, fontWeight: 700, color: isUp ? '#22c55e' : '#ef4444' }}>
            {isUp ? '▲' : '▼'} {Math.abs(changePct).toFixed(2)}%
          </span>
        )}
        {/* WS status dot */}
        <span style={{
          marginLeft: 'auto',
          width: 5, height: 5, borderRadius: '50%',
          background: connected ? '#22c55e' : '#334155',
          flexShrink: 0,
        }} />
      </div>

      {/* ── TOP: 1m sparkline ── */}
      <div style={{ flex: '0 0 28%', minHeight: 0, borderBottom: '1px solid #0d1424', position: 'relative', overflow: 'hidden' }}>
        <div style={{ position: 'absolute', top: 3, left: 5, zIndex: 5, fontSize: 7, color: '#2a4a6e', pointerEvents: 'none', fontFamily: MONO, fontWeight: 600 }}>
          1m · {bars1m.closes.length}b
        </div>
        <Sparkline1m data={bars1m.closes} timestamps={bars1m.timestamps} livePrice={livePrice} />
      </div>

      {/* ── Timeframe selector + MOXY toggle ── */}
      <div style={{
        display: 'flex', alignItems: 'center', justifyContent: 'center', gap: 2,
        padding: '2px 4px', flexShrink: 0,
        borderBottom: '1px solid #0d1424',
        background: '#060b16',
      }}>
        {[
          { key: '2 mins', label: '2m' },
          { key: '5 mins', label: '5m' },
          { key: '10 mins', label: '10m' },
          { key: '15 mins', label: '15m' },
        ].map(({ key, label }) => (
          <div
            key={key}
            onClick={() => handleTfChange(key)}
            style={{
              fontSize: 9, fontFamily: MONO, fontWeight: 700,
              color: selectedTf === key ? '#e2e8f0' : '#3d5570',
              background: selectedTf === key ? 'rgba(99,102,241,0.25)' : 'transparent',
              border: `1px solid ${selectedTf === key ? 'rgba(99,102,241,0.5)' : 'transparent'}`,
              borderRadius: 4, padding: '2px 7px',
              cursor: 'pointer', userSelect: 'none',
              transition: 'all 0.12s',
            }}
          >
            {label}
          </div>
        ))}
        {/* Separator */}
        <div style={{ width: 1, height: 10, background: '#1e293b', margin: '0 2px', flexShrink: 0 }} />
        {/* MOXY toggle — default ON */}
        <div
          onClick={handleMoxyToggle}
          title={showMoxy ? 'Hide Veera Moxy' : 'Show Veera Moxy'}
          style={{
            fontSize: 9, fontFamily: MONO, fontWeight: 700,
            color: showMoxy ? '#22d3ee' : '#3d5570',
            background: showMoxy ? 'rgba(34,211,238,0.12)' : 'transparent',
            border: `1px solid ${showMoxy ? 'rgba(34,211,238,0.4)' : 'transparent'}`,
            borderRadius: 4, padding: '2px 7px',
            cursor: 'pointer', userSelect: 'none',
            transition: 'all 0.12s',
          }}
        >
          MOXY
        </div>
      </div>

      {/* ── BOTTOM: candle chart — takes most of the space ── */}
      <div style={{ flex: 1, minHeight: 0, position: 'relative', overflow: 'hidden' }}>
        <div style={{ position: 'absolute', top: 3, left: 5, zIndex: 5, fontSize: 7, color: '#2a4a6e', pointerEvents: 'none', fontFamily: MONO, fontWeight: 600 }}>
          {tf5m} · {bars5m.length}b{liveCandle5m ? ' ●' : ''}
        </div>
        <CandleChart5m candles={bars5m} tf={tf5m} liveCandle={liveCandle5m} />
      </div>

      {/* ── MOXY panel — Veera Moxy oscillator on underlying bars ── */}
      {showMoxy && (
        <div style={{
          flexShrink: 0,
          borderTop: '1px solid rgba(34,211,238,0.12)',
          background: '#060b16',
          position: 'relative',
        }}>
          <div style={{ position: 'absolute', top: 2, right: 4, zIndex: 6, fontSize: 6, color: '#1e4a5a', fontFamily: MONO, pointerEvents: 'none' }}>
            veera_moxy (12, 26, 9, 14)
          </div>
          <QuickMoxyPanel bars={moxyBars} />
        </div>
      )}
    </div>
  )
})
