/**
 * AiPostmortemModal — 🧠 AI Trade Postmortem  (v3 — elite grade)
 *
 * Two tabs:
 *   📊 ANALYSIS — verdict, entry/exit grades, chart-based advice, lessons
 *   🎬 CHARTS   — instrument chart + VIX, precise entry/exit/ideal markers
 *
 * Chart fixes:
 *   - Uses index prices (SPX ~7400) not option premiums ($4.00) for markers
 *   - Uses buy_execution.filled_at (actual fill) not created_at (signal time)
 *   - Uses live bar_cache for recent trades where historical DB is stale
 *   - Always shows the traded instrument (SPX/ES/SPY/QQQ/NQ) + VIX
 *   - Precise timestamps with seconds on entry/exit markers
 *   - Ideal entry zone (cyan ▲) and max potential line (purple)
 */
import { useEffect, useRef, useState } from 'react'
import { getTradePostmortem, getTradeTheatre } from '../../services/api'

// ── Design tokens ─────────────────────────────────────────────────────────────
const T = {
  bgPage: '#0a0f1e', bgDeep: '#060c18', bgPanel: '#0f1829', bgCard: '#0c1525',
  border: '#1a2540', gold: '#c9a84c', amber: '#f59e0b',
  green: '#4ade80', cyan: '#22d3ee', red: '#f87171', purple: '#a78bfa',
  muted: '#94a3b8', dim: '#64748b', txt: '#e2e8f0',
  font: "'SF Mono','Fira Code','Consolas',monospace",
  sans: "-apple-system,BlinkMacSystemFont,'Segoe UI',sans-serif",
}

// ── Bar type ──────────────────────────────────────────────────────────────────
interface Bar {
  t: string; t_label?: string
  o: number; h: number; l: number; c: number; v: number
  ema5?: number | null; ema9?: number | null; ema12?: number | null
  ema21?: number | null; ema200?: number | null; vwap?: number | null
  is_entry?: boolean; is_exit?: boolean; is_ideal_entry?: boolean
}

