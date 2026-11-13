/**
 * OptionChartModal — 2-min option strike chart popup
 *
 * All indicator math is computed server-side by the canonical Python
 * implementations (TOS-exact):
 *   • Heikin-Ashi: haOpen = prev(haOpen+haClose)/2, haClose = (O+H+L+C)/4
 *   • EMA 8/21/50: SMA-seeded, alpha=2/(period+1), on HA closes
 *   • Veera Moxy: VeeraMoxyComputer — ATR=SMA(TrueRange,14),
 *                 signal=EMA(rawMomentum, 9), normalize both by ATR
 *                 → exact TOS veera_moxy(12, 26, 9, 14, yes, no, yes)
 *
 * Frontend is pure rendering — no math replication, no drift from TOS.
 * Auto-refreshes every 5 seconds. Escape or ✕ to close.
 */

import { useEffect, useRef, useState, useCallback } from 'react'
import { getOptionBarsFull } from '../../services/api'
import type { OhlcBar, OptionBarsFullResponse, OptionMoxyBar } from '../../services/api'
import { moxyHistColorFromLabel } from '../../utils/moxyColors'

// ── Types ──────────────────────────────────────────────────────────

export interface OptionChartTarget {
  symbol: string
  strike: number
  right: 'C' | 'P'
  delta?: number | null
  bid?: number | null
  ask?: number | null
  expiry?: string
}

interface Props {
  target: OptionChartTarget | null
  onClose: () => void
}

// ── Constants ──────────────────────────────────────────────────────

const MONO = "'SF Mono','Fira Code','Consolas',monospace"
const REFRESH_MS = 8_000
const N_BARS = 300  // display window: today's session (~5h at 2-min = ~150 bars) with extra headroom
const MIN_WARM_BARS = 200  // matches VeeraMoxyComputer.MIN_WARM_BARS — must be in sync

// ── Helpers ────────────────────────────────────────────────────────

function fmtTime(iso: string): string {
  const d = new Date(iso)
  if (isNaN(d.getTime())) return ''
  return `${String(d.getHours()).padStart(2,'0')}:${String(d.getMinutes()).padStart(2,'0')}`
}

// ── Candlestick chart ──────────────────────────────────────────────

