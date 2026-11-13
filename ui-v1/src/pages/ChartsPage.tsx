/**
 * ChartsPage — Elite-grade multi-timeframe candlestick charts
 *
 * Features:
 *   - 6-panel grid (3×2) with configurable timeframes (1M–1D)
 *   - Instrument selector (ES, SPX, NQ, SPY, QQQ, VIX, IWM)
 *   - Canvas-rendered candles with crosshair + OHLC readout
 *   - WebSocket event-driven updates + live forming candle
 *   - Studies (all off by default):
 *     EMA 5/9/12/21/200, VWAP, Ripster Cloud (5/12), MTF Cloud (21/55),
 *     S/R levels, PDC/PDH/PDL, StdDev channel, Live Price line
 *   - Zero extra IBKR cost — all data from existing BarCache
 */
import { useCallback, useEffect, useRef, useState } from 'react'
import { AppPageHeader } from '../components/layout/AppPageHeader'
import { useInstruments } from '../hooks/useInstruments'
import { useActivePageEffect } from '../hooks/usePageActive'
import { getBarsMulti, type BarsMultiTfEntry } from '../services/api'
import { DataAvailabilityBanner, type Availability } from '../components/DataAvailabilityBanner'

// ── Design tokens ─────────────────────────────────────────────────────────────
const T = {
  border: '#1e293b',
  axisText: '#3d5066',
  gridLine: '#0d1520',
  upBody: '#22c55e',
  upWick: '#22c55e',
  dnBody: '#ef4444',
  dnWick: '#ef4444',
  liveLine: '#c9a84c',
  crosshair: '#475569',
  text: '#e2e8f0',
  dim: '#64748b',
  font: "'SF Mono','Fira Code','Consolas',monospace",
}

const ALL_TIMEFRAMES: Array<{ key: string; label: string; fetch: string; maxBars: number }> = [
  { key: '1m', label: '1M', fetch: '1 min', maxBars: 80 },
  { key: '2m', label: '2M', fetch: '2 mins', maxBars: 80 },
  { key: '5m', label: '5M', fetch: '5 mins', maxBars: 60 },
  { key: '10m', label: '10M', fetch: '10 mins', maxBars: 80 },
  { key: '15m', label: '15M', fetch: '15 mins', maxBars: 80 },
  { key: '30m', label: '30M', fetch: '30 mins', maxBars: 250 },
  { key: '1h', label: '1H', fetch: '1 hour', maxBars: 250 },
  { key: '4h', label: '4H', fetch: '4 hours', maxBars: 60 },
  { key: '1d', label: '1D', fetch: '1 day', maxBars: 250 },
]

const DEFAULT_TF_KEYS = ['1m', '5m', '10m', '30m', '1h', '1d']

interface Bar { t: string; o: number; h: number; l: number; c: number }

// ── EMA calculation ───────────────────────────────────────────────────────────
function computeEma(bars: Bar[], period: number): (number | null)[] {
  if (bars.length === 0) return []
  const k = 2 / (period + 1)
  const ema: (number | null)[] = new Array(bars.length).fill(null)
  // Need at least `period` bars to start
  if (bars.length < period) return ema
  // Seed: SMA of first `period` closes
  let sum = 0
  for (let i = 0; i < period; i++) sum += bars[i].c
  ema[period - 1] = sum / period
  for (let i = period; i < bars.length; i++) {
    ema[i] = bars[i].c * k + (ema[i - 1]! * (1 - k))
  }
  return ema
}

// ── VWAP calculation (uses typical price × volume approximation) ──────────────
function computeVwap(bars: Bar[]): (number | null)[] {
  if (bars.length === 0) return []
  const vwap: (number | null)[] = []
  let cumTPV = 0 // cumulative (typical price × volume proxy)
  let cumV = 0   // cumulative volume proxy
  for (let i = 0; i < bars.length; i++) {
    const tp = (bars[i].h + bars[i].l + bars[i].c) / 3
    // Volume proxy: use bar range as approximation when no volume data
    const vol = Math.max(bars[i].h - bars[i].l, 0.01)
    cumTPV += tp * vol
    cumV += vol
    vwap.push(cumV > 0 ? cumTPV / cumV : null)
  }
  return vwap
}

// ── Fab4 Zone (yesterday's last 45min high/low + EMA 200/21 box) ─────────────
// Finds bars from yesterday's 3:15-4:00 PM ET window, computes the zone box.
function computeFab4Zone(bars: Bar[]): { boxHigh: number; boxLow: number; startIdx: number } | null {
  if (bars.length < 10) return null

  // Get today's date (ET approximation — use local time)
  const now = new Date()
  const todayStr = now.toDateString()

  // Find yesterday's bars in the 3:15 PM - 4:00 PM ET window
  // Also find today's start index
  const yesterdayLast45: Bar[] = []
  let todayStartIdx = 0

  // Determine today's date string
  for (let i = 0; i < bars.length; i++) {
    const t = new Date(bars[i].t)
    if (Number.isNaN(t.getTime())) continue
    const barDate = t.toDateString()

    if (barDate === todayStr) {
      if (todayStartIdx === 0) todayStartIdx = i
    }
  }

  // If no today bars found, all bars are from today (short session)
  if (todayStartIdx === 0 && bars.length > 10) {
    // Try: find the last date boundary
    for (let i = bars.length - 1; i > 0; i--) {
      const curD = new Date(bars[i].t).toDateString()
      const prevD = new Date(bars[i - 1].t).toDateString()
      if (curD !== prevD) { todayStartIdx = i; break }
    }
  }

  // Yesterday = bars before todayStartIdx
  if (todayStartIdx > 3) {
    // Take last 5 bars of yesterday's session (regardless of time — works for all TFs)
    const count = Math.min(5, todayStartIdx)
    yesterdayLast45.push(...bars.slice(todayStartIdx - count, todayStartIdx))
  }

  if (yesterdayLast45.length === 0) return null

  let boxHigh = Math.max(...yesterdayLast45.map(b => b.h))
  let boxLow = Math.min(...yesterdayLast45.map(b => b.l))

  // Include EMA 21 and EMA 200 at the session close point
  const endIdx = todayStartIdx > 0 ? todayStartIdx : bars.length
  const ema21 = computeEma(bars.slice(0, endIdx), 21)
  const ema200 = computeEma(bars.slice(0, endIdx), 200)
  const ema21Val = ema21.length > 0 ? ema21[ema21.length - 1] : null
  const ema200Val = ema200.length > 0 ? ema200[ema200.length - 1] : null
  if (ema21Val != null) { boxHigh = Math.max(boxHigh, ema21Val); boxLow = Math.min(boxLow, ema21Val) }
  if (ema200Val != null) { boxHigh = Math.max(boxHigh, ema200Val); boxLow = Math.min(boxLow, ema200Val) }

  // Draw from today's start (or from early in the dataset) to end
  const drawStart = todayStartIdx > 0 ? todayStartIdx : 0

  return { boxHigh, boxLow, startIdx: drawStart }
}

// ── RTH High/Low Reversal (Veera ThinkScript port) ───────────────────────────
// Tracks LOD/HOD within RTH session. When price reverses through the
// LOD bar's high → green ▲ (bullish). When price breaks below HOD bar's low → purple ▼ (bearish).
function computeReversals(bars: Bar[]): { arrows: Array<{ idx: number; dir: 'up' | 'dn' }>; lodLine: number | null; hodLine: number | null; lodLineStart: number; hodLineStart: number } {
  const n = bars.length
  const result = { arrows: [] as Array<{ idx: number; dir: 'up' | 'dn' }>, lodLine: null as number | null, hodLine: null as number | null, lodLineStart: 0, hodLineStart: 0 }
  if (n < 3) return result

  // Track LOD and HOD across the session
  let lod = bars[0].l
  let lodHigh = bars[0].h // the HIGH of the bar that made the LOD
  let lodIdx = 0
  let hod = bars[0].h
  let hodLow = bars[0].l // the LOW of the bar that made the HOD
  let hodIdx = 0
  let lastUpArrow = -1
  let lastDnArrow = -1

  for (let i = 1; i < n; i++) {
    const b = bars[i]
    // New LOD
    if (b.l < lod) {
      lod = b.l
      lodHigh = b.h
      lodIdx = i
    }
    // New HOD
    if (b.h > hod) {
      hod = b.h
      hodLow = b.l
      hodIdx = i
    }
    // Bullish reversal: close crosses above the HIGH of the LOD bar
    if (i > lodIdx && b.c > lodHigh && bars[i - 1].c <= lodHigh) {
      lastUpArrow = i
    }
    // Bearish reversal: close crosses below the LOW of the HOD bar
    if (i > hodIdx && b.c < hodLow && bars[i - 1].c >= hodLow) {
      lastDnArrow = i
    }
  }

  // Only show the LAST arrow of each type (most recent signal)
  if (lastUpArrow >= 0) result.arrows.push({ idx: lastUpArrow, dir: 'up' })
  if (lastDnArrow >= 0) result.arrows.push({ idx: lastDnArrow, dir: 'dn' })
  // Lines from where LOD/HOD was set to the end
  result.lodLine = lodHigh
  result.lodLineStart = lodIdx
  result.hodLine = hodLow
  result.hodLineStart = hodIdx
  return result
}