// ── Elite candlestick chart ───────────────────────────────────────────────────
function CandlestickChart({
  bars, width, height, overlays, title, accent,
  entryIndexPrice, exitIndexPrice, idealEntryPrice, idealExitPrice,
  entryLabel, exitLabel, fab4Zone, strategyStudies,
}: {
  bars: Bar[]; width: number; height: number
  overlays?: Array<{ key: keyof Bar; color: string }>
  title?: string; accent?: string
  entryIndexPrice?: number | null
  exitIndexPrice?: number | null
  idealEntryPrice?: number | null
  idealExitPrice?: number | null
  entryLabel?: string
  exitLabel?: string
  fab4Zone?: { box_high: number; box_low: number } | null
  strategyStudies?: any
}) {
  const ref = useRef<HTMLCanvasElement | null>(null)

  useEffect(() => {
    const canvas = ref.current
    if (!canvas || bars.length === 0) return
    const dpr = window.devicePixelRatio || 1
    canvas.width = width * dpr; canvas.height = height * dpr
    canvas.style.width = `${width}px`; canvas.style.height = `${height}px`
    const ctx = canvas.getContext('2d')!
    ctx.scale(dpr, dpr)

    ctx.fillStyle = T.bgDeep; ctx.fillRect(0, 0, width, height)

    // ── Price range ───────────────────────────────────────────────────────
    const allP: number[] = []
    bars.forEach(b => { if (isFinite(b.h)) allP.push(b.h); if (isFinite(b.l)) allP.push(b.l) })
    if (overlays) bars.forEach(b => overlays.forEach(o => { const v = b[o.key]; if (typeof v === 'number' && isFinite(v) && v > 0) allP.push(v) }))
    if (entryIndexPrice && isFinite(entryIndexPrice) && entryIndexPrice > 1) allP.push(entryIndexPrice)
    if (exitIndexPrice  && isFinite(exitIndexPrice)  && exitIndexPrice  > 1) allP.push(exitIndexPrice)
    if (idealEntryPrice && isFinite(idealEntryPrice) && idealEntryPrice > 1) allP.push(idealEntryPrice)
    if (idealExitPrice  && isFinite(idealExitPrice)  && idealExitPrice  > 1) allP.push(idealExitPrice)
    if (fab4Zone?.box_high) allP.push(fab4Zone.box_high)
    if (fab4Zone?.box_low)  allP.push(fab4Zone.box_low)
    if (allP.length === 0) return

    const minP = Math.min(...allP), maxP = Math.max(...allP)
    const range = maxP - minP || 1
    // Extra top padding for flag labels
    const padT = 36, padB = 28, padL = 52, padR = 52
    const yMin = minP - range * 0.06
    const yMax = maxP + range * 0.14  // more top room for flags
    const plotW = width - padL - padR
    const plotH = height - padT - padB
    const barW = plotW / Math.max(bars.length, 1)
    const candleW = Math.max(2, barW * 0.65)
    const ty = (p: number) => padT + (1 - (p - yMin) / (yMax - yMin)) * plotH

    // ── Grid ──────────────────────────────────────────────────────────────
    ctx.strokeStyle = T.border; ctx.lineWidth = 0.4
    for (let i = 0; i <= 5; i++) {
      const y = padT + plotH * i / 5
      ctx.beginPath(); ctx.moveTo(padL, y); ctx.lineTo(padL + plotW, y); ctx.stroke()
      const p = yMax - (yMax - yMin) * i / 5
      // Left axis
      ctx.fillStyle = T.dim; ctx.font = `9px ${T.font}`; ctx.textAlign = 'right'
      ctx.fillText(p.toFixed(1), padL - 4, y + 3)
      // Right axis
      ctx.textAlign = 'left'
      ctx.fillText(p.toFixed(1), padL + plotW + 4, y + 3)
    }

    // ── FAB4 Zone — filled teal rectangle (yesterday's last 45-min box) ──
    if (fab4Zone && fab4Zone.box_high > 1 && fab4Zone.box_low > 1) {
      const zoneTop = ty(fab4Zone.box_high)
      const zoneBot = ty(fab4Zone.box_low)
      const zoneH   = Math.max(1, zoneBot - zoneTop)
      // Solid teal fill — matches ThinkorSwim FAB4 zone color
      ctx.fillStyle = 'rgba(0,180,160,0.22)'
      ctx.fillRect(padL, zoneTop, plotW, zoneH)
      // Top border — solid teal
      ctx.strokeStyle = '#00c8b8'; ctx.lineWidth = 1.5; ctx.setLineDash([])
      ctx.beginPath(); ctx.moveTo(padL, zoneTop); ctx.lineTo(padL + plotW, zoneTop); ctx.stroke()
      // Bottom border — solid teal
      ctx.beginPath(); ctx.moveTo(padL, zoneBot); ctx.lineTo(padL + plotW, zoneBot); ctx.stroke()
      // Right-side price labels
      ctx.fillStyle = '#00c8b8'; ctx.font = `bold 8px ${T.font}`; ctx.textAlign = 'left'
      ctx.fillText(fab4Zone.box_high.toFixed(1), padL + plotW + 2, zoneTop + 3)
      ctx.fillText(fab4Zone.box_low.toFixed(1),  padL + plotW + 2, zoneBot + 3)
      // "FAB4" label inside the zone on the left
      if (zoneH > 14) {
        ctx.fillStyle = 'rgba(0,200,180,0.7)'; ctx.font = `bold 9px ${T.font}`; ctx.textAlign = 'left'
        ctx.fillText('FAB4', padL + 4, zoneTop + zoneH / 2 + 3)
      }
    }

    // ── Horizontal price levels (thin, subtle) ────────────────────────────
    const hlines: Array<{ price: number; color: string; label: string }> = []
    if (entryIndexPrice && entryIndexPrice > 1)
      hlines.push({ price: entryIndexPrice, color: T.gold,   label: `${entryIndexPrice.toFixed(2)}` })
    if (exitIndexPrice && exitIndexPrice > 1 && exitIndexPrice !== entryIndexPrice)
      hlines.push({ price: exitIndexPrice,  color: T.green,  label: `${exitIndexPrice.toFixed(2)}` })
    if (idealEntryPrice && idealEntryPrice > 1 && Math.abs(idealEntryPrice - (entryIndexPrice ?? 0)) > 0.1)
      hlines.push({ price: idealEntryPrice, color: T.cyan,   label: `${idealEntryPrice.toFixed(2)}` })
    if (idealExitPrice && idealExitPrice > 1 && Math.abs(idealExitPrice - (exitIndexPrice ?? 0)) > 0.1)
      hlines.push({ price: idealExitPrice,  color: '#a78bfa', label: `${idealExitPrice.toFixed(2)}` })

    hlines.forEach(({ price, color, label }) => {
      const y = ty(price)
      if (y < padT || y > padT + plotH) return
      ctx.strokeStyle = color; ctx.lineWidth = 0.8; ctx.setLineDash([4, 4])
      ctx.globalAlpha = 0.5
      ctx.beginPath(); ctx.moveTo(padL, y); ctx.lineTo(padL + plotW, y); ctx.stroke()
      ctx.setLineDash([]); ctx.globalAlpha = 1
      // Price label on right axis — use a colored badge
      ctx.fillStyle = color + 'cc'; ctx.font = `bold 8px ${T.font}`; ctx.textAlign = 'left'
      ctx.fillText(label, padL + plotW + 4, y + 3)
    })

    // ── Overlay lines ─────────────────────────────────────────────────────
    if (overlays) overlays.forEach(o => {
      ctx.strokeStyle = o.color; ctx.lineWidth = 1.2; ctx.beginPath()
      let started = false
      bars.forEach((b, i) => {
        const v = b[o.key]
        if (typeof v !== 'number' || !isFinite(v) || v <= 0) return
        const x = padL + barW * i + barW / 2, y = ty(v)
        if (!started) { ctx.moveTo(x, y); started = true } else ctx.lineTo(x, y)
      })
      ctx.stroke()
    })

    // ── Strategy Studies: Bollinger Bands + VWAP (computed from raw bars) ──
    if (strategyStudies?.studies) {
      const hasBB = strategyStudies.studies.some((s: any) => s.type === 'bollinger')
      const hasVwap = strategyStudies.studies.some((s: any) => s.type === 'vwap')
      const hasCloud = strategyStudies.studies.some((s: any) => s.type === 'ema_cloud')

      // Extra EMA lines not in pre-computed bar data (e.g., EMA34, EMA50, EMA8, EMA13)
      const precomputedPeriods = new Set([5, 9, 12, 21, 200])
      const extraEmas = strategyStudies.studies.filter((s: any) => s.type === 'ema' && !precomputedPeriods.has(s.period))
      extraEmas.forEach((study: any) => {
        const period = study.period
        if (!period || period <= 0 || bars.length < period) return
        const k = 2 / (period + 1)
        const emaVals: number[] = []
        let ema = 0
        bars.forEach((b, i) => {
          if (i === 0) { ema = b.c }
          else { ema = b.c * k + ema * (1 - k) }
          emaVals.push(ema)
        })
        ctx.strokeStyle = study.color || '#94a3b8'; ctx.lineWidth = 1.5; ctx.setLineDash([]); ctx.beginPath()
        let started = false
        for (let i = Math.max(0, period - 1); i < bars.length; i++) {
          const x = padL + barW * i + barW / 2
          if (!started) { ctx.moveTo(x, ty(emaVals[i])); started = true }
          else ctx.lineTo(x, ty(emaVals[i]))
        }
        ctx.stroke()
      })

      // Bollinger Bands (20 SMA ± 2σ)
      if (hasBB && bars.length >= 20) {
        const period = 20, mult = 2
        const upper: number[] = [], lower: number[] = [], mid: number[] = []
        for (let i = 0; i < bars.length; i++) {
          if (i < period - 1) { upper.push(0); lower.push(0); mid.push(0); continue }
          let sum = 0
          for (let j = i - period + 1; j <= i; j++) sum += bars[j].c
          const sma = sum / period
          let sumSq = 0
          for (let j = i - period + 1; j <= i; j++) sumSq += (bars[j].c - sma) ** 2
          const std = Math.sqrt(sumSq / period)
          mid.push(sma); upper.push(sma + std * mult); lower.push(sma - std * mult)
        }
        // Draw BB fill
        ctx.fillStyle = 'rgba(59, 130, 246, 0.08)'
        ctx.beginPath()
        let fillStarted = false
        for (let i = period - 1; i < bars.length; i++) {
          const x = padL + barW * i + barW / 2
          if (!fillStarted) { ctx.moveTo(x, ty(upper[i])); fillStarted = true }
          else ctx.lineTo(x, ty(upper[i]))
        }
        for (let i = bars.length - 1; i >= period - 1; i--) {
          const x = padL + barW * i + barW / 2
          ctx.lineTo(x, ty(lower[i]))
        }
        ctx.closePath(); ctx.fill()
        // Draw BB lines
        ctx.strokeStyle = '#3b82f6'; ctx.lineWidth = 1; ctx.setLineDash([3, 2])
        ctx.beginPath(); let s1 = false
        for (let i = period - 1; i < bars.length; i++) { const x = padL + barW * i + barW / 2; if (!s1) { ctx.moveTo(x, ty(upper[i])); s1 = true } else ctx.lineTo(x, ty(upper[i])) }
        ctx.stroke()
        ctx.beginPath(); s1 = false
        for (let i = period - 1; i < bars.length; i++) { const x = padL + barW * i + barW / 2; if (!s1) { ctx.moveTo(x, ty(lower[i])); s1 = true } else ctx.lineTo(x, ty(lower[i])) }
        ctx.stroke()
        // Mid line (SMA)
        ctx.strokeStyle = '#3b82f666'; ctx.lineWidth = 1; ctx.setLineDash([])
        ctx.beginPath(); s1 = false
        for (let i = period - 1; i < bars.length; i++) { const x = padL + barW * i + barW / 2; if (!s1) { ctx.moveTo(x, ty(mid[i])); s1 = true } else ctx.lineTo(x, ty(mid[i])) }
        ctx.stroke()
        ctx.setLineDash([])
      }

      // VWAP
      if (hasVwap) {
        let cumTPV = 0, cumV = 0
        ctx.strokeStyle = '#fbbf24'; ctx.lineWidth = 1.5; ctx.setLineDash([]); ctx.beginPath()
        let vStarted = false
        bars.forEach((b, i) => {
          const tp = (b.h + b.l + b.c) / 3
          const vol = Math.max(b.h - b.l, 0.01)
          cumTPV += tp * vol; cumV += vol
          const vwapVal = cumV > 0 ? cumTPV / cumV : 0
          if (vwapVal > 0) {
            const x = padL + barW * i + barW / 2
            if (!vStarted) { ctx.moveTo(x, ty(vwapVal)); vStarted = true }
            else ctx.lineTo(x, ty(vwapVal))
          }
        })
        ctx.stroke()
      }

      // EMA Cloud (shaded fill between two EMAs) — render ALL clouds
      if (hasCloud) {
        const cloudStudies = strategyStudies.studies.filter((s: any) => s.type === 'ema_cloud')
        cloudStudies.forEach((cloudStudy: any) => {
          const pA = cloudStudy.period_a, pB = cloudStudy.period_b
          if (!pA || !pB) return
          const kA = 2 / (pA + 1), kB = 2 / (pB + 1)
          const emaA: number[] = [], emaB: number[] = []
          let eA = 0, eB = 0
          bars.forEach((b, i) => {
            if (i === 0) { eA = b.c; eB = b.c }
            else { eA = b.c * kA + eA * (1 - kA); eB = b.c * kB + eB * (1 - kB) }
            emaA.push(eA); emaB.push(eB)
          })
          if (bars.length > pB) {
            const startI = Math.max(pA, pB)
            for (let seg = startI; seg < bars.length; seg++) {
              const bullish = emaA[seg] >= emaB[seg]
              ctx.fillStyle = bullish ? 'rgba(34,197,94,0.12)' : 'rgba(239,68,68,0.12)'
              const x = padL + barW * seg + barW / 2
              const yTop = ty(Math.max(emaA[seg], emaB[seg]))
              const yBot = ty(Math.min(emaA[seg], emaB[seg]))
              ctx.fillRect(x - barW / 2, yTop, barW, Math.max(1, yBot - yTop))
            }
            // Draw the cloud edge lines
            ctx.strokeStyle = 'rgba(34,197,94,0.5)'; ctx.lineWidth = 1; ctx.setLineDash([]); ctx.beginPath()
            let ls = false
            for (let i = startI; i < bars.length; i++) { const x = padL + barW * i + barW / 2; if (!ls) { ctx.moveTo(x, ty(emaA[i])); ls = true } else ctx.lineTo(x, ty(emaA[i])) }
            ctx.stroke()
            ctx.strokeStyle = 'rgba(239,68,68,0.5)'; ctx.beginPath(); ls = false
            for (let i = startI; i < bars.length; i++) { const x = padL + barW * i + barW / 2; if (!ls) { ctx.moveTo(x, ty(emaB[i])); ls = true } else ctx.lineTo(x, ty(emaB[i])) }
            ctx.stroke()
          }
        })
      }

      // ORB Zone (Opening Range Box) — breakout/breakdown strategies
      const orbStudy = strategyStudies.studies.find((s: any) => s.type === 'orb_zone')
      if (orbStudy && bars.length > 3) {
        const orMinutes = orbStudy.or_minutes || 5
        // Find the entry bar index
        const entryIdx = bars.findIndex(b => b.is_entry)
        // ORB = high/low of the first N bars (or first N minutes approximated by bar count)
        // For 2-min chart: 5min ORB = first ~3 bars; 45min ORB = first ~23 bars
        const barsPerOrb = Math.max(1, Math.ceil(orMinutes / 2)) // 2-min chart assumption
        const orbBars = bars.slice(0, Math.min(barsPerOrb, entryIdx > 0 ? entryIdx : barsPerOrb))
        if (orbBars.length > 0) {
          const orbHigh = Math.max(...orbBars.map(b => b.h))
          const orbLow = Math.min(...orbBars.map(b => b.l))
          // Draw ORB zone box
          const y1 = ty(orbHigh), y2 = ty(orbLow)
          const xStart = padL
          const xEnd = padL + barW * bars.length
          // Filled zone
          ctx.fillStyle = 'rgba(6, 182, 212, 0.10)'
          ctx.fillRect(xStart, y1, xEnd - xStart, y2 - y1)
          // Border lines
          ctx.strokeStyle = '#06b6d4'; ctx.lineWidth = 1.5; ctx.setLineDash([4, 3])
          ctx.beginPath(); ctx.moveTo(xStart, y1); ctx.lineTo(xEnd, y1); ctx.stroke()
          ctx.beginPath(); ctx.moveTo(xStart, y2); ctx.lineTo(xEnd, y2); ctx.stroke()
          ctx.setLineDash([])
          // Label
          ctx.fillStyle = '#06b6d4'; ctx.font = `bold 9px ${T.font}`; ctx.textAlign = 'left'
          ctx.fillText(`ORB ${orMinutes}m`, xStart + 4, y1 - 3)
        }
      }

      // Previous Day Level (horizontal line at prev day high/low)
      const prevDayStudy = strategyStudies.studies.find((s: any) => s.type === 'prev_day_level')
      if (prevDayStudy && bars.length > 5) {
        // Find prev day boundary: look for a date change in bar timestamps
        let prevDayHigh = 0, prevDayLow = Infinity
        const entryIdx = bars.findIndex(b => b.is_entry)
        // Use bars before entry as "previous session" approximation
        const prevBars = bars.slice(0, Math.max(3, entryIdx > 5 ? 5 : 3))
        if (prevBars.length > 0) {
          prevDayHigh = Math.max(...prevBars.map(b => b.h))
          prevDayLow = Math.min(...prevBars.map(b => b.l))
          const xStart = padL, xEnd = padL + barW * bars.length
          // Draw prev day high
          ctx.strokeStyle = '#f59e0b'; ctx.lineWidth = 1; ctx.setLineDash([6, 3])
          ctx.beginPath(); ctx.moveTo(xStart, ty(prevDayHigh)); ctx.lineTo(xEnd, ty(prevDayHigh)); ctx.stroke()
          ctx.beginPath(); ctx.moveTo(xStart, ty(prevDayLow)); ctx.lineTo(xEnd, ty(prevDayLow)); ctx.stroke()
          ctx.setLineDash([])
          // Labels
          ctx.fillStyle = '#f59e0b'; ctx.font = `bold 8px ${T.font}`; ctx.textAlign = 'right'
          ctx.fillText('PDH', xEnd - 4, ty(prevDayHigh) - 3)
          ctx.fillText('PDL', xEnd - 4, ty(prevDayLow) + 10)
        }
      }
    }

    // ── Candles ───────────────────────────────────────────────────────────
    bars.forEach((b, i) => {
      const x = padL + barW * i + barW / 2
      const isUp = b.c >= b.o
      ctx.strokeStyle = isUp ? T.green : T.red
      ctx.fillStyle   = isUp ? T.green : T.red
      ctx.lineWidth = 1
      ctx.beginPath(); ctx.moveTo(x, ty(b.h)); ctx.lineTo(x, ty(b.l)); ctx.stroke()
      const bodyTop = ty(Math.max(b.o, b.c)), bodyBot = ty(Math.min(b.o, b.c))
      ctx.fillRect(x - candleW / 2, bodyTop, candleW, Math.max(1.5, bodyBot - bodyTop))
    })

    // ── Markers — drawn AFTER candles so they're always on top ───────────
    // Collect all markers first so we can handle same-bar collisions
    type Marker = { x: number; barIdx: number; type: 'entry' | 'exit' | 'ideal_entry'; bar: Bar }
    const markers: Marker[] = []
    bars.forEach((b, i) => {
      const x = padL + barW * i + barW / 2
      if (b.is_entry)       markers.push({ x, barIdx: i, type: 'entry',       bar: b })
      if (b.is_exit)        markers.push({ x, barIdx: i, type: 'exit',        bar: b })
      if (b.is_ideal_entry) markers.push({ x, barIdx: i, type: 'ideal_entry', bar: b })
    })

    // Draw each marker
    markers.forEach((m, mi) => {
      const { x, bar } = m
      // Offset x slightly if multiple markers on same bar
      const sameBar = markers.filter(o => o.barIdx === m.barIdx && o.type !== 'ideal_entry')
      const offsetIdx = sameBar.indexOf(m)
      // Wider offset for same-bar entry+exit so flags don't overlap
      const xOff = (sameBar.length > 1)
        ? x + (offsetIdx - (sameBar.length - 1) / 2) * Math.max(barW * 0.6, 12)
        : x

      if (m.type === 'entry') {
        // ── Gold vertical line ──
        ctx.strokeStyle = `${T.gold}88`; ctx.lineWidth = 1.2; ctx.setLineDash([5, 3])
        ctx.beginPath(); ctx.moveTo(xOff, padT + 18); ctx.lineTo(xOff, padT + plotH); ctx.stroke()
        ctx.setLineDash([])
        // ── Gold filled circle at bar close ──
        const cy = ty(bar.c)
        ctx.fillStyle = T.gold
        ctx.beginPath(); ctx.arc(xOff, cy, 5, 0, Math.PI * 2); ctx.fill()
        ctx.fillStyle = T.bgDeep; ctx.font = `bold 6px ${T.font}`; ctx.textAlign = 'center'
        ctx.fillText('IN', xOff, cy + 2)
        // ── Flag label at top ──
        const label = bar.t_label ? bar.t_label.replace(' ET', '') : 'Entry'
        ctx.font = `bold 7px ${T.font}`
        const lw = ctx.measureText(label).width + 10
        const flagX = Math.max(padL + lw / 2 + 2, Math.min(padL + plotW - lw / 2 - 2, xOff))
        const flagY = padT + 2
        ctx.fillStyle = T.gold
        ctx.beginPath(); ctx.roundRect(flagX - lw / 2, flagY, lw, 12, 3); ctx.fill()
        ctx.fillStyle = T.bgDeep; ctx.font = `bold 7px ${T.font}`; ctx.textAlign = 'center'
        ctx.fillText(label, flagX, flagY + 9)
        // Connector
        ctx.strokeStyle = `${T.gold}66`; ctx.lineWidth = 1; ctx.setLineDash([2, 2])
        ctx.beginPath(); ctx.moveTo(xOff, flagY + 12); ctx.lineTo(xOff, cy - 6); ctx.stroke()
        ctx.setLineDash([])

      } else if (m.type === 'exit') {
        const exitColor = (exitIndexPrice && entryIndexPrice && exitIndexPrice > entryIndexPrice) ? T.green : T.red
        // ── Colored vertical line ──
        ctx.strokeStyle = `${exitColor}88`; ctx.lineWidth = 1.2; ctx.setLineDash([5, 3])
        ctx.beginPath(); ctx.moveTo(xOff, padT + 18); ctx.lineTo(xOff, padT + plotH); ctx.stroke()
        ctx.setLineDash([])
        // ── Diamond at bar close ──
        const cy = ty(bar.c)
        const ds = 6
        ctx.fillStyle = exitColor
        ctx.beginPath()
        ctx.moveTo(xOff, cy - ds); ctx.lineTo(xOff + ds, cy)
        ctx.lineTo(xOff, cy + ds); ctx.lineTo(xOff - ds, cy)
        ctx.closePath(); ctx.fill()
        ctx.fillStyle = T.bgDeep; ctx.font = `bold 6px ${T.font}`; ctx.textAlign = 'center'
        ctx.fillText('OUT', xOff, cy + 2)
        // ── Flag label at top ──
        const label = bar.t_label ? bar.t_label.replace(' ET', '') : 'Exit'
        ctx.font = `bold 7px ${T.font}`
        const lw = ctx.measureText(label).width + 10
        const flagX = Math.max(padL + lw / 2 + 2, Math.min(padL + plotW - lw / 2 - 2, xOff))
        const flagY = padT + 2
        ctx.fillStyle = exitColor
        ctx.beginPath(); ctx.roundRect(flagX - lw / 2, flagY, lw, 12, 3); ctx.fill()
        ctx.fillStyle = T.bgDeep; ctx.font = `bold 7px ${T.font}`; ctx.textAlign = 'center'
        ctx.fillText(label, flagX, flagY + 9)
        ctx.strokeStyle = `${exitColor}66`; ctx.lineWidth = 1; ctx.setLineDash([2, 2])
        ctx.beginPath(); ctx.moveTo(xOff, flagY + 12); ctx.lineTo(xOff, cy - 7); ctx.stroke()
        ctx.setLineDash([])

      } else if (m.type === 'ideal_entry') {
        // ── Cyan downward arrow ABOVE the bar (pointing down = "enter here") ──
        // Draw above the bar so it never gets clipped by padB
        const barTopY = ty(bar.h) - 6   // just above the wick
        const arrowTip = barTopY - 2    // tip points down toward the bar
        const arrowBase = barTopY - 16  // base is above

        ctx.fillStyle = T.cyan
        // Downward arrow (pointing toward the bar)
        ctx.beginPath()
        ctx.moveTo(xOff, arrowTip)           // tip (bottom)
        ctx.lineTo(xOff + 6, arrowBase + 6)  // right shoulder
        ctx.lineTo(xOff + 3, arrowBase + 6)  // right notch
        ctx.lineTo(xOff + 3, arrowBase)      // right top
        ctx.lineTo(xOff - 3, arrowBase)      // left top
        ctx.lineTo(xOff - 3, arrowBase + 6)  // left notch
        ctx.lineTo(xOff - 6, arrowBase + 6)  // left shoulder
        ctx.closePath(); ctx.fill()

        // "IDEAL" label above the arrow
        ctx.fillStyle = T.cyan; ctx.font = `bold 7px ${T.font}`; ctx.textAlign = 'center'
        ctx.fillText('IDEAL', xOff, arrowBase - 2)

        // Subtle vertical line from arrow to bar
        ctx.strokeStyle = T.cyan; ctx.lineWidth = 0.8; ctx.setLineDash([2, 3])
        ctx.globalAlpha = 0.4
        ctx.beginPath(); ctx.moveTo(xOff, arrowTip + 2); ctx.lineTo(xOff, ty(bar.h)); ctx.stroke()
        ctx.setLineDash([]); ctx.globalAlpha = 1
      }
    })

    // ── Title ─────────────────────────────────────────────────────────────
    if (title) {
      ctx.fillStyle = accent || T.gold; ctx.font = `bold 10px ${T.font}`; ctx.textAlign = 'left'
      ctx.fillText(title, padL, 11)
    }
  }, [bars, width, height, overlays, title, accent, entryIndexPrice, exitIndexPrice, idealEntryPrice, idealExitPrice, entryLabel, exitLabel, fab4Zone])

  return <canvas ref={ref} style={{ display: 'block' }} />
}

