// Canvas candle chart used by the Manual underlying chart, the option chart modal and the
// Options strike workspace. Indicators come from the one indicator library (REQ-MD-009).
import { useEffect, useRef, useState } from 'react'
import type { BarView } from '../contract/live'
import { ema, heikinAshi, moxy, sma, type Bar } from '../mock/engine/indicators'
import { etTime } from './components'

export interface ChartOpts { ha?: boolean; emas?: { n: number; color: string }[]; sma18?: boolean; vwap?: boolean; moxy?: boolean; originShading?: boolean; height: number }

export function CandleChart({ bars, opts, testId, label }: { bars: BarView[]; opts: ChartOpts; testId?: string; label: string }) {
  const wrap = useRef<HTMLDivElement>(null)
  const canvas = useRef<HTMLCanvasElement>(null)
  const [w, setW] = useState(300)
  const [hover, setHover] = useState<number | null>(null)

  useEffect(() => {
    if (!wrap.current) return
    const ro = new ResizeObserver(([e]) => setW(Math.max(120, Math.floor(e!.contentRect.width))))
    ro.observe(wrap.current)
    return () => ro.disconnect()
  }, [])

  const view = bars.slice(-Math.max(30, Math.floor(w / 6)))
  useEffect(() => {
    const c = canvas.current
    if (!c) return
    const dpr = window.devicePixelRatio || 1
    const H = opts.height
    c.width = w * dpr; c.height = H * dpr; c.style.width = `${w}px`; c.style.height = `${H}px`
    const g = c.getContext('2d')
    if (!g) return
    g.setTransform(dpr, 0, 0, dpr, 0, 0)
    g.clearRect(0, 0, w, H)
    if (view.length < 2) { g.fillStyle = '#475569'; g.font = '11px JetBrains Mono, monospace'; g.fillText('WARMING — no bars yet', 10, 20); return }
    const all = bars as Bar[]
    const off = all.length - view.length
    const series = opts.ha ? heikinAshi(all).slice(off) : view
    const closes = all.map((b) => b.c)
    const priceH = opts.moxy ? Math.round(H * 0.7) : H
    const padR = 46
    const lines: { vals: number[]; color: string }[] = []
    for (const e of opts.emas ?? []) lines.push({ vals: ema(closes, e.n).slice(off), color: e.color })
    if (opts.sma18) lines.push({ vals: sma(closes, 18).slice(off), color: '#a78bfa' })
    if (opts.vwap) { let s = 0; const vw = closes.map((c, i) => (s += c) / (i + 1)); lines.push({ vals: vw.slice(off), color: '#fbbf24' }) }
    let lo = Math.min(...series.map((b) => b.l)), hi = Math.max(...series.map((b) => b.h))
    for (const l of lines) for (const v of l.vals) if (Number.isFinite(v)) { lo = Math.min(lo, v); hi = Math.max(hi, v) }
    const span = hi - lo || 1
    const y = (v: number) => 6 + (1 - (v - lo) / span) * (priceH - 14)
    const cw = (w - padR) / series.length
    const x = (i: number) => i * cw + cw / 2
    // origin shading: vendor history vs live (REQ-MD-006)
    if (opts.originShading) series.forEach((b, i) => { if (b.origin !== 'live') { g.fillStyle = 'rgba(125,211,252,0.035)'; g.fillRect(i * cw, 0, cw, priceH) } })
    // grid + price axis
    g.strokeStyle = 'rgba(30,41,59,0.7)'; g.fillStyle = '#64748b'; g.font = '9px JetBrains Mono, monospace'; g.lineWidth = 1
    for (let k = 0; k <= 4; k++) { const v = lo + (span * k) / 4; const yy = y(v); g.beginPath(); g.moveTo(0, yy); g.lineTo(w - padR, yy); g.stroke(); g.fillText(v.toFixed(v > 100 ? 1 : 2), w - padR + 4, yy + 3) }
    // candles
    series.forEach((b, i) => {
      const up = b.c >= b.o
      g.strokeStyle = g.fillStyle = up ? '#4ade80' : '#f87171'
      g.beginPath(); g.moveTo(x(i), y(b.h)); g.lineTo(x(i), y(b.l)); g.stroke()
      const top = y(Math.max(b.o, b.c)), bh = Math.max(1, Math.abs(y(b.o) - y(b.c)))
      g.fillRect(x(i) - Math.max(1, cw * 0.32), top, Math.max(2, cw * 0.64), bh)
    })
    for (const l of lines) {
      g.strokeStyle = l.color; g.lineWidth = 1.2; g.beginPath()
      let started = false
      l.vals.forEach((v, i) => { if (!Number.isFinite(v)) return; if (!started) { g.moveTo(x(i), y(v)); started = true } else g.lineTo(x(i), y(v)) })
      g.stroke()
    }
    // last price label
    const lastC = series[series.length - 1]!.c
    g.fillStyle = '#c9a84c'; g.fillRect(w - padR + 1, y(lastC) - 7, padR - 2, 14); g.fillStyle = '#0f172a'; g.font = 'bold 9px JetBrains Mono, monospace'; g.fillText(lastC.toFixed(2), w - padR + 4, y(lastC) + 3)
    // Moxy pane
    if (opts.moxy) {
      const m = moxy(all).slice(off)
      const top = priceH + 4, mh = H - top - 2
      const vals = m.flatMap((p) => [p.mom, p.signal, p.hist]).filter(Number.isFinite)
      const mx = Math.max(0.0001, ...vals.map(Math.abs))
      const my = (v: number) => top + mh / 2 - (v / mx) * (mh / 2 - 2)
      g.strokeStyle = 'rgba(51,65,85,0.8)'; g.beginPath(); g.moveTo(0, my(0)); g.lineTo(w - padR, my(0)); g.stroke()
      m.forEach((p, i) => { if (!Number.isFinite(p.hist)) return; g.fillStyle = p.hist >= 0 ? 'rgba(74,222,128,0.55)' : 'rgba(248,113,113,0.55)'; g.fillRect(x(i) - cw * 0.3, Math.min(my(0), my(p.hist)), cw * 0.6, Math.abs(my(p.hist) - my(0))) })
      for (const [k, col] of [['mom', '#22d3ee'], ['signal', '#facc15']] as const) {
        g.strokeStyle = col; g.lineWidth = 1.1; g.beginPath(); let s = false
        m.forEach((p, i) => { const v = p[k]; if (!Number.isFinite(v)) return; if (!s) { g.moveTo(x(i), my(v)); s = true } else g.lineTo(x(i), my(v)) })
        g.stroke()
      }
      g.fillStyle = '#64748b'; g.fillText('MOXY', 4, top + 10)
    }
    if (hover !== null && series[hover]) { g.strokeStyle = 'rgba(201,168,76,0.4)'; g.beginPath(); g.moveTo(x(hover), 0); g.lineTo(x(hover), H); g.stroke() }
  }, [bars, view, w, opts, hover])

  const hb = hover !== null ? view[hover] : null
  return (
    <div ref={wrap} style={{ position: 'relative', width: '100%' }} data-testid={testId}>
      <canvas ref={canvas} role="img" aria-label={label}
        onMouseMove={(e) => { const r = (e.target as HTMLCanvasElement).getBoundingClientRect(); setHover(Math.floor(((e.clientX - r.left) / (w - 46)) * view.length)) }}
        onMouseLeave={() => setHover(null)} />
      {hb && (
        <div className="mono" style={{ position: 'absolute', top: 2, left: 6, fontSize: 9, color: '#94a3b8', background: 'rgba(8,15,28,0.85)', padding: '2px 6px', borderRadius: 4, pointerEvents: 'none' }}>
          {etTime(hb.t, false)} O {hb.o.toFixed(2)} H {hb.h.toFixed(2)} L {hb.l.toFixed(2)} C {hb.c.toFixed(2)} · {hb.origin}
        </div>
      )}
    </div>
  )
}