// ── Bollinger Bands (20 SMA ± 2σ) ────────────────────────────────────────────
function computeBollinger(bars: Bar[], period: number = 20, mult: number = 2): { upper: (number | null)[]; lower: (number | null)[]; mid: (number | null)[] } | null {
  const n = bars.length
  if (n < period) return null
  const upper: (number | null)[] = new Array(n).fill(null)
  const lower: (number | null)[] = new Array(n).fill(null)
  const mid: (number | null)[] = new Array(n).fill(null)
  for (let i = period - 1; i < n; i++) {
    let sum = 0
    for (let j = i - period + 1; j <= i; j++) sum += bars[j].c
    const sma = sum / period
    let sumSq = 0
    for (let j = i - period + 1; j <= i; j++) sumSq += (bars[j].c - sma) ** 2
    const std = Math.sqrt(sumSq / period)
    mid[i] = sma
    upper[i] = sma + std * mult
    lower[i] = sma - std * mult
  }
  return { upper, lower, mid }
}

// ── Standard Deviation Channel (linear regression + 1.3σ and 2σ bands) ────────
function computeStdDevChannel(bars: Bar[]): { upper13: number[]; lower13: number[]; upper2: number[]; lower2: number[] } | null {
  const n = bars.length
  if (n < 4) return null
  const closes = bars.map(b => b.c)
  // Linear regression: y = mx + b
  let sumX = 0, sumY = 0, sumXY = 0, sumX2 = 0
  for (let i = 0; i < n; i++) {
    sumX += i; sumY += closes[i]; sumXY += i * closes[i]; sumX2 += i * i
  }
  const m = (n * sumXY - sumX * sumY) / (n * sumX2 - sumX * sumX)
  const b = (sumY - m * sumX) / n
  // Regression values + standard deviation
  const regValues = Array.from({ length: n }, (_, i) => m * i + b)
  let sumSqDiff = 0
  for (let i = 0; i < n; i++) sumSqDiff += (closes[i] - regValues[i]) ** 2
  const stdDev = Math.sqrt(sumSqDiff / n)
  return {
    upper13: regValues.map(v => v + stdDev * 1.3),
    lower13: regValues.map(v => v - stdDev * 1.3),
    upper2: regValues.map(v => v + stdDev * 2),
    lower2: regValues.map(v => v - stdDev * 2),
  }
}

// ── Support/Resistance ZONE detection (4hr-based, wick-to-body zones) ──────────
// Concept: same as the TOS ThinkScript — uses the visible bars to find:
//   1. Primary Resistance zone: absolute HH wick → HH candle's body top
//   2. Secondary Resistance zone: 2nd highest wick → that candle's body top
//   3. Support zone: absolute LL wick → LL candle's body low
interface SRZones {
  resistTop: number; resistBot: number
  resist2Top: number; resist2Bot: number
  supportTop: number; supportBot: number
}
function computeSRZones(bars: Bar[], exclusionPoints: number = 50): SRZones | null {
  if (!bars || bars.length < 5) return null

  // Absolute highest high and lowest low
  let absHH = -Infinity, absLL = Infinity
  for (const b of bars) {
    if (b.h > absHH) absHH = b.h
    if (b.l < absLL) absLL = b.l
  }

  // Primary resistance: body of HH candle
  let resistBot = absHH
  for (const b of bars) {
    if (b.h === absHH) {
      resistBot = Math.max(b.o, b.c)
      break
    }
  }

  // Secondary resistance: highest high excluding candles within exclusionPoints of HH
  const cutoff = absHH - exclusionPoints
  let secondHH = -Infinity
  let resist2Bot = 0
  for (const b of bars) {
    if (b.h <= cutoff && b.h > secondHH) {
      secondHH = b.h
      resist2Bot = Math.max(b.o, b.c)
    }
  }
  if (secondHH === -Infinity) { secondHH = 0; resist2Bot = 0 }

  // Support zone: lowest wick → body-low of THAT specific LL candle
  let supportBodyLo = absLL  // fallback
  for (const b of bars) {
    if (b.l === absLL) {
      supportBodyLo = Math.min(b.o, b.c)
      break
    }
  }

  return {
    resistTop: absHH, resistBot,
    resist2Top: secondHH, resist2Bot,
    supportTop: supportBodyLo, supportBot: absLL,
  }
}

// ── Veera Moxy V2 Lower Panel ─────────────────────────────────────────────────
// Canvas-rendered sub-panel mimicking TOS veera_moxy(12,26,9,14) appearance:
//   Cyan line  = momentum (blue line in TOS)
//   Yellow line = signal
//   Gray dashed = zero line
//   Histogram  = 4-color scheme (green/dark_green/red/dark_red)
//   Labels     = MOM / ACCEL / ZERO state
//
// Aligns X positions with the parent CandleChart using the same bar-count slot
// width formula: slotW = chartW / barCount, cx = padL + (i + 0.5) * slotW
// ─────────────────────────────────────────────────────────────────────────────

const VMI_COLORS = {
  momentum: '#00bcd4',     // cyan — matches TOS
  signal:   '#fbbf24',     // yellow — matches TOS
  zero:     '#3d5066',     // gray dashed
  histGreen:     '#22c55e',
  histDarkGreen: '#15803d',
  histRed:       '#ef4444',
  histDarkRed:   '#991b1b',
  bg:       '#0b1120',
  border:   '#1e293b',
  label:    '#475569',
}

function VmiPanel({ vmiData, width, barCount }: {
  vmiData: import('../services/api').MoxyBar[]
  width: number
  barCount: number
}) {
  const canvasRef = useRef<HTMLCanvasElement>(null)
  const VMI_H = 72  // panel height in logical pixels

  useEffect(() => {
    const canvas = canvasRef.current
    if (!canvas || vmiData.length === 0) return

    const dpr = window.devicePixelRatio || 1
    const W = width
    const H = VMI_H
    canvas.width  = W * dpr
    canvas.height = H * dpr
    canvas.style.width  = `${W}px`
    canvas.style.height = `${H}px`
    const ctx = canvas.getContext('2d')!
    ctx.scale(dpr, dpr)

    const padL = 2, padR = 52, padT = 4, padB = 4
    const chartW = W - padL - padR
    const chartH = H - padT - padB

    // Clear
    ctx.fillStyle = VMI_COLORS.bg
    ctx.fillRect(0, 0, W, H)

    // Align with price chart: use barCount for slot width, take the last barCount VMI bars
    const n = barCount
    const vmi = vmiData.slice(-n)  // last N entries aligned with displayed bars
    const slotW = chartW / n

    // Price range for momentum/signal lines — use warm bars only
    const warmVmi = vmi.filter(v => v.is_warm)
    if (warmVmi.length === 0) {
      // Not enough data — show warming message
      ctx.font = `9px ${T.font}`
      ctx.fillStyle = VMI_COLORS.label
      ctx.textAlign = 'center'
      ctx.fillText('VMI warming...', W / 2, H / 2)
      return
    }

    const allValues = warmVmi.flatMap(v => [v.momentum_value, v.signal_value, v.hist_value])
    const minV = Math.min(...allValues)
    const maxV = Math.max(...allValues)
    const range = (maxV - minV) || 0.001
    const margin = range * 0.15
    const lo = minV - margin
    const hi = maxV + margin
    const priceRange = hi - lo

    const toY = (v: number) => padT + chartH - ((v - lo) / priceRange) * chartH

    // ── Zero line (gray dashed) ──────────────────────────────────────────────
    const zeroY = toY(0)
    ctx.strokeStyle = VMI_COLORS.zero
    ctx.lineWidth = 0.5
    ctx.setLineDash([2, 3])
    ctx.beginPath()
    ctx.moveTo(padL, zeroY)
    ctx.lineTo(W - padR, zeroY)
    ctx.stroke()
    ctx.setLineDash([])

    // ── Histogram bars ───────────────────────────────────────────────────────
    const barW = Math.max(1, slotW * 0.6)
    vmi.forEach((v, i) => {
      if (!v.is_warm) return
      const cx = padL + (i + 0.5) * slotW
      const color = v.hist_color === 'green'      ? VMI_COLORS.histGreen
                  : v.hist_color === 'dark_green' ? VMI_COLORS.histDarkGreen
                  : v.hist_color === 'red'         ? VMI_COLORS.histRed
                  :                                  VMI_COLORS.histDarkRed
      ctx.fillStyle = color
      const y1 = toY(Math.max(v.hist_value, 0))
      const y2 = toY(Math.min(v.hist_value, 0))
      const rectH = Math.max(1, Math.abs(y2 - y1))
      ctx.fillRect(cx - barW / 2, Math.min(y1, y2), barW, rectH)
    })

    // ── Signal line (yellow) ─────────────────────────────────────────────────
    ctx.strokeStyle = VMI_COLORS.signal
    ctx.lineWidth = 1.5
    ctx.beginPath()
    let signalStarted = false
    vmi.forEach((v, i) => {
      if (!v.is_warm) return
      const cx = padL + (i + 0.5) * slotW
      const y = toY(v.signal_value)
      if (!signalStarted) { ctx.moveTo(cx, y); signalStarted = true }
      else ctx.lineTo(cx, y)
    })
    ctx.stroke()

    // ── Momentum line (cyan) — drawn on top ───────────────────────────────────
    ctx.strokeStyle = VMI_COLORS.momentum
    ctx.lineWidth = 1.5
    ctx.beginPath()
    let momStarted = false
    vmi.forEach((v, i) => {
      if (!v.is_warm) return
      const cx = padL + (i + 0.5) * slotW
      const y = toY(v.momentum_value)
      if (!momStarted) { ctx.moveTo(cx, y); momStarted = true }
      else ctx.lineTo(cx, y)
    })
    ctx.stroke()

    // ── Current bar state labels ─────────────────────────────────────────────
    const last = warmVmi[warmVmi.length - 1]
    if (last) {
      ctx.font = `8px ${T.font}`
      ctx.textAlign = 'left'
      const momColor  = last.mom_state  === 'BULL' ? '#22c55e' : last.mom_state  === 'BEAR' ? '#ef4444' : '#64748b'
      const accelColor = last.accel_state === 'UP'  ? '#22c55e' : last.accel_state === 'DOWN' ? '#ef4444' : '#64748b'
      const zeroColor  = last.zero_state  === 'ABOVE' ? '#22c55e' : last.zero_state === 'BELOW' ? '#ef4444' : '#64748b'
      ctx.fillStyle = momColor;  ctx.fillText(`MOM:${last.mom_state}`,   W - padR + 4,  H * 0.25)
      ctx.fillStyle = accelColor;ctx.fillText(`ACC:${last.accel_state}`, W - padR + 4,  H * 0.5)
      ctx.fillStyle = zeroColor; ctx.fillText(`ZRO:${last.zero_state}`,  W - padR + 4,  H * 0.75)
    }
  }, [vmiData, width, barCount])

  return (
    <div style={{
      height: VMI_H, flexShrink: 0, position: 'relative',
      borderTop: `1px solid ${VMI_COLORS.border}`,
      background: VMI_COLORS.bg,
    }}>
      <canvas ref={canvasRef} style={{ display: 'block', width: '100%', height: '100%' }} />
    </div>
  )
}