function StatusPill({ label, status }: { label: string; status: 'pass' | 'fail' | 'na' | 'block' | 'ok' | 'disabled' }) {
  const cfg = {
    pass:     { bg: `${T.green}22`,  fg: T.green,  icon: '✓' },
    fail:     { bg: `${T.red}22`,    fg: T.red,    icon: '✗' },
    na:       { bg: T.bgDeep,        fg: T.dim,    icon: '–' },
    ok:       { bg: `${T.green}22`,  fg: T.green,  icon: '✓' },
    block:    { bg: `${T.red}22`,    fg: T.red,    icon: '⛔' },
    disabled: { bg: T.bgDeep,        fg: T.dim,    icon: '○' },
  }[status]
  return (
    <div style={{ background: cfg.bg, border: `1px solid ${cfg.fg}33`, borderRadius: 5, padding: '3px 7px', display: 'flex', alignItems: 'center', gap: 5, fontSize: 9, fontFamily: T.font }}>
      <span style={{ color: cfg.fg, fontWeight: 800 }}>{cfg.icon}</span>
      <span style={{ color: T.txt }}>{label}</span>
    </div>
  )
}

function tc(tone: string) {
  if (tone === 'good' || tone === 'green') return T.green
  if (tone === 'warn' || tone === 'amber') return T.amber
  if (tone === 'bad' || tone === 'red') return T.red
  if (tone === 'cyan') return T.cyan
  if (tone === 'purple') return T.purple
  return T.muted
}