function OptionCandleChart({
  candles,
  ema8, ema21, ema50,
  showEma8 = true, showEma21 = true, showEma50 = true,
  showSma18,
  displayStartT,
}: {
  candles: OhlcBar[]
  displayStartT?: string | null
  ema8:  (number | null)[]
  ema21: (number | null)[]
  ema50: (number | null)[]
  showEma8?:  boolean
  showEma21?: boolean
  showEma50?: boolean
  showSma18: boolean
}) {
  const [hIdx, setHIdx] = useState<number | null>(null)

  if (candles.length < 2) {
    return (
      <div style={{
        display:'flex', flexDirection:'column', alignItems:'center', justifyContent:'center',
        height:'100%', color:'#475569', fontSize:11, fontFamily:MONO, gap:8,
      }}>
        {candles.length === 0
          ? <><span style={{color:'#fbbf24'}}>⏳</span><span>Collecting live bars…</span></>
          : <><span style={{color:'#fbbf24'}}>⏳</span><span>Collecting bars (1 bar so far)…</span></>
        }
      </div>
    )
  }

  // The server decides the displayed window (health.display_window_start):
  // today's session from 02:00 ET, or the last 600 bars after hours / when
  // today has < 20 bars. The EMAs are seeded at that same bar. This panel and
  // the Moxy panel used to re-derive the window themselves and disagreed with
  // the EMA seed, which left the EMA lines empty on weekends and 02:00–02:40 ET.
  const sessionBars = displayStartT
    ? candles.filter(b => b.t >= displayStartT)
    : candles

  const DISPLAY = sessionBars.length
  const startIdx = 0
  const display = sessionBars

  // Align EMA/SMA arrays to today's session window.
  // Find the index in the full candles array where today's session starts.
  // This is more reliable than length arithmetic when bars cross midnight UTC.
  const canvasOffset = (() => {
    if (sessionBars.length === 0 || candles.length === 0) return 0
    const firstSessionTs = sessionBars[0].t
    const idx = candles.findIndex(b => b.t === firstSessionTs)
    return idx >= 0 ? idx : candles.length - sessionBars.length
  })()
  const e8  = ema8.slice(canvasOffset, canvasOffset + DISPLAY)
  const e21 = ema21.slice(canvasOffset, canvasOffset + DISPLAY)
  const e50 = ema50.slice(canvasOffset, canvasOffset + DISPLAY)
  const n   = display.length

  // SMA 18 is computed client-side because it is just a simple moving average
  // on HA closes — no canonical difference between Python and JS for SMA.
  const sma18: (number | null)[] = (() => {
    if (!showSma18) return new Array(n).fill(null)
    return display.map((_, i) => {
      if (i < 17) return null
      return display.slice(i - 17, i + 1).reduce((a, c) => a + c.c, 0) / 18
    })
  })()

  const W = 1380; const H = 500
  const PAD_T = 8; const PAD_B = 20; const PAD_L = 4; const PAD_R = 52
  const chartW = W - PAD_L - PAD_R
  const chartH = H - PAD_T - PAD_B

  const allH = display.map(c => c.h)
  const allL = display.map(c => c.l)
  const indicatorVals = [...e8, ...e21, ...e50, ...sma18]
    .filter((v): v is number => v !== null && isFinite(v))
  const priceMin = Math.min(...allL, ...indicatorVals) * 0.999
  const priceMax = Math.max(...allH, ...indicatorVals) * 1.001
  const priceRange = priceMax - priceMin || 1

  const slotW = chartW / n
  const bodyW = Math.max(2, Math.min(slotW * 0.72, 16))

  const toY = (p: number) => PAD_T + chartH - ((p - priceMin) / priceRange) * chartH
  const toX = (i: number) => PAD_L + (i + 0.5) * slotW

  const labelStep = Math.max(1, Math.floor(n / 8))
  const timeLabels = Array.from({length: Math.ceil(n / labelStep)}, (_, k) => k * labelStep)
    .filter(i => i < n)
  const priceAxisVals = [0.1, 0.3, 0.5, 0.7, 0.9].map(p => priceMin + p * priceRange)

  const polyline = (vals: (number | null)[]) =>
    vals.map((v, i) => v != null ? `${toX(i).toFixed(1)},${toY(v).toFixed(1)}` : null)
      .filter((p): p is string => p !== null)
      .join(' ')

  const ti = hIdx == null ? null : Math.max(0, Math.min(n - 1, hIdx))
  const hc = ti != null ? display[ti] : null

  return (
    <div
      style={{ position:'relative', width:'100%', height:'100%' }}
      onMouseLeave={() => setHIdx(null)}
      onMouseMove={e => {
        const r = e.currentTarget.getBoundingClientRect()
        setHIdx(Math.max(0, Math.min(n - 1,
          Math.floor(((e.clientX - r.left - PAD_L) / Math.max(r.width - PAD_L - PAD_R, 1)) * n)
        )))
      }}
    >
      <svg viewBox={`0 0 ${W} ${H}`} style={{width:'100%',height:'100%'}} preserveAspectRatio="none">
        {/* Grid */}
        {[0.25, 0.5, 0.75].map((p, i) => (
          <line key={i} x1={PAD_L} y1={PAD_T + p*chartH} x2={W-PAD_R} y2={PAD_T + p*chartH}
            stroke="#0d1829" strokeWidth="0.6" strokeDasharray="3,4" />
        ))}
        {/* Hover highlight */}
        {ti != null && (
          <rect x={toX(ti)-slotW/2} y={PAD_T} width={slotW} height={chartH}
            fill="rgba(255,255,255,0.03)" />
        )}
        {/* Candles */}
        {display.map((c, i) => {
          const up = c.c >= c.o
          const color = up ? '#22c55e' : '#ef4444'
          const cx = toX(i)
          const bodyTop = toY(Math.max(c.o, c.c))
          const bodyBot = toY(Math.min(c.o, c.c))
          const bodyH = Math.max(1.5, bodyBot - bodyTop)
          return (
            <g key={i}>
              <line x1={cx} y1={toY(c.h)} x2={cx} y2={bodyTop} stroke={color} strokeWidth={1} />
              <line x1={cx} y1={bodyBot} x2={cx} y2={toY(c.l)} stroke={color} strokeWidth={1} />
              <rect x={cx-bodyW/2} y={bodyTop} width={bodyW} height={bodyH}
                fill={color} opacity={0.9} rx="0.5" />
            </g>
          )
        })}
        {/* EMA 8 — white */}
        {showEma8 && (
          <polyline points={polyline(e8)} fill="none" stroke="#e2e8f0"
            strokeWidth="1.2" strokeLinejoin="round" strokeLinecap="round" opacity="0.9" />
        )}
        {/* EMA 21 — orange */}
        {showEma21 && (
          <polyline points={polyline(e21)} fill="none" stroke="#f97316"
            strokeWidth="1.5" strokeLinejoin="round" strokeLinecap="round" opacity="0.9" />
        )}
        {/* EMA 50 — purple */}
        {showEma50 && (
          <polyline points={polyline(e50)} fill="none" stroke="#a78bfa"
            strokeWidth="1.8" strokeLinejoin="round" strokeLinecap="round" opacity="0.85" />
        )}
        {/* SMA 18 — grey dashed */}
        {showSma18 && (
          <polyline points={polyline(sma18)} fill="none" stroke="#94a3b8"
            strokeWidth="1.2" strokeLinejoin="round" strokeLinecap="round"
            opacity="0.7" strokeDasharray="4,3" />
        )}
        {/* Time axis */}
        {timeLabels.map(i => (
          <text key={i} x={toX(i)} y={H-4} textAnchor="middle"
            fontSize="7.5" fill="#334155" fontFamily={MONO}>
            {fmtTime(display[i].t)}
          </text>
        ))}
        {/* Price axis */}
        {priceAxisVals.map((p, i) => (
          <text key={i} x={W-PAD_R+4} y={toY(p)+3} textAnchor="start"
            fontSize="7" fill="#334155" fontFamily={MONO}>
            {p.toFixed(2)}
          </text>
        ))}
        {/* Live price label (rightmost candle close) — matches TOS right-axis colored box */}
        {display.length > 0 && (() => {
          const liveC = display[display.length - 1].c
          const liveY = toY(liveC)
          const up = display.length > 1 ? liveC >= display[display.length - 2].c : true
          return (
            <g>
              <line x1={PAD_L} y1={liveY} x2={W-PAD_R} y2={liveY}
                stroke={up ? 'rgba(34,197,94,0.25)' : 'rgba(239,68,68,0.25)'}
                strokeWidth="0.7" strokeDasharray="2,3" />
              <rect x={W-PAD_R+2} y={liveY-7} width={PAD_R-4} height={14} rx="2"
                fill={up ? '#166534' : '#7f1d1d'}
                stroke={up ? '#22c55e' : '#ef4444'} strokeWidth="0.8" />
              <text x={W-PAD_R+(PAD_R/2)} y={liveY+4} textAnchor="middle"
                fontSize="8" fontWeight="700" fill={up ? '#4ade80' : '#f87171'}
                fontFamily={MONO}>
                {liveC.toFixed(2)}
              </text>
            </g>
          )
        })()}
      </svg>

      {/* Hover tooltip */}
      {hc != null && ti != null && (
        <div style={{
          position:'absolute', top:6,
          ...(ti > n*0.55 ? {left:6} : {right:PAD_R+4}),
          background:'rgba(8,12,22,0.96)',
          border:`1px solid ${hc.c >= hc.o ? '#22c55e44' : '#ef444444'}`,
          borderRadius:4, padding:'4px 8px', pointerEvents:'none', zIndex:20,
        }}>
          <div style={{fontSize:8, color:'#c9a84c', fontWeight:700, marginBottom:2}}>
            {fmtTime(hc.t)}
          </div>
          {([['O',hc.o],['H',hc.h],['L',hc.l],['C',hc.c]] as [string,number][]).map(([k,v]) => (
            <div key={k} style={{display:'flex', gap:5, fontSize:9}}>
              <span style={{color:'#475569', width:8}}>{k}</span>
              <span style={{color:'#e2e8f0', fontFamily:MONO, fontWeight:700}}>{v.toFixed(2)}</span>
            </div>
          ))}
          {e8[ti] != null && (
            <div style={{marginTop:2, fontSize:8, color:'#94a3b8', fontFamily:MONO}}>
              E8:{(e8[ti]!).toFixed(2)} E21:{e21[ti]?.toFixed(2) ?? '—'}
            </div>
          )}
        </div>
      )}
    </div>
  )
}