// ── Candlestick Chart (canvas-based for crisp rendering) ──────────────────────
function CandleChart({ bars, label, livePrice, showEma5, showEma9, showEma12, showEma21, showEma200, showRipsterCloud, showMtfCloud, showSR, srBars, prevDayClose, prevDayHigh, prevDayLow, showStdDev, showBollinger, showReversals, showFab4, fab4High, fab4Low, showVwap, vmiData }: { bars: Bar[]; label: string; livePrice?: number | null; showEma5?: boolean; showEma9?: boolean; showEma12?: boolean; showEma21?: boolean; showEma200?: boolean; showRipsterCloud?: boolean; showMtfCloud?: boolean; showSR?: boolean; srBars?: Bar[]; prevDayClose?: number | null; prevDayHigh?: number | null; prevDayLow?: number | null; showStdDev?: boolean; showBollinger?: boolean; showReversals?: boolean; showFab4?: boolean; fab4High?: number | null; fab4Low?: number | null; showVwap?: boolean; vmiData?: import('../services/api').MoxyBar[] | null }) {
  const canvasRef = useRef<HTMLCanvasElement>(null)
  const vmiCanvasRef = useRef<HTMLCanvasElement>(null)
  const containerRef = useRef<HTMLDivElement>(null)
  const [hover, setHover] = useState<{ x: number; y: number; bar: Bar | null } | null>(null)
  const [size, setSize] = useState({ w: 400, h: 240 })
  // Keep livePrice in a ref so the canvas draw effect can always read the
  // latest value without being re-triggered by every WS tick (~every 1-2s).
  // Previously `livePrice` was in the draw deps array, causing a full canvas
  // wipe+redraw on every tick which produced the visible flicker.
  const livePriceRef = useRef<number | null>(livePrice)
  useEffect(() => { livePriceRef.current = livePrice }, [livePrice])

  // Resize observer
  useEffect(() => {
    const el = containerRef.current
    if (!el) return
    const ro = new ResizeObserver(entries => {
      const { width, height } = entries[0].contentRect
      if (width > 0 && height > 0) setSize({ w: Math.floor(width), h: Math.floor(height) })
    })
    ro.observe(el)
    return () => ro.disconnect()
  }, [])

  // Draw candles
  useEffect(() => {
    const canvas = canvasRef.current
    if (!canvas || bars.length === 0) return
    const dpr = window.devicePixelRatio || 1
    const W = size.w, H = size.h
    canvas.width = W * dpr; canvas.height = H * dpr
    canvas.style.width = `${W}px`; canvas.style.height = `${H}px`
    const ctx = canvas.getContext('2d')!
    ctx.scale(dpr, dpr)

    // Layout
    const padL = 2, padR = 52, padT = 6, padB = 18
    const chartW = W - padL - padR
    const chartH = H - padT - padB

    // Clear
    ctx.fillStyle = '#0b1120'
    ctx.fillRect(0, 0, W, H)

    // Price range — ONLY from candle data + live price. Overlays clip if off-screen.
    const allH = bars.map(b => b.h)
    const allL = bars.map(b => b.l)
    if (livePriceRef.current != null && livePriceRef.current > 0) { allH.push(livePriceRef.current); allL.push(livePriceRef.current) }
    const minP = Math.min(...allL)
    const maxP = Math.max(...allH)
    const range = maxP - minP || 1
    const margin = range * 0.05
    const lo = minP - margin, hi = maxP + margin
    const priceRange = hi - lo

    const toY = (p: number) => padT + chartH - ((p - lo) / priceRange) * chartH
    const n = bars.length
    const slotW = chartW / n
    const bodyW = Math.max(1.5, Math.min(slotW * 0.7, 10))

    // Grid lines (4 levels)
    ctx.strokeStyle = T.gridLine
    ctx.lineWidth = 0.5
    ctx.setLineDash([2, 3])
    for (let i = 1; i <= 4; i++) {
      const p = lo + (priceRange * i) / 5
      const y = toY(p)
      ctx.beginPath(); ctx.moveTo(padL, y); ctx.lineTo(W - padR, y); ctx.stroke()
    }
    ctx.setLineDash([])

    // Price axis labels
    ctx.font = `9px ${T.font}`
    ctx.fillStyle = T.axisText
    ctx.textAlign = 'left'
    for (let i = 0; i <= 5; i++) {
      const p = lo + (priceRange * i) / 5
      const y = toY(p)
      const dec = priceRange < 5 ? 3 : priceRange < 50 ? 2 : priceRange < 500 ? 1 : 0
      ctx.fillText(p.toFixed(dec), W - padR + 4, y + 3)
    }

    // ── Fab4 Zone (cyan shaded box — yesterday's last 45min zone) ──────
    if (showFab4 && fab4High != null && fab4Low != null) {
      const bHigh = fab4High, bLow = fab4Low
      if (bHigh >= lo && bLow <= hi) {
        const y1 = toY(Math.min(bHigh, hi))
        const y2 = toY(Math.max(bLow, lo))
        // Solid cyan filled box — TOS style
        ctx.fillStyle = 'rgba(0,210,210,0.18)'
        ctx.fillRect(padL, y1, chartW, y2 - y1)
        // Top and bottom borders
        ctx.strokeStyle = 'rgba(0,210,210,0.5)'
        ctx.lineWidth = 1
        ctx.setLineDash([])
        ctx.beginPath(); ctx.moveTo(padL, y1); ctx.lineTo(W - padR, y1); ctx.stroke()
        ctx.beginPath(); ctx.moveTo(padL, y2); ctx.lineTo(W - padR, y2); ctx.stroke()
      }
    }

    // ── Ripster EMA Cloud (5/12 fill — renders BEHIND candles) ─────────
    if (showRipsterCloud) {
      const ema5Vals = computeEma(bars, 5)
      const ema12Vals = computeEma(bars, 12)
      // Draw filled cloud between EMA 5 and EMA 12
      // Green when 5 > 12 (bullish), Red when 5 < 12 (bearish)
      let segStart = -1
      let segBullish = true
      const drawSegment = (start: number, end: number, bullish: boolean) => {
        if (start < 0 || end <= start) return
        ctx.beginPath()
        for (let i = start; i <= end; i++) {
          const v5 = ema5Vals[i], v12 = ema12Vals[i]
          if (v5 == null || v12 == null) continue
          const x = padL + (i + 0.5) * slotW
          const y = toY(bullish ? v5 : v12)
          if (i === start) ctx.moveTo(x, y)
          else ctx.lineTo(x, y)
        }
        for (let i = end; i >= start; i--) {
          const v5 = ema5Vals[i], v12 = ema12Vals[i]
          if (v5 == null || v12 == null) continue
          const x = padL + (i + 0.5) * slotW
          const y = toY(bullish ? v12 : v5)
          ctx.lineTo(x, y)
        }
        ctx.closePath()
        ctx.fillStyle = bullish ? 'rgba(34,197,94,0.18)' : 'rgba(239,68,68,0.18)'
        ctx.fill()
        // EMA border lines
        ctx.strokeStyle = bullish ? 'rgba(34,197,94,0.7)' : 'rgba(239,68,68,0.7)'
        ctx.lineWidth = 1.2
        ctx.setLineDash([])
        ctx.beginPath()
        let s = false
        for (let i = start; i <= end; i++) { const v = ema5Vals[i]; if (v == null) continue; const x = padL + (i + 0.5) * slotW; if (!s) { ctx.moveTo(x, toY(v)); s = true } else ctx.lineTo(x, toY(v)) }
        ctx.stroke()
        ctx.beginPath()
        s = false
        for (let i = start; i <= end; i++) { const v = ema12Vals[i]; if (v == null) continue; const x = padL + (i + 0.5) * slotW; if (!s) { ctx.moveTo(x, toY(v)); s = true } else ctx.lineTo(x, toY(v)) }
        ctx.stroke()
      }
      for (let i = 0; i < n; i++) {
        const v5 = ema5Vals[i], v12 = ema12Vals[i]
        if (v5 == null || v12 == null) continue
        const bullish = v5 >= v12
        if (segStart < 0) { segStart = i; segBullish = bullish; continue }
        if (bullish !== segBullish) { drawSegment(segStart, i - 1, segBullish); segStart = i; segBullish = bullish }
      }
      if (segStart >= 0) drawSegment(segStart, n - 1, segBullish)
    }

    // ── MTF Cloud (21/55 EMA — simulates higher TF trend) ───────────────
    if (showMtfCloud) {
      const ema21Vals = computeEma(bars, 21)
      const ema55Vals = computeEma(bars, 55)
      let segStart = -1
      let segBullish = true
      const drawMtfSeg = (start: number, end: number, bullish: boolean) => {
        if (start < 0 || end <= start) return
        ctx.beginPath()
        for (let i = start; i <= end; i++) {
          const v21 = ema21Vals[i], v55 = ema55Vals[i]
          if (v21 == null || v55 == null) continue
          const x = padL + (i + 0.5) * slotW
          ctx.lineTo(x, toY(bullish ? v21 : v55))
        }
        for (let i = end; i >= start; i--) {
          const v21 = ema21Vals[i], v55 = ema55Vals[i]
          if (v21 == null || v55 == null) continue
          const x = padL + (i + 0.5) * slotW
          ctx.lineTo(x, toY(bullish ? v55 : v21))
        }
        ctx.closePath()
        ctx.fillStyle = bullish ? 'rgba(96,165,250,0.12)' : 'rgba(251,146,60,0.12)'
        ctx.fill()
        // Border lines — subtle
        ctx.strokeStyle = bullish ? 'rgba(96,165,250,0.45)' : 'rgba(251,146,60,0.45)'
        ctx.lineWidth = 1
        ctx.setLineDash([3, 2])
        ctx.beginPath()
        let s = false
        for (let i = start; i <= end; i++) { const v = ema21Vals[i]; if (v == null) continue; const x = padL + (i + 0.5) * slotW; if (!s) { ctx.moveTo(x, toY(v)); s = true } else ctx.lineTo(x, toY(v)) }
        ctx.stroke()
        ctx.beginPath()
        s = false
        for (let i = start; i <= end; i++) { const v = ema55Vals[i]; if (v == null) continue; const x = padL + (i + 0.5) * slotW; if (!s) { ctx.moveTo(x, toY(v)); s = true } else ctx.lineTo(x, toY(v)) }
        ctx.stroke()
        ctx.setLineDash([])
      }
      for (let i = 0; i < n; i++) {
        const v21 = ema21Vals[i], v55 = ema55Vals[i]
        if (v21 == null || v55 == null) continue
        const bullish = v21 >= v55
        if (segStart < 0) { segStart = i; segBullish = bullish; continue }
        if (bullish !== segBullish) { drawMtfSeg(segStart, i - 1, segBullish); segStart = i; segBullish = bullish }
      }
      if (segStart >= 0) drawMtfSeg(segStart, n - 1, segBullish)
    }

    // Candles
    for (let i = 0; i < n; i++) {
      const b = bars[i]
      const cx = padL + (i + 0.5) * slotW
      const up = b.c >= b.o
      const color = up ? T.upBody : T.dnBody
      const wickColor = up ? T.upWick : T.dnWick

      // Wick
      ctx.strokeStyle = wickColor
      ctx.lineWidth = 1
      ctx.beginPath()
      ctx.moveTo(cx, toY(b.h))
      ctx.lineTo(cx, toY(b.l))
      ctx.stroke()

      // Body
      const bodyTop = toY(Math.max(b.o, b.c))
      const bodyBot = toY(Math.min(b.o, b.c))
      const bodyH = Math.max(1, bodyBot - bodyTop)
      ctx.fillStyle = color
      ctx.fillRect(cx - bodyW / 2, bodyTop, bodyW, bodyH)
    }

    // ── 21 EMA overlay ──────────────────────────────────────────────────
    if (showEma21) {
      const emaValues = computeEma(bars, 21)
      ctx.strokeStyle = '#ffffff'
      ctx.lineWidth = 2
      ctx.setLineDash([])
      ctx.beginPath()
      let started = false
      for (let i = 0; i < n; i++) {
        const v = emaValues[i]
        if (v == null) continue
        const x = padL + (i + 0.5) * slotW
        const y = toY(v)
        if (!started) { ctx.moveTo(x, y); started = true }
        else ctx.lineTo(x, y)
      }
      ctx.stroke()
    }

    // ── 9 EMA overlay (cyan, thick) ───────────────────────────────────────
    if (showEma9) {
      const emaValues = computeEma(bars, 9)
      ctx.strokeStyle = '#22d3ee'
      ctx.lineWidth = 2
      ctx.setLineDash([])
      ctx.beginPath()
      let started = false
      for (let i = 0; i < n; i++) {
        const v = emaValues[i]
        if (v == null) continue
        const x = padL + (i + 0.5) * slotW
        const y = toY(v)
        if (!started) { ctx.moveTo(x, y); started = true }
        else ctx.lineTo(x, y)
      }
      ctx.stroke()
    }

    // ── 5 EMA overlay (green-lime) ──────────────────────────────────────
    if (showEma5) {
      const emaValues = computeEma(bars, 5)
      ctx.strokeStyle = '#84cc16'
      ctx.lineWidth = 1.5
      ctx.setLineDash([])
      ctx.beginPath()
      let started = false
      for (let i = 0; i < n; i++) {
        const v = emaValues[i]
        if (v == null) continue
        const x = padL + (i + 0.5) * slotW
        const y = toY(v)
        if (!started) { ctx.moveTo(x, y); started = true }
        else ctx.lineTo(x, y)
      }
      ctx.stroke()
    }

    // ── 12 EMA overlay (pink/magenta) ───────────────────────────────────
    if (showEma12) {
      const emaValues = computeEma(bars, 12)
      ctx.strokeStyle = '#e879f9'
      ctx.lineWidth = 1.5
      ctx.setLineDash([])
      ctx.beginPath()
      let started = false
      for (let i = 0; i < n; i++) {
        const v = emaValues[i]
        if (v == null) continue
        const x = padL + (i + 0.5) * slotW
        const y = toY(v)
        if (!started) { ctx.moveTo(x, y); started = true }
        else ctx.lineTo(x, y)
      }
      ctx.stroke()
    }

    // ── 200 EMA overlay (orange, thin dotted) ───────────────────────────
    if (showEma200) {
      const emaValues = computeEma(bars, 200)
      ctx.strokeStyle = '#f59e0b'
      ctx.lineWidth = 1.5
      ctx.setLineDash([6, 3])
      ctx.beginPath()
      let started = false
      for (let i = 0; i < n; i++) {
        const v = emaValues[i]
        if (v == null) continue
        const x = padL + (i + 0.5) * slotW
        const y = toY(v)
        if (!started) { ctx.moveTo(x, y); started = true }
        else ctx.lineTo(x, y)
      }
      ctx.stroke()
      ctx.setLineDash([])
    }

    // ── VWAP overlay (yellow-gold, solid) ────────────────────────────────
    if (showVwap) {
      const vwapValues = computeVwap(bars)
      ctx.strokeStyle = '#fbbf24'
      ctx.lineWidth = 1.5
      ctx.setLineDash([])
      ctx.beginPath()
      let started = false
      for (let i = 0; i < n; i++) {
        const v = vwapValues[i]
        if (v == null) continue
        const x = padL + (i + 0.5) * slotW
        const y = toY(v)
        if (!started) { ctx.moveTo(x, y); started = true }
        else ctx.lineTo(x, y)
      }
      ctx.stroke()
    }

    // ── Support / Resistance ZONES ────────────────────────────────────
    if (showSR) {
      const zones = computeSRZones(srBars && srBars.length >= 5 ? srBars : bars)
      if (zones) {
        const dec = priceRange < 5 ? 2 : priceRange < 50 ? 1 : 0
        const drawZone = (top: number, bot: number, fillColor: string, borderColor: string, label: string) => {
          if (top <= 0 || bot <= 0) return
          if (top < lo && bot < lo) return
          if (top > hi && bot > hi) return
          const yTop = toY(top)
          const yBot = toY(bot)
          // Filled rectangle
          ctx.fillStyle = fillColor
          ctx.fillRect(padL, yTop, W - padL - padR, yBot - yTop)
          // Border lines
          ctx.strokeStyle = borderColor
          ctx.lineWidth = 1.5
          ctx.setLineDash([])
          ctx.beginPath(); ctx.moveTo(padL, yTop); ctx.lineTo(W - padR, yTop); ctx.stroke()
          ctx.beginPath(); ctx.moveTo(padL, yBot); ctx.lineTo(W - padR, yBot); ctx.stroke()
          // Labels
          ctx.font = `bold 7px ${T.font}`
          ctx.fillStyle = borderColor
          ctx.textAlign = 'left'
          ctx.fillText(`${label} ${bot.toFixed(dec)}-${top.toFixed(dec)}`, padL + 3, yTop - 2)
        }
        // Primary Resistance (red zone)
        drawZone(zones.resistTop, zones.resistBot, 'rgba(239,68,68,0.15)', 'rgba(239,68,68,0.8)', 'R1')
        // Secondary Resistance (pale red zone)
        if (zones.resist2Top > 0) {
          drawZone(zones.resist2Top, zones.resist2Bot, 'rgba(239,68,68,0.08)', 'rgba(239,68,68,0.5)', 'R2')
        }
        // Support zone (green)
        drawZone(zones.supportTop, zones.supportBot, 'rgba(34,197,94,0.15)', 'rgba(34,197,94,0.8)', 'S')
      }
    }

    // ── Standard Deviation Channel (2σ upper + lower only) ────────────
    if (showStdDev) {
      const ch = computeStdDevChannel(bars)
      if (ch) {
        const drawBand = (values: number[], color: string) => {
          ctx.strokeStyle = color
          ctx.lineWidth = 1.5
          ctx.setLineDash([4, 3])
          ctx.beginPath()
          let started = false
          for (let i = 0; i < n; i++) {
            const x = padL + (i + 0.5) * slotW
            const y = toY(values[i])
            if (!started) { ctx.moveTo(x, y); started = true }
            else ctx.lineTo(x, y)
          }
          ctx.stroke()
          ctx.setLineDash([])
        }
        drawBand(ch.upper2, 'rgba(168,85,247,0.6)')
        drawBand(ch.lower2, 'rgba(168,85,247,0.6)')
      }
    }

    // ── Bollinger Bands (20 SMA, 2σ upper/lower + middle) ──────────────
    if (showBollinger) {
      const bb = computeBollinger(bars, 20, 2)
      if (bb) {
        // Fill between upper and lower
        ctx.beginPath()
        let started = false
        for (let i = 0; i < n; i++) { const v = bb.upper[i]; if (v == null) continue; const x = padL + (i + 0.5) * slotW; if (!started) { ctx.moveTo(x, toY(v)); started = true } else ctx.lineTo(x, toY(v)) }
        for (let i = n - 1; i >= 0; i--) { const v = bb.lower[i]; if (v == null) continue; const x = padL + (i + 0.5) * slotW; ctx.lineTo(x, toY(v)) }
        ctx.closePath()
        ctx.fillStyle = 'rgba(59,130,246,0.08)'
        ctx.fill()
        // Upper band
        ctx.strokeStyle = 'rgba(59,130,246,0.6)'
        ctx.lineWidth = 1
        ctx.setLineDash([])
        ctx.beginPath()
        started = false
        for (let i = 0; i < n; i++) { const v = bb.upper[i]; if (v == null) continue; const x = padL + (i + 0.5) * slotW; if (!started) { ctx.moveTo(x, toY(v)); started = true } else ctx.lineTo(x, toY(v)) }
        ctx.stroke()
        // Lower band
        ctx.beginPath()
        started = false
        for (let i = 0; i < n; i++) { const v = bb.lower[i]; if (v == null) continue; const x = padL + (i + 0.5) * slotW; if (!started) { ctx.moveTo(x, toY(v)); started = true } else ctx.lineTo(x, toY(v)) }
        ctx.stroke()
        // Middle (SMA 20) — dotted
        ctx.strokeStyle = 'rgba(59,130,246,0.4)'
        ctx.lineWidth = 1
        ctx.setLineDash([3, 3])
        ctx.beginPath()
        started = false
        for (let i = 0; i < n; i++) { const v = bb.mid[i]; if (v == null) continue; const x = padL + (i + 0.5) * slotW; if (!started) { ctx.moveTo(x, toY(v)); started = true } else ctx.lineTo(x, toY(v)) }
        ctx.stroke()
        ctx.setLineDash([])
      }
    }

    // ── RTH Reversals (LOD/HOD arrows + level lines) ──────────────────
    if (showReversals) {
      const rev = computeReversals(bars)
      // LOD high line (green) — from LOD bar to end
      if (rev.lodLine != null && rev.lodLine >= lo && rev.lodLine <= hi) {
        const y = toY(rev.lodLine)
        ctx.strokeStyle = 'rgba(25,180,25,0.7)'
        ctx.lineWidth = 1.5
        ctx.setLineDash([])
        const startX = padL + (rev.lodLineStart + 0.5) * slotW
        ctx.beginPath(); ctx.moveTo(startX, y); ctx.lineTo(W - padR, y); ctx.stroke()
      }
      // HOD low line (purple) — from HOD bar to end
      if (rev.hodLine != null && rev.hodLine >= lo && rev.hodLine <= hi) {
        const y = toY(rev.hodLine)
        ctx.strokeStyle = 'rgba(75,55,175,0.7)'
        ctx.lineWidth = 1.5
        ctx.setLineDash([])
        const startX = padL + (rev.hodLineStart + 0.5) * slotW
        ctx.beginPath(); ctx.moveTo(startX, y); ctx.lineTo(W - padR, y); ctx.stroke()
      }
      // Arrows — large, prominent, easy to spot
      for (const arrow of rev.arrows) {
        const cx = padL + (arrow.idx + 0.5) * slotW
        const b = bars[arrow.idx]
        if (arrow.dir === 'up') {
          // Green arrow up below the low
          const ay = toY(b.l) + 6
          ctx.fillStyle = 'rgba(25,180,25,1)'
          ctx.beginPath()
          ctx.moveTo(cx, ay - 12)
          ctx.lineTo(cx - 6, ay)
          ctx.lineTo(cx + 6, ay)
          ctx.closePath()
          ctx.fill()
        } else {
          // Purple arrow down above the high
          const ay = toY(b.h) - 6
          ctx.fillStyle = 'rgba(75,55,175,1)'
          ctx.beginPath()
          ctx.moveTo(cx, ay + 12)
          ctx.lineTo(cx - 6, ay)
          ctx.lineTo(cx + 6, ay)
          ctx.closePath()
          ctx.fill()
        }
      }
    }

    // ── Previous Day Close line ─────────────────────────────────────────
    if (prevDayClose != null && prevDayClose > 0 && prevDayClose >= lo && prevDayClose <= hi) {
      const pcy = toY(prevDayClose)
      ctx.strokeStyle = '#60a5fa'
      ctx.lineWidth = 1.5
      ctx.setLineDash([8, 4])
      ctx.beginPath(); ctx.moveTo(padL, pcy); ctx.lineTo(W - padR, pcy); ctx.stroke()
      ctx.setLineDash([])
      ctx.font = `bold 8px ${T.font}`
      ctx.fillStyle = '#60a5fa'
      ctx.textAlign = 'right'
      ctx.fillText('PDC', W - padR - 2, pcy - 3)
    }
    // ── Previous Day High ───────────────────────────────────────────────
    if (prevDayHigh != null && prevDayHigh > 0 && prevDayHigh >= lo && prevDayHigh <= hi) {
      const phy = toY(prevDayHigh)
      ctx.strokeStyle = 'rgba(34,197,94,0.6)'
      ctx.lineWidth = 1
      ctx.setLineDash([4, 4])
      ctx.beginPath(); ctx.moveTo(padL, phy); ctx.lineTo(W - padR, phy); ctx.stroke()
      ctx.setLineDash([])
      ctx.font = `bold 7px ${T.font}`
      ctx.fillStyle = 'rgba(34,197,94,0.7)'
      ctx.textAlign = 'right'
      ctx.fillText('PDH', W - padR - 2, phy - 2)
    }
    // ── Previous Day Low ────────────────────────────────────────────────
    if (prevDayLow != null && prevDayLow > 0 && prevDayLow >= lo && prevDayLow <= hi) {
      const ply = toY(prevDayLow)
      ctx.strokeStyle = 'rgba(239,68,68,0.6)'
      ctx.lineWidth = 1
      ctx.setLineDash([4, 4])
      ctx.beginPath(); ctx.moveTo(padL, ply); ctx.lineTo(W - padR, ply); ctx.stroke()
      ctx.setLineDash([])
      ctx.font = `bold 7px ${T.font}`
      ctx.fillStyle = 'rgba(239,68,68,0.7)'
      ctx.textAlign = 'right'
      ctx.fillText('PDL', W - padR - 2, ply + 8)
    }

    // Live price line — read from ref so this effect isn't re-triggered on every tick
    const _lp = livePriceRef.current
    if (_lp != null && _lp > 0) {
      const ly = toY(_lp)
      ctx.strokeStyle = T.liveLine
      ctx.lineWidth = 1
      ctx.setLineDash([3, 3])
      ctx.beginPath(); ctx.moveTo(padL, ly); ctx.lineTo(W - padR, ly); ctx.stroke()
      ctx.setLineDash([])
      // Price tag
      ctx.fillStyle = T.liveLine
      ctx.fillRect(W - padR, ly - 7, 50, 14)
      ctx.fillStyle = '#0a0f18'
      ctx.font = `bold 9px ${T.font}`
      ctx.textAlign = 'left'
      const dec = priceRange < 5 ? 3 : priceRange < 50 ? 2 : priceRange < 500 ? 1 : 0
      ctx.fillText(_lp.toFixed(dec), W - padR + 3, ly + 3)
    }

    // Time labels (4 evenly spaced)
    ctx.font = `8px ${T.font}`
    ctx.fillStyle = T.axisText
    ctx.textAlign = 'center'
    const step = Math.max(1, Math.floor(n / 4))
    for (let i = 0; i < n; i += step) {
      const b = bars[i]
      const cx = padL + (i + 0.5) * slotW
      const d = new Date(b.t)
      if (Number.isNaN(d.getTime())) continue
      const timeStr = label === '1D'
        ? `${d.getMonth() + 1}/${d.getDate()}`
        : `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`
      ctx.fillText(timeStr, cx, H - 4)
    }

    // Crosshair
    if (hover && hover.bar) {
      const hx = hover.x, hy = hover.y
      ctx.strokeStyle = T.crosshair
      ctx.lineWidth = 0.5
      ctx.setLineDash([2, 2])
      ctx.beginPath(); ctx.moveTo(hx, padT); ctx.lineTo(hx, H - padB); ctx.stroke()
      ctx.beginPath(); ctx.moveTo(padL, hy); ctx.lineTo(W - padR, hy); ctx.stroke()
      ctx.setLineDash([])
    }
  }, [bars, size, hover, label, showEma5, showEma9, showEma12, showEma21, showEma200, showRipsterCloud, showMtfCloud, showSR, srBars, prevDayClose, prevDayHigh, prevDayLow, showStdDev, showBollinger, showReversals, showFab4, fab4High, fab4Low, showVwap])

  const handleMouseMove = useCallback((e: React.MouseEvent) => {
    const rect = e.currentTarget.getBoundingClientRect()
    const x = e.clientX - rect.left
    const y = e.clientY - rect.top
    const padL = 2, padR = 52
    const chartW = size.w - padL - padR
    const n = bars.length
    if (n === 0) return
    const slotW = chartW / n
    const idx = Math.max(0, Math.min(n - 1, Math.floor((x - padL) / slotW)))
    setHover({ x, y, bar: bars[idx] })
  }, [bars, size])

  const lastBar = bars.length > 0 ? bars[bars.length - 1] : null
  const prevClose = bars.length > 1 ? bars[bars.length - 2].c : null
  const change = lastBar && prevClose ? lastBar.c - prevClose : null
  const changePct = change != null && prevClose ? (change / prevClose) * 100 : null

  return (
    <div style={{
      display: 'flex', flexDirection: 'column',
      background: '#0b1120', border: `1px solid #1e293b`, borderRadius: 8,
      overflow: 'hidden', minHeight: 0, flex: 1,
      boxShadow: '0 4px 20px rgba(0,0,0,0.4)',
    }}>
      {/* Header — matches .health-page .ph exactly */}
      <div style={{
        display: 'flex', alignItems: 'center', justifyContent: 'space-between',
        padding: '3px 8px', 
        background: 'linear-gradient(135deg, #0d1525 0%, #111827 100%)',
        borderBottom: '1px solid #1e293b44', flexShrink: 0,
      }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
          <span style={{ fontSize: 10, fontWeight: 700, color: '#c9a84c', fontFamily: T.font, letterSpacing: '0.8px', textTransform: 'uppercase' }}>{label}</span>
          {lastBar && (
            <span style={{ fontSize: 9, color: T.dim, fontFamily: T.font }}>
              O {lastBar.o.toFixed(2)}  H {lastBar.h.toFixed(2)}  L {lastBar.l.toFixed(2)}  C {lastBar.c.toFixed(2)}
            </span>
          )}
        </div>
        {change != null && changePct != null && (
          <span style={{ fontSize: 9, fontWeight: 700, color: change >= 0 ? T.upBody : T.dnBody, fontFamily: T.font }}>
            {change >= 0 ? '+' : ''}{change.toFixed(2)} ({changePct >= 0 ? '+' : ''}{changePct.toFixed(2)}%)
          </span>
        )}
      </div>
      {/* Hover OHLC */}
      {hover?.bar && (
        <div style={{
          position: 'absolute', top: 26, left: 8, fontSize: 9, fontFamily: T.font,
          color: T.dim, display: 'flex', gap: 8, zIndex: 2, pointerEvents: 'none',
        }}>
          <span>{new Date(hover.bar.t).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })}</span>
          <span>O <span style={{ color: T.text }}>{hover.bar.o.toFixed(2)}</span></span>
          <span>H <span style={{ color: T.upBody }}>{hover.bar.h.toFixed(2)}</span></span>
          <span>L <span style={{ color: T.dnBody }}>{hover.bar.l.toFixed(2)}</span></span>
          <span>C <span style={{ color: hover.bar.c >= hover.bar.o ? T.upBody : T.dnBody }}>{hover.bar.c.toFixed(2)}</span></span>
        </div>
      )}
      {/* Canvas */}
      <div ref={containerRef} style={{ flex: 1, minHeight: 0, position: 'relative' }}
        onMouseMove={handleMouseMove}
        onMouseLeave={() => setHover(null)}
      >
        <canvas ref={canvasRef} style={{ display: 'block', width: '100%', height: '100%' }} />
      </div>

      {/* ── Veera Moxy V2 Lower Panel ──────────────────────────────────────── */}
      {vmiData && vmiData.length > 0 && (
        <VmiPanel vmiData={vmiData} width={size.w} barCount={bars.length} />
      )}
    </div>
  )
}