function GradeCircle({ grade, color, size = 44 }: { grade: string; color: string; size?: number }) {
  const c = tc(color)
  return (
    <div style={{ width: size, height: size, borderRadius: '50%', border: `2px solid ${c}`, background: `${c}18`, display: 'flex', alignItems: 'center', justifyContent: 'center', fontSize: size * 0.38, fontWeight: 800, color: c, fontFamily: T.font, flexShrink: 0 }}>
      {grade}
    </div>
  )
}

function SectionHeader({ icon, label }: { icon: string; label: string }) {
  return (
    <div style={{ display: 'flex', alignItems: 'center', gap: 6, marginBottom: 7 }}>
      <span style={{ fontSize: 11 }}>{icon}</span>
      <span style={{ fontSize: 9, fontWeight: 800, color: T.gold, letterSpacing: 1.8, textTransform: 'uppercase', fontFamily: T.font }}>
        {label}
      </span>
      <div style={{ flex: 1, height: 1, background: `${T.gold}22`, marginLeft: 4 }} />
    </div>
  )
}

// ── Responsive chart wrapper — measures container and fills it ────────────────
function ResponsiveChart({
  bars, height, overlays, accent,
  entryIndexPrice, exitIndexPrice, idealEntryPrice, idealExitPrice,
  entryLabel, exitLabel, fab4Zone, strategyStudies,
}: Omit<Parameters<typeof CandlestickChart>[0], 'width'>) {
  const containerRef = useRef<HTMLDivElement>(null)
  const [w, setW] = useState(860)
  useEffect(() => {
    const el = containerRef.current
    if (!el) return
    const obs = new ResizeObserver(entries => {
      const entry = entries[0]
      if (entry) setW(Math.floor(entry.contentRect.width))
    })
    obs.observe(el)
    setW(Math.floor(el.getBoundingClientRect().width))
    return () => obs.disconnect()
  }, [])
  return (
    <div ref={containerRef} style={{ width: '100%' }}>
      <CandlestickChart
        bars={bars} width={w} height={height}
        overlays={overlays} accent={accent}
        entryIndexPrice={entryIndexPrice} exitIndexPrice={exitIndexPrice}
        idealEntryPrice={idealEntryPrice} idealExitPrice={idealExitPrice}
        entryLabel={entryLabel} exitLabel={exitLabel}
        fab4Zone={fab4Zone} strategyStudies={strategyStudies}
      />
    </div>
  )
}