// ── Veera Moxy panel ────────────────────────────────────────────────

function MoxyPanel({ moxy, displayStartT }: { moxy: OptionMoxyBar[]; displayStartT?: string | null }) {
  const [hIdx, setHIdx] = useState<number | null>(null)

  // Same server-decided window as the candle panel (bars and moxy share t).
  const sessionMoxy = displayStartT ? moxy.filter(m => m.t >= displayStartT) : moxy
  const DISPLAY = sessionMoxy.length
  const display = sessionMoxy
  const n = display.length
  if (n < 2) {
    return (
      <div style={{
        display:'flex', alignItems:'center', justifyContent:'center',
        height:'100%', color:'#334155', fontSize:9, fontFamily:MONO,
      }}>
        {n === 0 ? `Moxy warming up (need ${MIN_WARM_BARS} bars)…` : 'Collecting…'}
      </div>
    )
  }

  const W = 1380; const H = 180
  const PAD_T = 18; const PAD_B = 10; const PAD_L = 4; const PAD_R = 52
  const chartW = W - PAD_L - PAD_R
  const chartH = H - PAD_T - PAD_B

  // Use only warm bars for scale (unwarm bars have inaccurate values)
  const warmDisplay = display.filter(p => p.warm)
  const scaleVals = warmDisplay.flatMap(p => [p.mom, p.sig, p.hist]).filter(v => isFinite(v))
  if (scaleVals.length === 0) {
    return (
      <div style={{display:'flex', alignItems:'center', justifyContent:'center',
        height:'100%', color:'#334155', fontSize:9, fontFamily:MONO}}>
        Moxy warming up…
      </div>
    )
  }

  const absMax = Math.max(
    Math.max(...scaleVals.map(Math.abs)) * 1.1,
    0.01,
  )
  const dataRange = absMax * 2

  const slotW = chartW / n
  const toY = (v: number) => PAD_T + chartH/2 - (v / (dataRange/2)) * (chartH/2)
  const toX = (i: number) => PAD_L + (i + 0.5) * slotW
  const zeroY = toY(0)

  const polyline = (vals: number[]) =>
    vals.map((v, i) => `${toX(i).toFixed(1)},${toY(v).toFixed(1)}`).join(' ')

  const ti = hIdx == null ? null : Math.max(0, Math.min(n-1, hIdx))
  const hp = ti != null ? display[ti] : null

  // Current state from last warm bar
  const lastWarm = [...display].reverse().find(p => p.warm) ?? display[n - 1]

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
      {/* State badges */}
      <div style={{
        position:'absolute', top:3, left:6, zIndex:10,
        display:'flex', gap:4, alignItems:'center',
      }}>
        {[
          { label: lastWarm.mom_bull ? 'MOM: BULL' : 'MOM: BEAR',
            on: lastWarm.mom_bull, onColor:'#86efac', offColor:'#fca5a5',
            onBg:'rgba(34,197,94,0.18)', offBg:'rgba(239,68,68,0.18)',
            onBd:'rgba(34,197,94,0.4)', offBd:'rgba(239,68,68,0.4)' },
          { label: lastWarm.accel_up ? 'ACCEL: UP' : 'ACCEL: DOWN',
            on: lastWarm.accel_up, onColor:'#6ee7b7', offColor:'#fca5a5',
            onBg:'rgba(34,197,94,0.12)', offBg:'rgba(239,68,68,0.12)',
            onBd:'rgba(34,197,94,0.3)', offBd:'rgba(239,68,68,0.3)' },
          { label: lastWarm.above_zero ? 'ZERO: ABOVE' : 'ZERO: BELOW',
            on: lastWarm.above_zero, onColor:'#4ade80', offColor:'#94a3b8',
            onBg:'rgba(74,222,128,0.12)', offBg:'rgba(100,116,139,0.12)',
            onBd:'rgba(74,222,128,0.3)', offBd:'rgba(100,116,139,0.25)' },
        ].map(badge => (
          <span key={badge.label} style={{
            fontSize:7, fontFamily:MONO, fontWeight:800,
            padding:'1px 4px', borderRadius:2,
            background: badge.on ? badge.onBg : badge.offBg,
            color:       badge.on ? badge.onColor : badge.offColor,
            border:`1px solid ${badge.on ? badge.onBd : badge.offBd}`,
          }}>{badge.label}</span>
        ))}
        {/* Current values */}
        {lastWarm.warm && (
          <span style={{fontSize:7, fontFamily:MONO, color:'#94a3b8', marginLeft:4}}>
            <span style={{color:'#22d3ee'}}>{lastWarm.mom.toFixed(5)}</span>
            {' '}
            <span style={{color:'#facc15'}}>{lastWarm.sig.toFixed(5)}</span>
            {' '}
            <span style={{color:'#64748b'}}>{lastWarm.hist.toFixed(5)}</span>
          </span>
        )}
      </div>

      <svg viewBox={`0 0 ${W} ${H}`} style={{width:'100%',height:'100%'}} preserveAspectRatio="none">
        {/* Zero line */}
        <line x1={PAD_L} y1={zeroY} x2={W-PAD_R} y2={zeroY}
          stroke="rgba(148,163,184,0.25)" strokeWidth="0.8" />
        {/* Histogram */}
        {display.map((p, i) => {
          if (!isFinite(p.hist)) return null
          const cx = toX(i)
          const bw = Math.max(1, slotW * 0.72)
          const y0 = zeroY; const y1 = toY(p.hist)
          const barTop = Math.min(y0, y1)
          const barH   = Math.max(1, Math.abs(y1 - y0))
          return (
            <rect key={i} x={cx-bw/2} y={barTop} width={bw} height={barH}
              fill={moxyHistColorFromLabel(p.hist_color)}
              opacity={p.warm ? 0.75 : 0.2} />
          )
        })}
        {/* Momentum line (cyan) — use indexed positions for correct x-alignment */}
        <polyline
          points={display.map((p, i) => p.warm && isFinite(p.mom)
            ? `${toX(i).toFixed(1)},${toY(p.mom).toFixed(1)}` : null)
            .filter((pt): pt is string => pt !== null).join(' ')}
          fill="none" stroke="#22d3ee" strokeWidth="1.5"
          strokeLinejoin="round" strokeLinecap="round" opacity="0.95" />
        {/* Signal line (yellow) */}
        <polyline
          points={display.map((p, i) => p.warm && isFinite(p.sig)
            ? `${toX(i).toFixed(1)},${toY(p.sig).toFixed(1)}` : null)
            .filter((pt): pt is string => pt !== null).join(' ')}
          fill="none" stroke="#facc15" strokeWidth="1.2"
          strokeLinejoin="round" strokeLinecap="round" opacity="0.95" />
      </svg>

      {/* Hover tooltip */}
      {hp != null && ti != null && hp.warm && (
        <div style={{
          position:'absolute', bottom:4,
          ...(ti > n*0.55 ? {left:6} : {right:PAD_R+4}),
          background:'rgba(8,12,22,0.96)',
          border:'1px solid rgba(148,163,184,0.2)',
          borderRadius:3, padding:'2px 6px',
          pointerEvents:'none', zIndex:20,
          fontSize:8, fontFamily:MONO, color:'#94a3b8',
          display:'flex', gap:6,
        }}>
          <span><span style={{color:'#22d3ee'}}>M</span> {hp.mom.toFixed(5)}</span>
          <span><span style={{color:'#facc15'}}>S</span> {hp.sig.toFixed(5)}</span>
          <span><span style={{color:'#94a3b8'}}>H</span> {hp.hist.toFixed(5)}</span>
        </div>
      )}
    </div>
  )
}