// ── Main Page ─────────────────────────────────────────────────────────────────
export function ChartsPage() {
  const { scannable } = useInstruments()
  const defaultSymbols = ['ES', 'SPX', 'NQ', 'SPY', 'QQQ', 'VIX', 'IWM']
  const symbols = scannable.length > 0 ? scannable.map(i => i.symbol) : defaultSymbols
  const [symbol, setSymbol] = useState('ES')
  const [data, setData] = useState<Record<string, BarsMultiTfEntry>>({})
  const [livePrice, setLivePrice] = useState<number | null>(null)
  const [selectedTFs, setSelectedTFs] = useState<string[]>(DEFAULT_TF_KEYS)
  const [showEma5, setShowEma5] = useState(false)
  const [showEma9, setShowEma9] = useState(false)
  const [showEma12, setShowEma12] = useState(false)
  const [showEma21, setShowEma21] = useState(false)
  const [showEma200, setShowEma200] = useState(false)
  const [showRipsterCloud, setShowRipsterCloud] = useState(false)
  const [showMtfCloud, setShowMtfCloud] = useState(false)
  const [showSR, setShowSR] = useState(false)
  const [showPrevClose, setShowPrevClose] = useState(false)
  const [showStdDev, setShowStdDev] = useState(false)
  const [showBollinger, setShowBollinger] = useState(false)
  const [showReversals, setShowReversals] = useState(false)
  const [showFab4, setShowFab4] = useState(false)
  const [showLivePrice, setShowLivePrice] = useState(false)
  const [showVwap, setShowVwap] = useState(false)
  const [showVmi, setShowVmi] = useState(false)
  const [vmiData, setVmiData] = useState<Record<string, import('../services/api').MoxyBar[]>>({})
  // Why the chart is empty, when it is. Null while data is flowing.
  const [availability, setAvailability] = useState<Availability | null>(null)
  const wsRef = useRef<WebSocket | null>(null)

  // Initial fetch + periodic refresh as fallback
  // fetchAll — stable ref so overlay toggles don't restart the WebSocket
  const fetchAllRef = useRef<() => Promise<void>>(async () => {})

  const fetchAll = useCallback(async () => {
    try {
      // Fetch each timeframe with its own bar limit for optimal candle size
      const results: Record<string, BarsMultiTfEntry> = {}
      const activeTFs = ALL_TIMEFRAMES.filter(tf => selectedTFs.includes(tf.key))
      // Always fetch 4H bars for SR zone computation (zones are always based on 4H)
      const tfsToFetch = [...activeTFs]
      if (showSR && !tfsToFetch.some(tf => tf.key === '4h')) {
        const tf4h = ALL_TIMEFRAMES.find(tf => tf.key === '4h')
        if (tf4h) tfsToFetch.push(tf4h)
      }
      // Capture the backend's explanation for emptiness. Without this the user
      // cannot tell "no broker connected" from "account not subscribed" from
      // "still warming" — all three used to render as an identical blank chart.
      let availability: Availability | null = null
      await Promise.all(tfsToFetch.map(async tf => {
        try {
          const res = await getBarsMulti(symbol, tf.key, tf.maxBars)
          if (res?.availability) availability = res.availability as Availability
          const entry = res.timeframes?.[tf.key]
          if (entry) results[tf.key] = entry
        } catch { /* skip failed TF */ }
      }))
      setData(results)
      const anyBars = Object.values(results).some(e => (e?.candles?.length ?? 0) > 0)
      setAvailability(anyBars ? null : availability)
      const bars1m = results['1m']?.candles
      if (bars1m && bars1m.length > 0) {
        setLivePrice(bars1m[bars1m.length - 1].c)
      }

      // Fetch VMI data for all active timeframes when VMI is enabled
      if (showVmi) {
        const { getMoxyData } = await import('../services/api')
        const vmiResults: Record<string, import('../services/api').MoxyBar[]> = {}
        const tfMap: Record<string, string> = {
          '2m': '2 mins', '5m': '5 mins', '10m': '10 mins', '30m': '30 mins',
          '1m': '1 min', '15m': '15 mins', '1h': '1 hour',
        }
        await Promise.all(
          activeTFs.map(async tf => {
            try {
              const ibkrTf = tfMap[tf.key] || tf.fetch
              const res = await getMoxyData(symbol, ibkrTf, 200)
              if (res?.bars?.length) vmiResults[tf.key] = res.bars
            } catch { /* skip failed TF */ }
          })
        )
        setVmiData(vmiResults)
      }
    } catch { /* keep old data */ }
  }, [symbol, selectedTFs, showSR, showVmi])

  // Keep the ref in sync so the WS handler always calls the latest version
  // without the WS useEffect needing fetchAll in its dependency array.
  useEffect(() => { fetchAllRef.current = fetchAll }, [fetchAll])

  // WebSocket for event-driven tick updates.
  // Depends ONLY on symbol so overlay toggles never restart the socket.
  // Open only while the page is visible; reopens and refetches on return (KIRO-06).
  useActivePageEffect(() => {
    fetchAllRef.current() // initial load

    const proto = window.location.protocol === 'https:' ? 'wss:' : 'ws:'
    const wsUrl = `${proto}//${window.location.host}/ws/bars`
    const ws = new WebSocket(wsUrl)
    wsRef.current = ws
    let lastFullFetch = Date.now()

    ws.onopen = () => {
      ws.send(JSON.stringify({ symbol }))
    }
    ws.onmessage = (event) => {
      try {
        const msg = JSON.parse(event.data)
        if (msg.live_price != null) setLivePrice(msg.live_price)
        // Full bar refresh — debounce to max once per 5 seconds
        if (msg.type === 'bars' && Date.now() - lastFullFetch > 5000) {
          lastFullFetch = Date.now()
          fetchAllRef.current()
        }
      } catch { /* ignore parse errors */ }
    }
    ws.onclose = () => { wsRef.current = null }

    // Fallback polling every 30s in case WS drops
    const fallback = setInterval(() => fetchAllRef.current(), 30000)

    return () => {
      clearInterval(fallback)
      ws.close()
      wsRef.current = null
    }
  }, [symbol])  // ← only symbol here — overlay toggles no longer restart the WS

  return (
    <div style={{
      display: 'flex', flexDirection: 'column', height: 'calc(100vh - 4px)',
      color: T.text, fontFamily: T.font,
      overflow: 'hidden',
    }}>
      <AppPageHeader title="Charts" environment="">
        {/* Instrument selector — prominent buttons */}
        <div style={{ display: 'flex', gap: 3 }}>
          {symbols.map(s => (
            <button
              key={s}
              type="button"
              onClick={() => setSymbol(s)}
              style={{
                padding: '4px 11px', borderRadius: 5, fontSize: 11, fontWeight: 800,
                fontFamily: T.font, letterSpacing: '0.4px', cursor: 'pointer',
                transition: 'all 0.15s',
                border: s === symbol ? '1px solid #c9a84c55' : '1px solid #1e293b',
                background: s === symbol ? 'rgba(201,168,76,0.14)' : 'transparent',
                color: s === symbol ? '#c9a84c' : '#94a3b8',
              }}
            >
              {s}
            </button>
          ))}
        </div>
        {livePrice != null && (
          <span style={{ fontSize: 12, fontWeight: 800, color: T.liveLine, fontFamily: T.font, marginLeft: 8 }}>
            {symbol} {livePrice.toFixed(2)}
          </span>
        )}
        {/* Overlay toggles */}
        <div style={{ display: 'flex', gap: 3, marginLeft: 12, padding: '2px 6px', background: 'rgba(15,23,42,0.6)', borderRadius: 6, border: '1px solid #1e293b' }}>
          <button type="button" onClick={() => setShowEma5(v => !v)} style={{ padding: '3px 8px', borderRadius: 4, fontSize: 9, fontWeight: 700, fontFamily: T.font, cursor: 'pointer', transition: 'all 0.12s', border: showEma5 ? '1px solid rgba(132,204,22,0.4)' : '1px solid transparent', background: showEma5 ? 'rgba(132,204,22,0.1)' : 'transparent', color: showEma5 ? '#84cc16' : '#475569' }}>EMA 5</button>
          <button type="button" onClick={() => setShowEma9(v => !v)} style={{ padding: '3px 8px', borderRadius: 4, fontSize: 9, fontWeight: 700, fontFamily: T.font, cursor: 'pointer', transition: 'all 0.12s', border: showEma9 ? '1px solid rgba(34,211,238,0.4)' : '1px solid transparent', background: showEma9 ? 'rgba(34,211,238,0.1)' : 'transparent', color: showEma9 ? '#22d3ee' : '#475569' }}>EMA 9</button>
          <button type="button" onClick={() => setShowEma12(v => !v)} style={{ padding: '3px 8px', borderRadius: 4, fontSize: 9, fontWeight: 700, fontFamily: T.font, cursor: 'pointer', transition: 'all 0.12s', border: showEma12 ? '1px solid rgba(232,121,249,0.4)' : '1px solid transparent', background: showEma12 ? 'rgba(232,121,249,0.1)' : 'transparent', color: showEma12 ? '#e879f9' : '#475569' }}>EMA 12</button>
          <button type="button" onClick={() => setShowEma21(v => !v)} style={{ padding: '3px 8px', borderRadius: 4, fontSize: 9, fontWeight: 700, fontFamily: T.font, cursor: 'pointer', transition: 'all 0.12s', border: showEma21 ? '1px solid rgba(255,255,255,0.4)' : '1px solid transparent', background: showEma21 ? 'rgba(255,255,255,0.1)' : 'transparent', color: showEma21 ? '#ffffff' : '#475569' }}>EMA 21</button>
          <button type="button" onClick={() => setShowEma200(v => !v)} style={{ padding: '3px 8px', borderRadius: 4, fontSize: 9, fontWeight: 700, fontFamily: T.font, cursor: 'pointer', transition: 'all 0.12s', border: showEma200 ? '1px solid rgba(245,158,11,0.4)' : '1px solid transparent', background: showEma200 ? 'rgba(245,158,11,0.1)' : 'transparent', color: showEma200 ? '#f59e0b' : '#475569' }}>EMA 200</button>
          <button type="button" onClick={() => setShowRipsterCloud(v => !v)} style={{ padding: '3px 8px', borderRadius: 4, fontSize: 9, fontWeight: 700, fontFamily: T.font, cursor: 'pointer', transition: 'all 0.12s', border: showRipsterCloud ? '1px solid rgba(34,197,94,0.4)' : '1px solid transparent', background: showRipsterCloud ? 'rgba(34,197,94,0.1)' : 'transparent', color: showRipsterCloud ? '#4ade80' : '#475569' }}>Cloud</button>
          <button type="button" onClick={() => setShowMtfCloud(v => !v)} style={{ padding: '3px 8px', borderRadius: 4, fontSize: 9, fontWeight: 700, fontFamily: T.font, cursor: 'pointer', transition: 'all 0.12s', border: showMtfCloud ? '1px solid rgba(96,165,250,0.4)' : '1px solid transparent', background: showMtfCloud ? 'rgba(96,165,250,0.1)' : 'transparent', color: showMtfCloud ? '#60a5fa' : '#475569' }}>MTF</button>
          <span style={{ width: 1, background: '#1e293b', margin: '2px 2px' }} />
          <button type="button" onClick={() => setShowVwap(v => !v)} style={{ padding: '3px 8px', borderRadius: 4, fontSize: 9, fontWeight: 700, fontFamily: T.font, cursor: 'pointer', transition: 'all 0.12s', border: showVwap ? '1px solid rgba(251,191,36,0.4)' : '1px solid transparent', background: showVwap ? 'rgba(251,191,36,0.1)' : 'transparent', color: showVwap ? '#fbbf24' : '#475569' }}>VWAP</button>
          <span style={{ width: 1, background: '#1e293b', margin: '2px 2px' }} />
          <button type="button" onClick={() => setShowSR(v => !v)} style={{ padding: '3px 8px', borderRadius: 4, fontSize: 9, fontWeight: 700, fontFamily: T.font, cursor: 'pointer', transition: 'all 0.12s', border: showSR ? '1px solid rgba(201,168,76,0.4)' : '1px solid transparent', background: showSR ? 'rgba(201,168,76,0.1)' : 'transparent', color: showSR ? '#c9a84c' : '#475569' }}>S/R</button>
          <button type="button" onClick={() => setShowPrevClose(v => !v)} style={{ padding: '3px 8px', borderRadius: 4, fontSize: 9, fontWeight: 700, fontFamily: T.font, cursor: 'pointer', transition: 'all 0.12s', border: showPrevClose ? '1px solid rgba(96,165,250,0.4)' : '1px solid transparent', background: showPrevClose ? 'rgba(96,165,250,0.1)' : 'transparent', color: showPrevClose ? '#60a5fa' : '#475569' }}>PDC / PDHL</button>
          <button type="button" onClick={() => setShowStdDev(v => !v)} style={{ padding: '3px 8px', borderRadius: 4, fontSize: 9, fontWeight: 700, fontFamily: T.font, cursor: 'pointer', transition: 'all 0.12s', border: showStdDev ? '1px solid rgba(168,85,247,0.4)' : '1px solid transparent', background: showStdDev ? 'rgba(168,85,247,0.1)' : 'transparent', color: showStdDev ? '#a855f7' : '#475569' }}>StdDev</button>
          <button type="button" onClick={() => setShowBollinger(v => !v)} style={{ padding: '3px 8px', borderRadius: 4, fontSize: 9, fontWeight: 700, fontFamily: T.font, cursor: 'pointer', transition: 'all 0.12s', border: showBollinger ? '1px solid rgba(59,130,246,0.4)' : '1px solid transparent', background: showBollinger ? 'rgba(59,130,246,0.1)' : 'transparent', color: showBollinger ? '#3b82f6' : '#475569' }}>BB</button>
          <button type="button" onClick={() => setShowReversals(v => !v)} style={{ padding: '3px 8px', borderRadius: 4, fontSize: 9, fontWeight: 700, fontFamily: T.font, cursor: 'pointer', transition: 'all 0.12s', border: showReversals ? '1px solid rgba(25,180,25,0.4)' : '1px solid transparent', background: showReversals ? 'rgba(25,180,25,0.1)' : 'transparent', color: showReversals ? '#19b419' : '#475569' }}>Rev</button>
          <button type="button" onClick={() => setShowFab4(v => !v)} style={{ padding: '3px 8px', borderRadius: 4, fontSize: 9, fontWeight: 700, fontFamily: T.font, cursor: 'pointer', transition: 'all 0.12s', border: showFab4 ? '1px solid rgba(0,210,210,0.4)' : '1px solid transparent', background: showFab4 ? 'rgba(0,210,210,0.1)' : 'transparent', color: showFab4 ? '#00d2d2' : '#475569' }}>Fab4</button>
          <span style={{ width: 1, background: '#1e293b', margin: '2px 2px' }} />
          <button type="button" onClick={() => setShowLivePrice(v => !v)} style={{ padding: '3px 8px', borderRadius: 4, fontSize: 9, fontWeight: 700, fontFamily: T.font, cursor: 'pointer', transition: 'all 0.12s', border: showLivePrice ? '1px solid rgba(201,168,76,0.4)' : '1px solid transparent', background: showLivePrice ? 'rgba(201,168,76,0.1)' : 'transparent', color: showLivePrice ? '#c9a84c' : '#475569' }}>Live Price</button>
          <span style={{ width: 1, background: '#1e293b', margin: '2px 2px' }} />
          <button type="button" onClick={() => setShowVmi(v => !v)} style={{ padding: '3px 8px', borderRadius: 4, fontSize: 9, fontWeight: 700, fontFamily: T.font, cursor: 'pointer', transition: 'all 0.12s', border: showVmi ? '1px solid rgba(0,188,212,0.5)' : '1px solid transparent', background: showVmi ? 'rgba(0,188,212,0.12)' : 'transparent', color: showVmi ? '#00bcd4' : '#475569' }}>VMI</button>
        </div>
        {/* Timeframe selector */}
        <div style={{ display: 'flex', gap: 2, marginLeft: 8, padding: '2px 5px', background: 'rgba(15,23,42,0.6)', borderRadius: 6, border: '1px solid #1e293b' }}>
          {ALL_TIMEFRAMES.map(tf => {
            const active = selectedTFs.includes(tf.key)
            return (
              <button key={tf.key} type="button" onClick={() => {
                if (active && selectedTFs.length <= 1) return // keep at least 1
                if (!active && selectedTFs.length >= 6) return // max 6
                setSelectedTFs(prev => active ? prev.filter(k => k !== tf.key) : [...prev, tf.key].sort((a, b) => ALL_TIMEFRAMES.findIndex(t => t.key === a) - ALL_TIMEFRAMES.findIndex(t => t.key === b)))
              }} style={{
                padding: '2px 6px', borderRadius: 3, fontSize: 8, fontWeight: 700,
                fontFamily: T.font, cursor: 'pointer', transition: 'all 0.12s',
                border: active ? '1px solid #c9a84c44' : '1px solid transparent',
                background: active ? 'rgba(201,168,76,0.1)' : 'transparent',
                color: active ? '#c9a84c' : '#334155',
              }}>{tf.label}</button>
            )
          })}
        </div>
      </AppPageHeader>

      {/* Why the charts are empty, when they are. Renders nothing otherwise. */}
      {availability ? (
        <div style={{ padding: '4px 6px 0' }}>
          <DataAvailabilityBanner availability={availability} />
        </div>
      ) : null}

      {/* Chart grid — always 6 panels (3×2) */}
      <div style={{
        flex: 1, display: 'grid',
        gridTemplateColumns: '1fr 1fr 1fr',
        gridTemplateRows: '1fr 1fr',
        gap: 5, padding: '4px 6px 6px',
        minHeight: 0,
      }}>
        {ALL_TIMEFRAMES.filter(tf => selectedTFs.includes(tf.key)).slice(0, 6).map((tf) => {
          const entry = data[tf.key]
          // Pass raw bars only — no synthetic live bar appended here.
          // The synthetic bar was recreated on every WS tick (~1-2s), giving
          // bars a new array reference every render, which triggered a full
          // canvas wipe+redraw on every tick causing visible flicker.
          // The live price is already drawn as a horizontal line inside
          // CandleChart via the livePrice prop — no extra bar needed.
          const bars: Bar[] = entry?.candles || []
          // Previous day close/high/low from 1D bars (second-to-last daily bar)
          const dailyBars = data['1d']?.candles || []
          const prevDay = showPrevClose && dailyBars.length >= 2 ? dailyBars[dailyBars.length - 2] : null
          const pdc = prevDay ? prevDay.c : null
          const pdh = prevDay ? prevDay.h : null
          const pdl = prevDay ? prevDay.l : null
          // Fab4 zone — computed from yesterday's closing zone + EMA 21
          let f4High: number | null = null
          let f4Low: number | null = null
          if (showFab4 && dailyBars.length >= 2) {
            const ydBar = dailyBars[dailyBars.length - 2] // yesterday's daily bar
            // Use yesterday's close as center, with a tight range
            // Last 45 min ≈ close ± 15% of daily range (approximation)
            const range = ydBar.h - ydBar.l
            const closeZone = range * 0.15
            f4High = ydBar.c + closeZone
            f4Low = ydBar.c - closeZone
            // Include EMA 21 of daily closes
            const dailyEma21 = computeEma(dailyBars.slice(0, dailyBars.length - 1), 21)
            const e21 = dailyEma21[dailyEma21.length - 1]
            if (e21 != null) { f4High = Math.max(f4High, e21); f4Low = Math.min(f4Low, e21) }
          }
          return (
            <CandleChart
              key={tf.key}
              bars={bars}
              label={tf.label}
              livePrice={showLivePrice ? livePrice : null}
              showEma21={showEma21}
              showEma5={showEma5}
              showEma9={showEma9}
              showEma12={showEma12}
              showEma200={showEma200}
              showRipsterCloud={showRipsterCloud}
              showMtfCloud={showMtfCloud}
              showSR={showSR}
              srBars={data['4h']?.candles || []}
              prevDayClose={pdc}
              prevDayHigh={pdh}
              prevDayLow={pdl}
              showStdDev={showStdDev}
              showBollinger={showBollinger}
              showReversals={showReversals}
              showFab4={showFab4}
              fab4High={f4High}
              fab4Low={f4Low}
              showVwap={showVwap}
              vmiData={showVmi ? (vmiData[tf.key] || null) : null}
            />
          )
        })}
      </div>
    </div>
  )
}

export default ChartsPage