// ── Main modal ────────────────────────────────────────────────────────────────
export function AiPostmortemModal({
  tradeId, tradeLabel, onClose,
}: {
  tradeId: string; tradeLabel?: string; onClose: () => void
}) {
  const [tab, setTab] = useState<'analysis' | 'charts'>('charts')
  const [pm, setPm] = useState<any>(null)
  const [th, setTh] = useState<any>(null)
  const [pmLoading, setPmLoading] = useState(true)
  const [thLoading, setThLoading] = useState(true)
  const [pmErr, setPmErr] = useState('')
  const [thErr, setThErr] = useState('')

  useEffect(() => {
    let cancelled = false
    setPmLoading(true); setThLoading(true)
    getTradePostmortem(tradeId)
      .then(d => { if (!cancelled) { if (d?.error) setPmErr(d.error); else setPm(d); setPmLoading(false) } })
      .catch(e => { if (!cancelled) { setPmErr(String(e)); setPmLoading(false) } })
    getTradeTheatre(tradeId)
      .then(d => { if (!cancelled) { if (d?.error) setThErr(d.error); else setTh(d); setThLoading(false) } })
      .catch(e => { if (!cancelled) { setThErr(String(e)); setThLoading(false) } })
    return () => { cancelled = true }
  }, [tradeId])

  useEffect(() => {
    const h = (e: KeyboardEvent) => { if (e.key === 'Escape') onClose() }
    window.addEventListener('keydown', h); return () => window.removeEventListener('keydown', h)
  }, [onClose])

  const verdict = pm?.verdict
  const metrics = pm?.metrics || {}
  const entryA = pm?.entry_analysis || {}
  const exitA = pm?.exit_analysis || {}
  const advice = th?.advice || []
  const fwd = th?.forward_outcome || {}
  const fwdColor = (fwd.max_favorable_pct ?? 0) >= 0.07 ? T.green : T.red
  const underlying = th?.underlying || 'SPX'

  const TAB = (active: boolean): React.CSSProperties => ({
    padding: '6px 18px', borderRadius: '6px 6px 0 0', fontSize: 11, fontWeight: 700,
    cursor: 'pointer', fontFamily: T.font, border: 'none',
    background: active ? T.bgPanel : 'transparent',
    color: active ? T.gold : T.muted,
    borderBottom: active ? `2px solid ${T.gold}` : `2px solid transparent`,
  })

  return (
    <div style={{ position: 'fixed', inset: 0, background: 'rgba(0,0,0,0.92)', zIndex: 9999, display: 'flex', alignItems: 'center', justifyContent: 'center', padding: 10, backdropFilter: 'blur(8px)' }}
      onClick={e => { if (e.target === e.currentTarget) onClose() }}>
      <div style={{ background: T.bgPage, border: `1px solid ${T.gold}55`, borderRadius: 14, width: '98vw', maxWidth: 1380, maxHeight: '96vh', overflow: 'hidden', display: 'flex', flexDirection: 'column', boxShadow: `0 32px 100px rgba(0,0,0,0.9), 0 0 0 1px ${T.gold}22` }}>

        {/* Header */}
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', padding: '10px 16px', borderBottom: `1px solid ${T.border}`, background: T.bgDeep, flexShrink: 0 }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
            <span style={{ fontSize: 22 }}>🧠</span>
            <div>
              <div style={{ fontSize: 13, fontWeight: 800, color: T.gold, letterSpacing: 0.5 }}>AI POSTMORTEM</div>
              <div style={{ fontSize: 10, color: T.muted, marginTop: 1, fontFamily: T.font }}>{tradeLabel || tradeId}</div>
            </div>
            {th && !thLoading && (
              <div style={{ marginLeft: 8, display: 'flex', gap: 6, fontSize: 9, fontFamily: T.font }}>
                <span style={{ background: `${T.gold}22`, border: `1px solid ${T.gold}44`, borderRadius: 4, padding: '2px 7px', color: T.gold }}>{underlying}</span>
                {th.fill_time && <span style={{ background: T.bgPanel, border: `1px solid ${T.border}`, borderRadius: 4, padding: '2px 7px', color: T.muted }}>IN {th.fill_time}</span>}
                {th.exit_time && <span style={{ background: T.bgPanel, border: `1px solid ${T.border}`, borderRadius: 4, padding: '2px 7px', color: T.muted }}>OUT {th.exit_time}</span>}
              </div>
            )}
          </div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
            <button style={TAB(tab === 'charts')} onClick={() => setTab('charts')}>🎬 CHARTS</button>
            <button style={TAB(tab === 'analysis')} onClick={() => setTab('analysis')}>📊 ANALYSIS</button>
            <button onClick={onClose} style={{ background: T.bgPanel, border: `1px solid ${T.border}`, borderRadius: 6, color: T.muted, padding: '5px 12px', fontSize: 11, fontWeight: 700, cursor: 'pointer', fontFamily: T.font, marginLeft: 4 }}>✕ ESC</button>
          </div>
        </div>

        {/* Body */}
        <div style={{ overflow: 'auto', flex: 1 }}>

          {/* ══ CHARTS TAB ══════════════════════════════════════════════════ */}
          {tab === 'charts' && (
            <div style={{ padding: '12px 14px' }}>
              {thLoading && (
                <div style={{ padding: 60, textAlign: 'center', color: T.muted }}>
                  <div style={{ fontSize: 32, color: T.gold, marginBottom: 12 }}>🎬</div>
                  <div style={{ fontSize: 12 }}>Reconstructing the moment…</div>
                  <div style={{ fontSize: 10, color: T.dim, marginTop: 6 }}>Loading {underlying} chart + VIX</div>
                </div>
              )}
              {thErr && <div style={{ background: '#1a0808', border: `1px solid ${T.red}44`, borderRadius: 8, padding: 14, color: T.red, fontSize: 11 }}>✗ {thErr}</div>}

              {th && !thLoading && (
                <div style={{ display: 'grid', gridTemplateColumns: '1fr 252px', gap: 12 }}>

                  {/* Left: charts */}
                  <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>

                    {/* Legend strip */}
                    <div style={{ display: 'flex', gap: 14, padding: '5px 10px', background: T.bgPanel, borderRadius: 6, fontSize: 9, fontFamily: T.font, alignItems: 'center', flexWrap: 'wrap' }}>
                      <span style={{ color: T.gold, fontWeight: 700 }}>● IN</span>
                      <span style={{ color: T.green, fontWeight: 700 }}>◆ OUT</span>
                      <span style={{ color: T.cyan, fontWeight: 700 }}>▼ IDEAL</span>
                      <span style={{ color: '#a78bfa', fontWeight: 700 }}>- - MAX</span>
                      <span style={{ color: T.dim }}>|</span>
                      {/* Strategy studies legend — dynamic based on scanner */}
                      {th.strategy_studies?.studies?.filter((s: any) => s.type === 'ema').map((s: any) => (
                        <span key={`ema${s.period}`} style={{ color: s.color, fontWeight: 700 }}>━ EMA{s.period}</span>
                      )) || (
                        <>
                          <span style={{ color: '#ffffff' }}>━ EMA21</span>
                          <span style={{ color: T.red }}>━ EMA200</span>
                        </>
                      )}
                      {th.strategy_studies?.studies?.some((s: any) => s.type === 'ema_cloud') && (
                        <span style={{ color: '#22c55e', fontWeight: 700 }}>▓ Cloud</span>
                      )}
                      {th.strategy_studies?.studies?.some((s: any) => s.type === 'bollinger') && (
                        <span style={{ color: '#3b82f6', fontWeight: 700 }}>⊏⊐ BB(20,2σ)</span>
                      )}
                      {th.strategy_studies?.studies?.some((s: any) => s.type === 'vwap') && (
                        <span style={{ color: '#fbbf24', fontWeight: 700 }}>━ VWAP</span>
                      )}
                      <span style={{ color: '#00d4c8' }}>▬ FAB4</span>
                      {/* Strategy signal description */}
                      {th.strategy_studies?.signal_description && (
                        <span style={{ color: T.gold, fontWeight: 600, marginLeft: 6, fontSize: 8, background: `${T.gold}15`, padding: '1px 6px', borderRadius: 3 }}>
                          ⚡ {th.strategy_studies.signal_description}
                        </span>
                      )}
                      {th.option_pnl_actual_pct != null && (
                        <span style={{ marginLeft: 'auto', color: th.option_pnl_actual_pct >= 25 ? T.green : T.amber, fontWeight: 700, fontFamily: T.font }}>
                          P&L {th.option_pnl_actual_pct >= 0 ? '+' : ''}{th.option_pnl_actual_pct?.toFixed(0)}%
                          {th.option_pnl_ideal_pct != null && <span style={{ color: T.dim }}> · max +{th.option_pnl_ideal_pct?.toFixed(0)}%</span>}
                        </span>
                      )}
                    </div>

                    {/* ── PRIMARY: 2-min chart — big, clean, all markers ── */}
                    <div style={{ background: T.bgPanel, border: `1px solid ${T.gold}33`, borderRadius: 10, padding: '10px 10px 6px', boxShadow: `0 2px 20px rgba(0,0,0,0.5)` }}>
                      <ResponsiveChart
                        bars={(th.instrument_2m?.length ?? 0) > 0 ? th.instrument_2m : (th.instrument_5m || [])}
                        height={460}
                        accent={T.gold}
                        entryIndexPrice={th.entry_index_price}
                        exitIndexPrice={th.exit_index_price}
                        idealEntryPrice={th.ideal_entry_index_price}
                        idealExitPrice={th.ideal_exit_index_price}
                        entryLabel={th.fill_time}
                        exitLabel={th.exit_time}
                        fab4Zone={
                          // Only show FAB4 for manual trades or strategies that don't have their own studies
                          (!th.strategy_studies?.scanner_display_name) ? th.fab4_zone : null
                        }
                        strategyStudies={th.strategy_studies}
                        overlays={
                          th.strategy_studies?.studies
                            ?.filter((s: any) => s.type === 'ema')
                            .map((s: any) => ({ key: `ema${s.period}` as keyof Bar, color: s.color }))
                          || [
                            { key: 'ema21' as keyof Bar, color: '#ffffff' },
                            { key: 'ema200' as keyof Bar, color: T.red },
                          ]
                        }
                      />
                      <div style={{ display: 'flex', gap: 10, padding: '4px 2px 0', fontSize: 9, fontFamily: T.font, color: T.dim, flexWrap: 'wrap' }}>
                        <span style={{ color: T.gold, fontWeight: 700 }}>{underlying} {(th.instrument_2m?.length ?? 0) > 0 ? '2-MIN' : '5-MIN'}</span>
                        {/* Strategy name badge */}
                        {th.strategy_studies?.scanner_display_name && (
                          <span style={{ background: `${T.gold}18`, border: `1px solid ${T.gold}33`, borderRadius: 4, padding: '1px 7px', color: T.gold, fontWeight: 700, fontSize: 9 }}>
                            ⚡ {th.strategy_studies.scanner_display_name}
                          </span>
                        )}
                        {/* Dynamic study labels */}
                        {th.strategy_studies?.studies?.filter((s: any) => s.type === 'ema').map((s: any) => (
                          <span key={`lbl-ema${s.period}`} style={{ color: s.color }}>━ EMA{s.period}</span>
                        )) || (
                          <>
                            <span style={{ color: '#ffffff' }}>━ EMA21</span>
                            <span style={{ color: T.red }}>━ EMA200</span>
                          </>
                        )}
                        {th.fab4_zone?.box_high && <span style={{ color: '#00d4c8' }}>▬ FAB4 zone</span>}
                        {th.entry_index_price && <span style={{ marginLeft: 'auto', color: T.gold }}>{th.entry_index_price?.toFixed(2)}</span>}
                        {th.exit_index_price  && <span style={{ color: T.green }}>→ {th.exit_index_price?.toFixed(2)}</span>}
                        {th.ideal_entry_index_price && <span style={{ color: T.cyan }}>ideal {th.ideal_entry_index_price?.toFixed(2)}</span>}
                      </div>
                    </div>

                    {/* ── BOTTOM ROW: VIX + ES + NQ — full context ── */}
                    <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr 1fr', gap: 8 }}>

                      {/* VIX */}
                      <div style={{ background: T.bgPanel, border: `1px solid ${T.border}`, borderRadius: 8, padding: '8px 8px 5px' }}>
                        <div style={{ fontSize: 9, color: T.red, fontWeight: 700, letterSpacing: 0.8, textTransform: 'uppercase', marginBottom: 4, fontFamily: T.font }}>VIX · EMA5 / EMA12</div>
                        <CandlestickChart
                          bars={th.vix_5m || []}
                          width={220} height={150}
                          accent={T.red}
                          overlays={[
                            { key: 'ema5',  color: T.cyan },
                            { key: 'ema12', color: T.amber },
                          ]}
                        />
                        <div style={{ display: 'flex', gap: 8, padding: '3px 0 0', fontSize: 9, fontFamily: T.font }}>
                          <span style={{ color: T.cyan }}>━ EMA5</span>
                          <span style={{ color: T.amber }}>━ EMA12</span>
                        </div>
                      </div>

                      {/* ES */}
                      {(th.thumbs?.ES?.length ?? 0) > 0 && (
                        <div style={{ background: T.bgPanel, border: `1px solid ${T.border}`, borderRadius: 8, padding: '8px 8px 5px' }}>
                          <div style={{ fontSize: 9, color: T.muted, fontWeight: 700, letterSpacing: 0.8, textTransform: 'uppercase', marginBottom: 4, fontFamily: T.font }}>ES · FUTURES</div>
                          <CandlestickChart bars={th.thumbs.ES} width={220} height={150} />
                        </div>
                      )}

                      {/* NQ */}
                      {(th.thumbs?.NQ?.length ?? 0) > 0 && (
                        <div style={{ background: T.bgPanel, border: `1px solid ${T.border}`, borderRadius: 8, padding: '8px 8px 5px' }}>
                          <div style={{ fontSize: 9, color: T.muted, fontWeight: 700, letterSpacing: 0.8, textTransform: 'uppercase', marginBottom: 4, fontFamily: T.font }}>NQ · NASDAQ</div>
                          <CandlestickChart bars={th.thumbs.NQ} width={220} height={150} />
                        </div>
                      )}
                    </div>
                  </div>

                  {/* Right: context panel — scrollable */}
                  <div style={{ display: 'flex', flexDirection: 'column', gap: 8, overflowY: 'auto', maxHeight: '90vh' }}>

                    {/* Option P&L summary */}
                    {(th.option_pnl_actual_pct != null || th.option_pnl_ideal_pct != null) && (
                      <div style={{ background: T.bgCard, border: `1px solid ${T.gold}44`, borderRadius: 9, padding: '10px 12px' }}>
                        <div style={{ fontSize: 9, color: T.gold, fontWeight: 700, letterSpacing: 1.2, textTransform: 'uppercase', marginBottom: 8, fontFamily: T.font }}>OPTION P&L</div>
                        {[
                          ['Entry premium', `$${th.option_entry_premium?.toFixed(2) ?? '—'}`, T.muted],
                          ['Exit premium',  `$${th.option_exit_premium?.toFixed(2) ?? '—'}`,  T.muted],
                          ['Actual P&L',    `${th.option_pnl_actual_pct != null ? (th.option_pnl_actual_pct >= 0 ? '+' : '') + th.option_pnl_actual_pct.toFixed(0) + '%' : '—'}`, th.option_pnl_actual_pct != null && th.option_pnl_actual_pct >= 25 ? T.green : T.amber],
                          ['Max potential', `${th.option_pnl_ideal_pct != null ? '+' + th.option_pnl_ideal_pct.toFixed(0) + '%' : '—'}`, T.purple],
                          ['Left on table', th.option_pnl_ideal_pct != null && th.option_pnl_actual_pct != null ? `~${Math.max(0, th.option_pnl_ideal_pct - th.option_pnl_actual_pct).toFixed(0)}%` : '—', T.amber],
                        ].map(([l, v, c]) => (
                          <div key={l as string} style={{ display: 'flex', justifyContent: 'space-between', fontSize: 10, padding: '3px 0', borderBottom: `1px solid ${T.border}22` }}>
                            <span style={{ color: T.dim }}>{l}</span>
                            <span style={{ color: c as string, fontWeight: 700, fontFamily: T.font }}>{v}</span>
                          </div>
                        ))}
                      </div>
                    )}

                    {/* Entry comparison */}
                    {th.ideal_entry_discount_pct != null && (
                      <div style={{ background: T.bgCard, border: `1px solid ${T.cyan}33`, borderRadius: 9, padding: '10px 12px' }}>
                        <div style={{ fontSize: 9, color: T.cyan, fontWeight: 700, letterSpacing: 1.2, textTransform: 'uppercase', marginBottom: 8, fontFamily: T.font }}>ENTRY QUALITY</div>
                        {[
                          ['Actual entry', `${th.entry_index_price?.toFixed(2) ?? '—'}`, T.gold],
                          ['Ideal entry',  `${th.ideal_entry_index_price?.toFixed(2) ?? '—'}`, T.cyan],
                          ['Discount avail', th.ideal_entry_discount_pct > 0 ? `${th.ideal_entry_discount_pct.toFixed(3)}%` : 'Optimal', th.ideal_entry_discount_pct > 0.05 ? T.cyan : T.green],
                        ].map(([l, v, c]) => (
                          <div key={l as string} style={{ display: 'flex', justifyContent: 'space-between', fontSize: 10, padding: '3px 0', borderBottom: `1px solid ${T.border}22` }}>
                            <span style={{ color: T.dim }}>{l}</span>
                            <span style={{ color: c as string, fontWeight: 700, fontFamily: T.font }}>{v}</span>
                          </div>
                        ))}
                      </div>
                    )}

                    {/* Forward outcome */}
                    {Object.keys(fwd).length > 0 && (
                      <div style={{ background: `linear-gradient(135deg,${fwdColor}11,${T.bgDeep})`, border: `1px solid ${fwdColor}44`, borderRadius: 9, padding: '10px 12px' }}>
                        <div style={{ fontSize: 9, color: fwdColor, fontWeight: 700, letterSpacing: 1.2, textTransform: 'uppercase', marginBottom: 8, fontFamily: T.font }}>FORWARD OUTCOME</div>
                        {[
                          ['Max favorable', `+${(fwd.max_favorable_pct ?? 0).toFixed(3)}%`, T.green],
                          ['Max adverse',   `${(fwd.max_adverse_pct ?? 0).toFixed(3)}%`,    T.red],
                          ['30-bar close',  `${(fwd['30bar_close_pct'] ?? 0) >= 0 ? '+' : ''}${(fwd['30bar_close_pct'] ?? 0).toFixed(3)}%`, (fwd['30bar_close_pct'] ?? 0) >= 0 ? T.green : T.red],
                        ].map(([l, v, c]) => (
                          <div key={l as string} style={{ display: 'flex', justifyContent: 'space-between', fontSize: 10, padding: '3px 0' }}>
                            <span style={{ color: T.dim }}>{l}</span>
                            <span style={{ color: c as string, fontWeight: 700, fontFamily: T.font }}>{v}</span>
                          </div>
                        ))}
                      </div>
                    )}

                    {/* Regime */}
                    {th.regime && th.regime !== 'unknown' && (
                      <div style={{ background: T.bgPanel, border: `1px solid ${T.border}`, borderRadius: 9, padding: '10px 12px' }}>
                        <div style={{ fontSize: 9, color: T.gold, fontWeight: 700, letterSpacing: 1.2, textTransform: 'uppercase', marginBottom: 4, fontFamily: T.font }}>REGIME</div>
                        <div style={{ fontSize: 12, color: T.cyan, fontWeight: 700 }}>{th.regime.replace(/_/g, ' ').toUpperCase()}</div>
                      </div>
                    )}

                    {/* Signal Conditions — plain-English Veera Rules */}
                    {th.veera_rules && Object.keys(th.veera_rules).length > 0 && (() => {
                      // Map rule keys to plain-English descriptions
                      const RULE_LABELS: Record<string, { label: string; pass_means: string; fail_means: string }> = {
                        spy_ema:      { label: 'SPY Trend',      pass_means: 'SPY EMA21 > EMA200 — uptrend confirmed',    fail_means: 'SPY EMA21 < EMA200 — downtrend' },
                        vix_ema:      { label: 'VIX Fear',       pass_means: 'VIX EMA5 < EMA12 — fear cooling, bullish',  fail_means: 'VIX EMA5 > EMA12 — fear rising, bearish' },
                        macd:         { label: 'MACD',           pass_means: 'MACD fast > slow — momentum bullish',       fail_means: 'MACD fast < slow — momentum bearish' },
                        ema_slope:    { label: 'EMA21 Slope',    pass_means: 'EMA21 rising — trend accelerating',         fail_means: 'EMA21 falling — trend weakening' },
                        adx_5m:       { label: 'ADX Trend',      pass_means: 'ADX > 20 — strong directional move',        fail_means: 'ADX < 20 — choppy, no clear trend' },
                        vix_21_200:   { label: 'VIX Long-term',  pass_means: 'VIX EMA21 < EMA200 — low-vol regime',       fail_means: 'VIX EMA21 > EMA200 — elevated vol' },
                        stoch_10m:    { label: 'Stochastic',     pass_means: 'Stoch K > D — momentum building',           fail_means: 'Stoch K < D — momentum fading' },
                        es_5_12_10m:  { label: 'ES Futures',     pass_means: 'ES EMA5 > EMA12 — futures bullish',         fail_means: 'ES EMA5 < EMA12 — futures bearish' },
                        nq_5_12_10m:  { label: 'NQ Tech',        pass_means: 'NQ EMA5 > EMA12 — tech sector bullish',     fail_means: 'NQ EMA5 < EMA12 — tech sector bearish' },
                        qqq_5_12_10m: { label: 'QQQ ETF',        pass_means: 'QQQ EMA5 > EMA12 — ETF confirming',         fail_means: 'QQQ EMA5 < EMA12 — ETF not confirming' },
                        vix_12_5_10m: { label: 'VIX 10m',        pass_means: 'VIX EMA12 > EMA5 — fear declining',         fail_means: 'VIX EMA12 < EMA5 — fear building' },
                      }
                      const entries = Object.entries(th.veera_rules).filter(([, v]) => v !== null)
                      const passed = entries.filter(([, v]) => v === true)
                      const failed = entries.filter(([, v]) => v === false)
                      return (
                        <div style={{ background: T.bgPanel, border: `1px solid ${T.border}`, borderRadius: 9, padding: '10px 12px' }}>
                          <div style={{ fontSize: 9, color: T.gold, fontWeight: 700, letterSpacing: 1.2, textTransform: 'uppercase', marginBottom: 8, fontFamily: T.font }}>
                            SIGNAL CONDITIONS
                            <span style={{ marginLeft: 8, color: T.green }}>{passed.length}✓</span>
                            <span style={{ marginLeft: 4, color: T.red }}>{failed.length}✗</span>
                          </div>
                          <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
                            {entries.map(([k, v]) => {
                              const info = RULE_LABELS[k]
                              const isPass = v === true
                              const color = isPass ? T.green : T.red
                              const desc = info ? (isPass ? info.pass_means : info.fail_means) : k
                              return (
                                <div key={k} style={{ display: 'flex', gap: 6, alignItems: 'flex-start', padding: '4px 6px', borderRadius: 5, background: `${color}0d`, border: `1px solid ${color}22` }}>
                                  <span style={{ color, fontWeight: 800, fontSize: 10, flexShrink: 0, marginTop: 1 }}>{isPass ? '✓' : '✗'}</span>
                                  <div>
                                    <span style={{ fontSize: 9, fontWeight: 700, color, fontFamily: T.font }}>{info?.label ?? k}</span>
                                    <span style={{ fontSize: 9, color: T.dim, marginLeft: 6 }}>{desc}</span>
                                  </div>
                                </div>
                              )
                            })}
                          </div>
                        </div>
                      )
                    })()}

                    {/* Strategy Studies — scanner-specific indicator rules */}
                    {th.strategy_studies?.rules_summary?.length > 0 && (
                      <div style={{ background: T.bgCard, border: `1px solid ${T.gold}33`, borderRadius: 9, padding: '10px 12px' }}>
                        <div style={{ fontSize: 9, color: T.gold, fontWeight: 700, letterSpacing: 1.2, textTransform: 'uppercase', marginBottom: 6, fontFamily: T.font }}>
                          ⚡ STRATEGY RULES
                          {th.strategy_studies.scanner_display_name && (
                            <span style={{ marginLeft: 8, color: T.muted, fontWeight: 500, textTransform: 'none', letterSpacing: 0 }}>
                              {th.strategy_studies.scanner_display_name}
                            </span>
                          )}
                        </div>
                        {th.strategy_studies.rules_summary.map((rule: any, i: number) => (
                          <div key={i} style={{ display: 'flex', alignItems: 'center', gap: 6, fontSize: 10, padding: '3px 0', borderBottom: `1px solid ${T.border}22` }}>
                            <span style={{ color: T.gold, fontSize: 8, fontWeight: 700, fontFamily: T.font }}>{rule.symbol}/{rule.timeframe}</span>
                            <span style={{ color: T.txt, fontWeight: 600 }}>{rule.label}</span>
                          </div>
                        ))}
                        {th.strategy_studies.scanner_timeframe && (
                          <div style={{ fontSize: 9, color: T.dim, marginTop: 6, fontStyle: 'italic' }}>
                            Primary: {th.strategy_studies.scanner_symbol} {th.strategy_studies.scanner_timeframe}
                          </div>
                        )}
                      </div>
                    )}

                    {/* Failure Blocks — compact summary only */}
                    {th.failure_blocks && Object.keys(th.failure_blocks).length > 0 && (() => {
                      const blocked = Object.entries(th.failure_blocks).filter(([, v]) => v === 'blocked')
                      if (blocked.length === 0) return (
                        <div style={{ background: `${T.green}0d`, border: `1px solid ${T.green}22`, borderRadius: 9, padding: '8px 12px', display: 'flex', alignItems: 'center', gap: 8 }}>
                          <span style={{ color: T.green, fontSize: 14 }}>✓</span>
                          <span style={{ fontSize: 10, color: T.green, fontWeight: 700 }}>No failure blocks triggered</span>
                        </div>
                      )
                      return (
                        <div style={{ background: `${T.red}0d`, border: `1px solid ${T.red}22`, borderRadius: 9, padding: '8px 12px' }}>
                          <div style={{ fontSize: 9, color: T.red, fontWeight: 700, marginBottom: 4, fontFamily: T.font }}>⛔ BLOCKED CONDITIONS ({blocked.length})</div>
                          {blocked.map(([k]) => (
                            <div key={k} style={{ fontSize: 9, color: T.muted, padding: '1px 0' }}>• {k.replace(/^FB-/, '').replace(/-/g, ' ').toLowerCase()}</div>
                          ))}
                        </div>
                      )
                    })()}
                  </div>
                </div>
              )}
            </div>
          )}

          {/* ══ ANALYSIS TAB ════════════════════════════════════════════════ */}
          {tab === 'analysis' && (
            <div style={{ padding: '14px 16px' }}>
              {pmLoading && (
                <div style={{ padding: 60, textAlign: 'center', color: T.muted }}>
                  <div style={{ fontSize: 28, color: T.gold, marginBottom: 10 }}>🧠</div>
                  <div style={{ fontSize: 12 }}>Analysing trade…</div>
                </div>
              )}
              {pmErr && (
                <div style={{ background: '#1a0808', border: `1px solid ${T.red}44`, borderRadius: 8, padding: 12, color: T.red, fontSize: 11 }}>
                  ✗ {pmErr}
                </div>
              )}

              {pm && !pmLoading && (() => {
                const vColor  = tc(verdict?.color || 'muted')
                const vBorder = `${vColor}44`
                const pnlNum  = pm.realized_pnl_pct ?? 0
                const pnlPos  = pnlNum >= 0
                const confidence = pm.confidence || 'low'
                const confColor  = confidence === 'high' ? T.green : confidence === 'medium' ? T.amber : T.red

                return (
                  <>
                    {/* ── VERDICT BANNER ─────────────────────────────────────────── */}
                    <div style={{
                      display: 'grid', gridTemplateColumns: 'auto 1fr auto',
                      gap: 16, alignItems: 'center',
                      background: `linear-gradient(135deg, ${T.bgPanel} 0%, ${vColor}0a 100%)`,
                      border: `1px solid ${vBorder}`,
                      borderLeft: `4px solid ${vColor}`,
                      borderRadius: 10, padding: '14px 18px', marginBottom: 14,
                    }}>
                      {/* Grade circle */}
                      <div style={{
                        width: 56, height: 56, borderRadius: '50%',
                        border: `2.5px solid ${vColor}`,
                        background: `${vColor}18`,
                        display: 'flex', alignItems: 'center', justifyContent: 'center',
                        fontSize: 22, fontWeight: 900, color: vColor, fontFamily: T.font,
                        flexShrink: 0,
                        boxShadow: `0 0 18px ${vColor}33`,
                      }}>
                        {verdict?.grade || '?'}
                      </div>

                      {/* Label + summary */}
                      <div>
                        <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 4 }}>
                          <span style={{ fontSize: 14 }}>{verdict?.icon}</span>
                          <span style={{ fontSize: 13, fontWeight: 800, color: vColor, letterSpacing: 0.3 }}>
                            Grade {verdict?.grade} — {verdict?.label}
                          </span>
                          {/* Confidence pill */}
                          <span style={{
                            fontSize: 8, fontWeight: 700, fontFamily: T.font,
                            background: `${confColor}22`, border: `1px solid ${confColor}55`,
                            color: confColor, borderRadius: 4, padding: '2px 6px',
                            textTransform: 'uppercase', letterSpacing: 0.8,
                          }}>
                            {confidence} confidence
                          </span>
                        </div>
                        <div style={{ fontSize: 11, color: T.txt, lineHeight: 1.55, opacity: 0.9 }}>
                          {verdict?.summary}
                        </div>
                      </div>

                      {/* Metrics strip */}
                      <div style={{ display: 'flex', gap: 6, flexShrink: 0 }}>
                        {[
                          { label: 'Entry',  value: metrics.entry_price, color: T.gold },
                          { label: 'Exit',   value: metrics.exit_price,  color: T.muted },
                          { label: 'P&L',    value: metrics.pnl,         color: pnlPos ? T.green : T.red },
                          { label: 'Hold',   value: metrics.hold_time,   color: T.cyan },
                        ].filter(m => m.value && m.value !== '—').map(m => (
                          <div key={m.label} style={{
                            background: T.bgCard, border: `1px solid ${T.border}`,
                            borderRadius: 7, padding: '7px 10px', textAlign: 'center', minWidth: 52,
                          }}>
                            <div style={{ fontSize: 8, color: T.dim, fontFamily: T.font, textTransform: 'uppercase', letterSpacing: 0.8, marginBottom: 3 }}>{m.label}</div>
                            <div style={{ fontSize: 13, fontWeight: 800, color: m.color, fontFamily: T.font, letterSpacing: 0.3 }}>{m.value}</div>
                          </div>
                        ))}
                      </div>
                    </div>

                    {/* ── CHART-BASED ADVICE ──────────────────────────────────────── */}
                    {advice.length > 0 && (
                      <div style={{ marginBottom: 14 }}>
                        <SectionHeader icon="💡" label="CHART-BASED ADVICE" />
                        <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fill, minmax(260px, 1fr))', gap: 8 }}>
                          {advice.map((a: any, i: number) => (
                            <div key={i} style={{
                              background: T.bgPanel,
                              border: `1px solid ${tc(a.tone)}33`,
                              borderLeft: `3px solid ${tc(a.tone)}`,
                              borderRadius: 8, padding: '10px 13px',
                              display: 'flex', gap: 10,
                            }}>
                              <span style={{ fontSize: 18, flexShrink: 0, lineHeight: 1.3 }}>{a.icon}</span>
                              <div>
                                <div style={{ fontSize: 10, fontWeight: 700, color: tc(a.tone), marginBottom: 3, letterSpacing: 0.3 }}>{a.title}</div>
                                <div style={{ fontSize: 10, color: T.muted, lineHeight: 1.5, fontFamily: T.sans }}>{a.detail}</div>
                              </div>
                            </div>
                          ))}
                        </div>
                      </div>
                    )}

                    {/* ── MAIN GRID: entry/exit left · what-happened/lessons right ── */}
                    <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 12 }}>

                      {/* LEFT COL */}
                      <div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
                        {([['ENTRY ANALYSIS', entryA], ['EXIT ANALYSIS', exitA]] as [string, any][]).map(([label, analysis]) => {
                          const ac = tc(analysis.color || 'muted')
                          const score: number = analysis.score ?? 0
                          return (
                            <div key={label}>
                              <SectionHeader icon={label === 'ENTRY ANALYSIS' ? '📍' : '🚪'} label={label} />
                              <div style={{
                                background: T.bgCard, border: `1px solid ${T.border}`,
                                borderRadius: 10, overflow: 'hidden',
                              }}>
                                {/* Score header */}
                                <div style={{
                                  display: 'flex', alignItems: 'center', gap: 10,
                                  padding: '10px 14px',
                                  background: `${ac}0d`,
                                  borderBottom: `1px solid ${T.border}`,
                                }}>
                                  {/* Mini grade pill */}
                                  <div style={{
                                    width: 36, height: 36, borderRadius: '50%',
                                    border: `2px solid ${ac}`,
                                    background: `${ac}18`,
                                    display: 'flex', alignItems: 'center', justifyContent: 'center',
                                    fontSize: 11, fontWeight: 900, color: ac, fontFamily: T.font,
                                    flexShrink: 0, textTransform: 'capitalize',
                                  }}>
                                    {analysis.grade?.[0]?.toUpperCase() || '?'}
                                  </div>
                                  <div style={{ flex: 1 }}>
                                    <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 5 }}>
                                      <span style={{ fontSize: 10, fontWeight: 700, color: ac, textTransform: 'capitalize' }}>
                                        {analysis.grade || '—'}
                                      </span>
                                      <span style={{ fontSize: 10, fontWeight: 800, color: ac, fontFamily: T.font }}>
                                        {score}/100
                                      </span>
                                    </div>
                                    {/* Score bar */}
                                    <div style={{ height: 4, background: T.border, borderRadius: 2, overflow: 'hidden' }}>
                                      <div style={{
                                        height: '100%', borderRadius: 2,
                                        width: `${score}%`,
                                        background: score >= 80 ? T.green : score >= 60 ? T.cyan : score >= 40 ? T.amber : T.red,
                                        transition: 'width 0.6s ease',
                                      }} />
                                    </div>
                                  </div>
                                </div>

                                {/* Items */}
                                <div style={{ padding: '4px 0' }}>
                                  {(analysis.items || []).map((item: any, i: number) => {
                                    const ic = tc(item.tone)
                                    return (
                                      <div key={i} style={{
                                        display: 'flex', gap: 10, padding: '7px 14px',
                                        borderBottom: i < (analysis.items.length - 1) ? `1px solid ${T.border}18` : 'none',
                                        alignItems: 'flex-start',
                                      }}>
                                        {/* Status dot */}
                                        <div style={{
                                          width: 6, height: 6, borderRadius: '50%',
                                          background: ic, marginTop: 4, flexShrink: 0,
                                          boxShadow: `0 0 5px ${ic}88`,
                                        }} />
                                        <div style={{ flex: 1 }}>
                                          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                                            <span style={{ fontSize: 10, color: T.txt, fontFamily: T.font }}>{item.label}</span>
                                            {/* Tone badge */}
                                            <span style={{
                                              fontSize: 8, fontWeight: 700, fontFamily: T.font,
                                              background: `${ic}22`, border: `1px solid ${ic}44`,
                                              color: ic, borderRadius: 3, padding: '1px 5px',
                                              textTransform: 'uppercase',
                                            }}>
                                              {item.tone === 'good' ? 'PASS' : item.tone === 'bad' ? 'FAIL' : 'WARN'}
                                            </span>
                                          </div>
                                          {item.detail && (
                                            <div style={{ fontSize: 9, color: T.dim, marginTop: 2, lineHeight: 1.45, fontFamily: T.sans }}>
                                              {item.detail}
                                            </div>
                                          )}
                                        </div>
                                      </div>
                                    )
                                  })}
                                  {(analysis.items || []).length === 0 && (
                                    <div style={{ padding: '10px 14px', fontSize: 10, color: T.dim }}>No data available.</div>
                                  )}
                                </div>
                              </div>
                            </div>
                          )
                        })}
                      </div>

                      {/* RIGHT COL */}
                      <div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>

                        {/* WHAT HAPPENED — timeline style */}
                        <div>
                          <SectionHeader icon="📋" label="WHAT HAPPENED" />
                          <div style={{
                            background: T.bgCard, border: `1px solid ${T.border}`,
                            borderRadius: 10, padding: '10px 14px',
                            display: 'flex', flexDirection: 'column', gap: 0,
                          }}>
                            {(pm.what_happened || []).map((line: string, i: number) => {
                              const isLast = i === (pm.what_happened.length - 1)
                              // Pick an icon per line index
                              const icons = ['🕐', '📍', '🎯', '📊', '✅', '⚠️']
                              return (
                                <div key={i} style={{ display: 'flex', gap: 10, position: 'relative', paddingBottom: isLast ? 0 : 8, paddingTop: i === 0 ? 0 : 8 }}>
                                  {/* Timeline connector */}
                                  {!isLast && (
                                    <div style={{
                                      position: 'absolute', left: 9, top: 20,
                                      width: 1, height: 'calc(100% - 12px)',
                                      background: `${T.border}`,
                                    }} />
                                  )}
                                  {/* Icon node */}
                                  <div style={{
                                    width: 20, height: 20, borderRadius: '50%',
                                    background: T.bgPanel, border: `1px solid ${T.border}`,
                                    display: 'flex', alignItems: 'center', justifyContent: 'center',
                                    fontSize: 10, flexShrink: 0, zIndex: 1,
                                  }}>
                                    {icons[i % icons.length]}
                                  </div>
                                  <div style={{ fontSize: 10, color: T.txt, lineHeight: 1.6, paddingTop: 2 }}>{line}</div>
                                </div>
                              )
                            })}
                            {(!pm.what_happened || pm.what_happened.length === 0) && (
                              <div style={{ fontSize: 10, color: T.dim }}>No narrative available.</div>
                            )}
                          </div>
                        </div>

                        {/* LESSONS — card style */}
                        <div>
                          <SectionHeader icon="📚" label="LESSONS" />
                          <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                            {(pm.lessons || []).map((lesson: any, i: number) => (
                              <div key={i} style={{
                                background: T.bgPanel,
                                border: `1px solid ${T.gold}22`,
                                borderLeft: `3px solid ${T.gold}66`,
                                borderRadius: 8,
                                padding: '9px 12px',
                                display: 'flex', gap: 10, alignItems: 'flex-start',
                              }}>
                                <span style={{ fontSize: 16, flexShrink: 0, lineHeight: 1.3 }}>{lesson.icon}</span>
                                <div>
                                  <div style={{ fontSize: 10, color: T.gold, fontWeight: 700, marginBottom: 2 }}>
                                    Lesson {i + 1}
                                  </div>
                                  <div style={{ fontSize: 10, color: T.txt, lineHeight: 1.55, fontFamily: T.sans }}>
                                    {lesson.text}
                                  </div>
                                </div>
                              </div>
                            ))}
                            {(!pm.lessons || pm.lessons.length === 0) && (
                              <div style={{ background: T.bgCard, border: `1px solid ${T.border}`, borderRadius: 8, padding: '10px 12px', fontSize: 10, color: T.dim }}>
                                No lessons recorded.
                              </div>
                            )}
                          </div>
                        </div>
                      </div>
                    </div>
                  </>
                )
              })()}
            </div>
          )}
        </div>
      </div>
    </div>
  )
}