// ── Main modal ─────────────────────────────────────────────────────

export function OptionChartModal({ target, onClose }: Props) {
  const [data, setData]               = useState<OptionBarsFullResponse | null>(null)
  const [status, setStatus]           = useState<string>('loading')
  const [lastUpdated, setLastUpdated] = useState<Date | null>(null)
  const [showHA, setShowHA]           = useState(true)       // HA on by default
  const [showSma18, setShowSma18]     = useState(false)      // SMA18 off by default
  const [showEma8,  setShowEma8]      = useState(true)       // EMA 8  on by default
  const [showEma21, setShowEma21]     = useState(true)       // EMA 21 on by default
  const [showEma50, setShowEma50]     = useState(true)       // EMA 50 on by default

  const timerRef   = useRef<ReturnType<typeof setTimeout> | null>(null)
  const mountedRef = useRef(true)
  const dataRef    = useRef<OptionBarsFullResponse | null>(null)

  const doFetch = useCallback(async () => {
    if (!target) return
    try {
      const res = await getOptionBarsFull(target.symbol, target.strike, target.right, N_BARS)
      if (!mountedRef.current) return
      setStatus(res.status)
      if (res.status === 'ok' || res.status === 'backfill_pending') {
        setData(res)
        dataRef.current = res
        setLastUpdated(new Date())
      }
    } catch {
      if (mountedRef.current) setStatus('error')
    }
  }, [target])

  useEffect(() => {
    if (!target) return
    mountedRef.current = true
    setStatus('loading')
    setData(null)

    // First fetch immediately
    void doFetch()

    // Poll — more aggressively when bars are sparse (waiting for backfill)
    // The backend sparse-bar retry will trigger a fresh IBKR fetch on every call
    // so frequent polling helps populate the chart quickly after Error 162.
    const poll = () => {
      if (!mountedRef.current) return
      void doFetch().then(() => {
        if (!mountedRef.current) return
        // If bars are sparse, retry quickly; once warm, slow to 5s
        const barCount = dataRef.current?.bar_count ?? 0
        const interval = barCount < 50 ? 8_000 : REFRESH_MS
        timerRef.current = setTimeout(poll, interval)
      })
    }
    timerRef.current = setTimeout(poll, 8_000)

    return () => {
      if (timerRef.current) { clearTimeout(timerRef.current as any); clearInterval(timerRef.current as any) }
      mountedRef.current = false
    }
  }, [target, doFetch])

  useEffect(() => {
    const h = (e: KeyboardEvent) => { if (e.key === 'Escape') onClose() }
    window.addEventListener('keydown', h)
    return () => window.removeEventListener('keydown', h)
  }, [onClose])

  if (!target) return null

  const rightLabel = target.right === 'C' ? 'CALL' : 'PUT'
  const rightColor = target.right === 'C' ? '#6ee7b7' : '#fca5a5'
  // Delta: prefer live from poll, fall back to target (initial value)
  const deltaAbs = (data?.live_delta ?? target.delta) != null
    ? Math.abs((data?.live_delta ?? target.delta)!).toFixed(2) : null

  // Bid/Ask: use live values from the 8s poll (IBKR tick stream / DXFeed)
  // Fall back to target values if live data hasn't arrived yet.
  const _liveBid = data?.live_bid ?? null
  const _liveAsk = data?.live_ask ?? null
  const bidPrice = (_liveBid ?? target.bid) != null
    ? (_liveBid ?? target.bid)!.toFixed(2) : null
  const askPrice = (_liveAsk ?? target.ask) != null
    ? (_liveAsk ?? target.ask)!.toFixed(2) : null
  const _lastClose = data?.bars?.length ? data.bars[data.bars.length - 1]?.c : null
  const midPrice = (_liveBid != null && _liveAsk != null)
    ? ((_liveBid + _liveAsk) / 2).toFixed(2)
    : _lastClose != null ? _lastClose.toFixed(2)
    : (target.bid != null && target.ask != null
        ? ((target.bid + target.ask) / 2).toFixed(2) : null)

  // Sparse data: < MIN_WARM_BARS AND on IBKR means backfill hasn't arrived yet.
  // On DXFeed (tastytrade), sparse bars at session open are normal (live ticks
  // accumulating) — no warning needed, chart shows what it has.
  const isDxFeed = data?.data_source === 'dxfeed'
  const isSparse = !isDxFeed && ((data?.status === 'backfill_pending') || ((data?.bar_count ?? 0) > 0 && (data?.bar_count ?? 0) < MIN_WARM_BARS))

  // Choose between HA and raw candles for rendering
  const candles = data
    ? (showHA ? data.ha_bars : data.bars)
    : []

  const ema8  = data?.ema8  ?? []
  const ema21 = data?.ema21 ?? []
  const ema50 = data?.ema50 ?? []
  const moxy  = data?.moxy  ?? []

  // Data range label for header (like TOS "D: 9/7/26 6:44 PM")
  const barRangeLabel = (() => {
    const bars = data?.bars ?? []
    if (bars.length < 2) return ''
    const first = new Date(bars[0].t)
    const last  = new Date(bars[bars.length - 1].t)
    const fmtDate = (d: Date) =>
      `${d.getMonth()+1}/${d.getDate()}`
    if (first.toDateString() === last.toDateString()) {
      return fmtDate(last)
    }
    return `${fmtDate(first)}–${fmtDate(last)}`
  })()

  const statusMsg: Record<string, string> = {
    loading:          'Loading bars from OCBC…',
    ok:               '',
    backfill_pending: '',   // handled by isSparse banner
    not_subscribed:   'Strike not subscribed — the option bar cache has not tracked this strike. It will auto-subscribe on next chain load.',
    no_bars:          isDxFeed ? 'Subscribed — collecting live bars. Chart will populate as ticks arrive…' : 'Subscribed but no bars yet — IBKR historical backfill starting. Retrying every 8s…',
    not_available:    'Option bar cache not initialised on this server.',
    error:            'Fetch error — retrying in 5s.',
  }

  return (
    <div
      onClick={e => { if (e.target === e.currentTarget) onClose() }}
      style={{
        position:'fixed', inset:0, zIndex:9999,
        background:'rgba(0,0,0,0.72)',
        display:'flex', alignItems:'center', justifyContent:'center',
        backdropFilter:'blur(2px)',
      }}
    >
      <div style={{
        width:1600, maxWidth:'98vw',
        maxHeight:'98vh',
        background:'#080f1c',
        border:'1px solid rgba(148,163,184,0.15)',
        borderRadius:8,
        boxShadow:'0 24px 80px rgba(0,0,0,0.7)',
        display:'flex', flexDirection:'column',
        overflow:'hidden',
      }}>

        {/* ── Header ─────────────────────────────────────── */}
        <div style={{
          display:'flex', alignItems:'center', gap:10,
          padding:'8px 12px',
          borderBottom:'1px solid rgba(148,163,184,0.1)',
          background:'rgba(255,255,255,0.02)',
          flexShrink:0,
        }}>
          {/* Strike label */}
          <span style={{fontFamily:MONO, fontSize:13, fontWeight:800,
            color:rightColor, letterSpacing:'0.5px'}}>
            {target.symbol} {rightLabel} {target.strike}
          </span>

          {deltaAbs && (
            <span style={{fontFamily:MONO, fontSize:10, fontWeight:700,
              padding:'1px 6px', borderRadius:3,
              background:'rgba(148,163,184,0.1)',
              border:'1px solid rgba(148,163,184,0.2)', color:'#94a3b8'}}>
              Δ {deltaAbs}
            </span>
          )}

          {/* Bid/Ask like TOS: B: 6.70  A: 6.90  Mid: 6.80 */}
          {(bidPrice || askPrice) && (
            <span style={{fontFamily:MONO, fontSize:9, color:'#94a3b8', gap:4, display:'flex'}}>
              {bidPrice && <span><span style={{color:'#64748b'}}>B:</span><span style={{color:'#86efac', marginLeft:2}}>${bidPrice}</span></span>}
              {askPrice && <span style={{marginLeft:4}}><span style={{color:'#64748b'}}>A:</span><span style={{color:'#fca5a5', marginLeft:2}}>${askPrice}</span></span>}
              {midPrice && <span style={{marginLeft:4}}><span style={{color:'#64748b'}}>Mid:</span><span style={{color:'#e2e8f0', marginLeft:2, fontWeight:700}}>${midPrice}</span></span>}
            </span>
          )}

          {target.expiry && (
            <span style={{fontFamily:MONO, fontSize:9, color:'#64748b',
              padding:'1px 5px', borderRadius:3,
              background:'rgba(100,116,139,0.08)',
              border:'1px solid rgba(100,116,139,0.15)'}}>
              exp {target.expiry.replace(/(\d{4})(\d{2})(\d{2})/, '$2/$3')}
            </span>
          )}

          <span style={{fontFamily:MONO, fontSize:9, color:'#475569'}}>2-Min</span>

          {/* Last bar OHLC like TOS: O: 6.38  H: 6.4  L: 6.38  C: 6.4 */}
          {data && data.bars.length > 0 && (() => {
            const lb = data.bars[data.bars.length - 1]
            const range = (lb.h - lb.l).toFixed(2)
            return (
              <span style={{fontFamily:MONO, fontSize:8, color:'#475569', display:'flex', gap:5}}>
                <span><span style={{color:'#334155'}}>O:</span>{lb.o.toFixed(2)}</span>
                <span><span style={{color:'#334155'}}>H:</span>{lb.h.toFixed(2)}</span>
                <span><span style={{color:'#334155'}}>L:</span>{lb.l.toFixed(2)}</span>
                <span style={{color:'#94a3b8', fontWeight:700}}>C:{lb.c.toFixed(2)}</span>
                <span style={{color:'#64748b'}}>R:{range}</span>
              </span>
            )
          })()}

          {/* Bar count + last update time */}
          <span style={{fontFamily:MONO, fontSize:9, color:'#334155'}}>
            {data ? `${data.bar_count}b` : ''}
            {barRangeLabel && <span style={{color:'#1e4a6e', marginLeft:4}}>{barRangeLabel}</span>}
            {lastUpdated && (
              <span style={{color:'#1e3a5f', marginLeft:4}}>
                {lastUpdated.toLocaleTimeString('en-US',{hour:'2-digit',minute:'2-digit',second:'2-digit',hour12:false})}
              </span>
            )}
          </span>

          <div style={{flex:1}} />

          {/* HA toggle */}
          <button onClick={() => setShowHA(v => !v)}
            title={showHA ? 'Switch to regular candles' : 'Switch to Heikin-Ashi'}
            style={{fontFamily:MONO, fontSize:9, fontWeight:700,
              padding:'2px 7px', borderRadius:3, cursor:'pointer',
              border:`1px solid ${showHA ? 'rgba(52,211,153,0.5)' : 'rgba(100,116,139,0.3)'}`,
              background:showHA ? 'rgba(52,211,153,0.12)' : 'rgba(30,40,60,0.6)',
              color:showHA ? '#34d399' : '#64748b', transition:'all 0.15s'}}>
            HA
          </button>

          {/* SMA 18 toggle */}
          <button onClick={() => setShowSma18(v => !v)}
            title={showSma18 ? 'Hide SMA 18' : 'Show SMA 18'}
            style={{fontFamily:MONO, fontSize:9, fontWeight:700,
              padding:'2px 7px', borderRadius:3, cursor:'pointer',
              border:`1px solid ${showSma18 ? 'rgba(148,163,184,0.5)' : 'rgba(100,116,139,0.3)'}`,
              background:showSma18 ? 'rgba(148,163,184,0.12)' : 'rgba(30,40,60,0.6)',
              color:showSma18 ? '#94a3b8' : '#475569', transition:'all 0.15s'}}>
            SMA18
          </button>

          {/* EMA toggles — same style as HA and SMA18 */}
          {([
            ['EMA8',  '#e2e8f0', showEma8,  setShowEma8 ],
            ['EMA21', '#f97316', showEma21, setShowEma21],
            ['EMA50', '#a78bfa', showEma50, setShowEma50],
          ] as Array<[string, string, boolean, (v: boolean) => void]>)
            .map(([lbl, clr, on, set]) => (
            <button key={lbl} onClick={() => set(!on)}
              title={`${on ? 'Hide' : 'Show'} ${lbl}`}
              style={{fontFamily:MONO, fontSize:9, fontWeight:700,
                padding:'2px 7px', borderRadius:3, cursor:'pointer',
                border:`1px solid ${on ? `${clr}55` : 'rgba(100,116,139,0.3)'}`,
                background: on ? `${clr}18` : 'rgba(30,40,60,0.6)',
                color: on ? clr : '#475569', transition:'all 0.15s'}}>
              {lbl}
            </button>
          ))}

          {/* Moxy label */}
          <span style={{fontFamily:MONO, fontSize:9, fontWeight:700,
            padding:'1px 6px', borderRadius:3,
            background:'rgba(34,211,238,0.08)',
            border:'1px solid rgba(34,211,238,0.25)', color:'#22d3ee'}}>
            MOXY
          </span>

          {/* Close */}
          <button onClick={onClose}
            style={{marginLeft:4, fontFamily:MONO, fontSize:13, fontWeight:700,
              width:22, height:22, borderRadius:4,
              border:'1px solid rgba(100,116,139,0.3)',
              background:'rgba(30,40,60,0.5)', color:'#64748b',
              cursor:'pointer', lineHeight:'20px',
              display:'flex', alignItems:'center', justifyContent:'center',
              transition:'all 0.15s', flexShrink:0}}
            onMouseEnter={e => {
              (e.currentTarget as HTMLButtonElement).style.background = 'rgba(239,68,68,0.2)'
              ;(e.currentTarget as HTMLButtonElement).style.color = '#f87171'
            }}
            onMouseLeave={e => {
              (e.currentTarget as HTMLButtonElement).style.background = 'rgba(30,40,60,0.5)'
              ;(e.currentTarget as HTMLButtonElement).style.color = '#64748b'
            }}>
            ✕
          </button>
        </div>

        {/* ── Status banner ──────────────────────────────── */}
        {status !== 'ok' && (
          <div style={{
            padding:'6px 14px', fontSize:10, fontFamily:MONO,
            background: status === 'loading' ? 'transparent' : 'rgba(251,191,36,0.07)',
            borderBottom: status === 'loading' ? 'none' : '1px solid rgba(251,191,36,0.2)',
            color: status === 'loading' ? '#475569' : '#fbbf24',
          }}>
            {status !== 'loading' && '⚠ '}{statusMsg[status] ?? status}
          </div>
        )}

        {/* ── Sparse data banner — IBKR backfill pending ── */}
        {isSparse && (
          <div style={{
            padding:'5px 14px', fontSize:9, fontFamily:MONO,
            background:'rgba(251,191,36,0.06)',
            borderBottom:'1px solid rgba(251,191,36,0.15)',
            color:'#fbbf24',
            display:'flex', alignItems:'center', gap:8,
          }}>
            <span>⏳ {data!.bar_count} bar{data!.bar_count === 1 ? '' : 's'} loaded — IBKR backfill in progress. Chart will populate in ~2 min…</span>
            <button
              onClick={() => void doFetch()}
              style={{
                fontFamily:MONO, fontSize:9, fontWeight:700,
                padding:'1px 8px', borderRadius:3, cursor:'pointer',
                border:'1px solid rgba(251,191,36,0.5)',
                background:'rgba(251,191,36,0.12)', color:'#fbbf24',
              }}>
              ↺ Retry now
            </button>
            <span style={{color:'#64748b', fontStyle:'italic'}}>
              Auto-retrying every 8s
            </span>
          </div>
        )}

        {/* ── Candle chart ────────────────────────────────── */}
        <div style={{height:520, flexShrink:0, position:'relative'}}>
          <OptionCandleChart
            candles={candles}
            ema8={ema8} ema21={ema21} ema50={ema50}
            showEma8={showEma8} showEma21={showEma21} showEma50={showEma50}
            showSma18={showSma18}
            displayStartT={data?.display_start_t ?? null}
          />
        </div>

        {/* ── Moxy panel ──────────────────────────────────── */}
        <div style={{height:200, flexShrink:0,
          borderTop:'1px solid rgba(34,211,238,0.12)',
          position:'relative'}}>
          <div style={{
            position:'absolute', top:3, right:56,
            fontSize:7, fontFamily:MONO, color:'#1e4a5a', zIndex:5}}>
            veera_moxy (12, 26, 9, 14)
          </div>
          <MoxyPanel moxy={moxy} displayStartT={data?.display_start_t ?? null} />
        </div>

        {/* ── Footer ──────────────────────────────────────── */}
        <div style={{
          padding:'4px 12px',
          borderTop:'1px solid rgba(148,163,184,0.07)',
          display:'flex', alignItems:'center', gap:10,
          background:'rgba(0,0,0,0.15)', flexShrink:0,
        }}>
          <span style={{fontSize:8, fontFamily:MONO, color:'#1e3a5f'}}>
            ● 5s auto-refresh · 2-min bars · HA+EMA+Moxy computed server-side (TOS-exact) · Apple-to-apple with TOS
          </span>
          <div style={{flex:1}} />
          <span style={{fontSize:8, fontFamily:MONO, color:'#334155'}}>ESC to close</span>
        </div>
      </div>
    </div>
  )
}
