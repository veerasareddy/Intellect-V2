/**
 * TheatreModal — full-screen replay of a single trade.
 *
 * Click any trade row in any module to open. Shows exactly what the system
 * saw at signal-fire time:
 *   - SPX 5-min chart with EMA9 / EMA21 / EMA200 / VWAP overlays
 *   - VIX 5-min chart side by side
 *   - 4 cross-market thumbnails (ES, NQ, SPY, QQQ)
 *   - Veera Rules pass/fail snapshot
 *   - Failure Block status
 *   - Regime classification
 *   - Forward outcome (what actually happened)
 *
 * Built with raw canvas — no chart library — to keep the modal fast and
 * self-contained. Matches Wealth-Sim design language.
 */

import { useEffect, useRef, useState } from 'react'
import { apiUrl } from '../../config'

const T = {
  bgPage: '#0f172a', bgDeep: '#0b1120', bgPanel: '#131a2b', bgAlt: '#0d1220',
  border: '#1e293b', borderDim: '#141c2e',
  gold: '#c9a84c', goldDim: '#c9a84c44',
  amber: '#f59e0b', green: '#4ade80', cyan: '#22d3ee', red: '#f87171',
  muted: '#94a3b8', dim: '#64748b', txt: '#e2e8f0',
  font: "'SF Mono','Fira Code','Consolas',monospace",
}

interface Bar {
  t: string; o: number; h: number; l: number; c: number; v: number
  ema9?: number | null; ema21?: number | null; ema200?: number | null
  ema5?: number | null; ema12?: number | null
  vwap?: number | null; is_entry?: boolean
}

interface TheatrePayload {
  entry_time: string
  direction: string
  scanner: string
  regime: string
  spx_5m: Bar[]
  vix_5m: Bar[]
  thumbs: Record<string, Bar[]>
  features: Record<string, unknown>
  veera_rules: Record<string, boolean | null>
  failure_blocks: Record<string, string>
  forward_outcome: { max_favorable_pct?: number; max_adverse_pct?: number; '30bar_close_pct'?: number }
  error?: string
}

// ─── Canvas chart renderer ───────────────────────────────────────────────────

function CandlestickChart({
  bars, width, height, overlays, title, accent,
}: {
  bars: Bar[]
  width: number
  height: number
  overlays?: Array<{ key: keyof Bar; color: string; label: string }>
  title?: string
  accent?: string
}) {
  const ref = useRef<HTMLCanvasElement | null>(null)
  useEffect(() => {
    const canvas = ref.current
    if (!canvas || bars.length === 0) return
    const dpr = window.devicePixelRatio || 1
    canvas.width = width * dpr
    canvas.height = height * dpr
    canvas.style.width = `${width}px`
    canvas.style.height = `${height}px`
    const ctx = canvas.getContext('2d')!
    ctx.scale(dpr, dpr)
    ctx.fillStyle = T.bgDeep
    ctx.fillRect(0, 0, width, height)

    // Compute price range from highs/lows + overlays
    const highs = bars.map(b => b.h)
    const lows = bars.map(b => b.l)
    const overlayVals: number[] = []
    if (overlays) {
      bars.forEach(b => {
        overlays.forEach(o => {
          const v = b[o.key]
          if (typeof v === 'number' && Number.isFinite(v)) overlayVals.push(v)
        })
      })
    }
    const minP = Math.min(...lows, ...overlayVals)
    const maxP = Math.max(...highs, ...overlayVals)
    const pad = (maxP - minP) * 0.05 || 1
    const yMin = minP - pad
    const yMax = maxP + pad

    const padL = 50, padR = 8, padT = 14, padB = 16
    const plotW = width - padL - padR
    const plotH = height - padT - padB
    const barW = plotW / bars.length
    const candleW = Math.max(1, barW * 0.6)

    function ty(p: number) {
      return padT + (1 - (p - yMin) / (yMax - yMin)) * plotH
    }

    // Grid
    ctx.strokeStyle = T.border
    ctx.lineWidth = 0.5
    for (let i = 0; i <= 4; i++) {
      const y = padT + (plotH * i / 4)
      ctx.beginPath(); ctx.moveTo(padL, y); ctx.lineTo(padL + plotW, y); ctx.stroke()
      const p = yMax - ((yMax - yMin) * i / 4)
      ctx.fillStyle = T.dim
      ctx.font = `9px ${T.font}`
      ctx.textAlign = 'right'
      ctx.fillText(p.toFixed(1), padL - 4, y + 3)
    }

    // Overlays (drawn behind candles)
    if (overlays) {
      overlays.forEach(o => {
        ctx.strokeStyle = o.color
        ctx.lineWidth = 1.2
        ctx.beginPath()
        let started = false
        bars.forEach((b, i) => {
          const v = b[o.key]
          if (typeof v !== 'number' || !Number.isFinite(v)) return
          const x = padL + barW * i + barW / 2
          const y = ty(v)
          if (!started) { ctx.moveTo(x, y); started = true }
          else ctx.lineTo(x, y)
        })
        ctx.stroke()
      })
    }

    // Candles
    bars.forEach((b, i) => {
      const x = padL + barW * i + barW / 2
      const isUp = b.c >= b.o
      const color = isUp ? T.green : T.red
      ctx.strokeStyle = color
      ctx.fillStyle = color
      ctx.lineWidth = 1
      // Wick
      ctx.beginPath()
      ctx.moveTo(x, ty(b.h))
      ctx.lineTo(x, ty(b.l))
      ctx.stroke()
      // Body
      const bodyTop = ty(Math.max(b.o, b.c))
      const bodyBot = ty(Math.min(b.o, b.c))
      ctx.fillRect(x - candleW / 2, bodyTop, candleW, Math.max(1, bodyBot - bodyTop))
      // Entry marker
      if (b.is_entry) {
        ctx.strokeStyle = T.gold
        ctx.lineWidth = 1.5
        ctx.setLineDash([3, 3])
        ctx.beginPath()
        ctx.moveTo(x, padT)
        ctx.lineTo(x, padT + plotH)
        ctx.stroke()
        ctx.setLineDash([])
        ctx.fillStyle = T.gold
        ctx.beginPath()
        ctx.arc(x, ty(b.c), 4, 0, Math.PI * 2)
        ctx.fill()
      }
    })

    // Title
    if (title) {
      ctx.fillStyle = accent || T.gold
      ctx.font = `bold 10px ${T.font}`
      ctx.textAlign = 'left'
      ctx.fillText(title, padL, 10)
    }
  }, [bars, width, height, overlays, title, accent])
  return <canvas ref={ref} style={{ display: 'block' }} />
}

// ─── Status pill ─────────────────────────────────────────────────────────────

function StatusPill({ label, status }: { label: string; status: 'pass' | 'fail' | 'na' | 'block' | 'ok' | 'disabled' }) {
  const cfg = {
    pass:     { bg: `${T.green}22`, fg: T.green, icon: '✓' },
    fail:     { bg: `${T.red}22`,   fg: T.red,   icon: '✗' },
    na:       { bg: T.bgDeep,       fg: T.dim,   icon: '–' },
    ok:       { bg: `${T.green}22`, fg: T.green, icon: '✓' },
    block:    { bg: `${T.red}22`,   fg: T.red,   icon: '⛔' },
    disabled: { bg: T.bgDeep,       fg: T.dim,   icon: '○' },
  }[status]
  return (
    <div style={{
      background: cfg.bg, border: `1px solid ${cfg.fg}33`, borderRadius: 5,
      padding: '4px 8px', display: 'flex', alignItems: 'center', gap: 6,
      fontSize: 9, fontFamily: T.font,
    }}>
      <span style={{ color: cfg.fg, fontWeight: 800 }}>{cfg.icon}</span>
      <span style={{ color: T.txt }}>{label}</span>
    </div>
  )
}

// ─── Main modal ──────────────────────────────────────────────────────────────

export function TheatreModal({
  entryTime, direction, scannerName, onClose,
}: {
  entryTime: string
  direction: string
  scannerName: string
  onClose: () => void
}) {
  const [data, setData] = useState<TheatrePayload | null>(null)
  const [err, setErr] = useState('')

  useEffect(() => {
    let cancelled = false
    fetch(apiUrl('/api/backtest/theatre'), {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        entry_time: entryTime,
        direction,
        scanner_name: scannerName,
      }),
    })
      .then(r => r.json())
      .then(d => { if (!cancelled) { if (d.error) setErr(d.error); else setData(d) } })
      .catch(e => { if (!cancelled) setErr(String(e)) })
    return () => { cancelled = true }
  }, [entryTime, direction, scannerName])

  // ESC to close
  useEffect(() => {
    const h = (e: KeyboardEvent) => { if (e.key === 'Escape') onClose() }
    window.addEventListener('keydown', h)
    return () => window.removeEventListener('keydown', h)
  }, [onClose])

  const fwd = data?.forward_outcome
  const isHit = (fwd?.max_favorable_pct ?? 0) >= 0.07
  const fwdColor = isHit ? T.green : T.red

  return (
    <div style={{
      position: 'fixed', inset: 0, background: 'rgba(0,0,0,0.85)',
      zIndex: 9999, display: 'flex', alignItems: 'center', justifyContent: 'center',
      padding: 20, backdropFilter: 'blur(4px)',
    }}
      onClick={(e) => { if (e.target === e.currentTarget) onClose() }}
    >
      <div style={{
        background: T.bgPage, border: `1px solid ${T.gold}44`,
        borderRadius: 12, padding: 18, width: '95vw', maxWidth: 1400,
        maxHeight: '92vh', overflow: 'auto', fontFamily: T.font, color: T.txt,
        boxShadow: `0 20px 60px ${T.gold}22`,
      }}>
        {/* Header */}
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 12 }}>
          <div>
            <div style={{ fontSize: 14, fontWeight: 800, color: T.gold, letterSpacing: 1 }}>
              🎬 THEATRE MODE
            </div>
            <div style={{ fontSize: 11, color: T.muted, marginTop: 2 }}>
              {scannerName} · {direction} · {entryTime}
            </div>
          </div>
          <button onClick={onClose} style={{
            background: T.bgPanel, border: `1px solid ${T.border}`,
            borderRadius: 6, color: T.muted, padding: '6px 14px',
            fontSize: 11, fontWeight: 700, cursor: 'pointer', fontFamily: T.font,
          }}>
            ✕ Close (ESC)
          </button>
        </div>

        {err && (
          <div style={{ background: '#200d0d', border: `1px solid ${T.red}44`,
                        borderRadius: 8, padding: 12, color: T.red, fontSize: 11 }}>
            {'✗ '}{err}
          </div>
        )}

        {!data && !err && (
          <div style={{ padding: 60, textAlign: 'center', color: T.muted }}>
            <div style={{ fontSize: 24, color: T.gold }}>⏳</div>
            <div style={{ marginTop: 10, fontSize: 12 }}>Reconstructing the moment…</div>
          </div>
        )}

        {data && (
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 320px', gap: 12 }}>
            {/* Charts column */}
            <div style={{ display: 'grid', gap: 12 }}>
              {/* SPX big chart */}
              <div style={{ background: T.bgPanel, border: `1px solid ${T.border}`, borderRadius: 8, padding: 8 }}>
                <CandlestickChart
                  bars={data.spx_5m}
                  width={800} height={260}
                  title={`SPX 5-min · entry marked`}
                  accent={T.gold}
                  overlays={[
                    { key: 'ema9',   color: T.cyan,   label: 'EMA9' },
                    { key: 'ema21',  color: T.amber,  label: 'EMA21' },
                    { key: 'ema200', color: T.muted,  label: 'EMA200' },
                    { key: 'vwap',   color: '#a78bfa',label: 'VWAP' },
                  ]}
                />
                <div style={{ display: 'flex', gap: 12, padding: '6px 4px 0', fontSize: 9 }}>
                  <span style={{ color: T.cyan }}>━ EMA9</span>
                  <span style={{ color: T.amber }}>━ EMA21</span>
                  <span style={{ color: T.muted }}>━ EMA200</span>
                  <span style={{ color: '#a78bfa' }}>━ VWAP</span>
                  <span style={{ color: T.gold, marginLeft: 'auto' }}>● entry</span>
                </div>
              </div>

              {/* VIX chart */}
              <div style={{ background: T.bgPanel, border: `1px solid ${T.border}`, borderRadius: 8, padding: 8 }}>
                <CandlestickChart
                  bars={data.vix_5m}
                  width={800} height={150}
                  title="VIX 5-min · 5/12/21/200 EMAs"
                  overlays={[
                    { key: 'ema5',   color: T.cyan,   label: 'EMA5' },
                    { key: 'ema12',  color: T.amber,  label: 'EMA12' },
                    { key: 'ema21',  color: T.green,  label: 'EMA21' },
                    { key: 'ema200', color: T.muted,  label: 'EMA200' },
                  ]}
                />
              </div>

              {/* Cross-market thumbnails */}
              <div style={{ display: 'grid', gridTemplateColumns: 'repeat(4, 1fr)', gap: 8 }}>
                {(['ES', 'NQ', 'SPY', 'QQQ'] as const).map(sym => (
                  <div key={sym} style={{ background: T.bgPanel, border: `1px solid ${T.border}`, borderRadius: 8, padding: 6 }}>
                    <CandlestickChart
                      bars={data.thumbs[sym] ?? []}
                      width={196} height={90}
                      title={sym}
                    />
                  </div>
                ))}
              </div>
            </div>

            {/* Right column — context */}
            <div style={{ display: 'grid', gap: 10, alignContent: 'start' }}>
              {/* Forward outcome */}
              <div style={{
                background: `linear-gradient(135deg,${fwdColor}11,${T.bgDeep})`,
                border: `1px solid ${fwdColor}55`, borderRadius: 8, padding: '10px 12px',
              }}>
                <div style={{ fontSize: 10, color: fwdColor, fontWeight: 700, letterSpacing: 1, marginBottom: 6 }}>
                  FORWARD OUTCOME
                </div>
                <div style={{ display: 'grid', gap: 4, fontSize: 10 }}>
                  <div style={{ display: 'flex', justifyContent: 'space-between' }}>
                    <span style={{ color: T.dim }}>Max favorable</span>
                    <span style={{ color: T.green, fontWeight: 700 }}>+{(fwd?.max_favorable_pct ?? 0).toFixed(3)}%</span>
                  </div>
                  <div style={{ display: 'flex', justifyContent: 'space-between' }}>
                    <span style={{ color: T.dim }}>Max adverse</span>
                    <span style={{ color: T.red, fontWeight: 700 }}>{(fwd?.max_adverse_pct ?? 0).toFixed(3)}%</span>
                  </div>
                  <div style={{ display: 'flex', justifyContent: 'space-between' }}>
                    <span style={{ color: T.dim }}>30-bar close</span>
                    <span style={{ color: (fwd?.['30bar_close_pct'] ?? 0) >= 0 ? T.green : T.red, fontWeight: 700 }}>
                      {(fwd?.['30bar_close_pct'] ?? 0) >= 0 ? '+' : ''}{(fwd?.['30bar_close_pct'] ?? 0).toFixed(3)}%
                    </span>
                  </div>
                </div>
              </div>

              {/* Regime */}
              <div style={{ background: T.bgPanel, border: `1px solid ${T.border}`, borderRadius: 8, padding: '10px 12px' }}>
                <div style={{ fontSize: 10, color: T.gold, fontWeight: 700, letterSpacing: 1, marginBottom: 6 }}>
                  REGIME
                </div>
                <div style={{ fontSize: 13, color: T.cyan, fontWeight: 700 }}>
                  {data.regime.replace(/_/g, ' ').toUpperCase()}
                </div>
              </div>

              {/* Veera Rules */}
              <div style={{ background: T.bgPanel, border: `1px solid ${T.border}`, borderRadius: 8, padding: '10px 12px' }}>
                <div style={{ fontSize: 10, color: T.gold, fontWeight: 700, letterSpacing: 1, marginBottom: 8 }}>
                  VEERA RULES
                </div>
                <div style={{ display: 'grid', gap: 4 }}>
                  {Object.entries(data.veera_rules).map(([k, v]) => (
                    <StatusPill
                      key={k}
                      label={k}
                      status={v === null ? 'na' : v ? 'pass' : 'fail'}
                    />
                  ))}
                </div>
              </div>

              {/* Failure Blocks */}
              <div style={{ background: T.bgPanel, border: `1px solid ${T.border}`, borderRadius: 8, padding: '10px 12px' }}>
                <div style={{ fontSize: 10, color: T.gold, fontWeight: 700, letterSpacing: 1, marginBottom: 8 }}>
                  FAILURE BLOCKS
                </div>
                <div style={{ display: 'grid', gap: 4 }}>
                  {Object.entries(data.failure_blocks).map(([k, v]) => (
                    <StatusPill
                      key={k}
                      label={k}
                      status={v === 'blocked' ? 'block' : v === 'ok' ? 'ok' : 'disabled'}
                    />
                  ))}
                </div>
              </div>

              {/* Features */}
              <div style={{ background: T.bgPanel, border: `1px solid ${T.border}`, borderRadius: 8, padding: '10px 12px' }}>
                <div style={{ fontSize: 10, color: T.gold, fontWeight: 700, letterSpacing: 1, marginBottom: 8 }}>
                  ELITE FEATURES
                </div>
                <div style={{ display: 'grid', gap: 3, fontSize: 9, maxHeight: 250, overflow: 'auto' }}>
                  {Object.entries(data.features)
                    .filter(([k]) => k !== 'timestamp')
                    .map(([k, v]) => (
                      <div key={k} style={{ display: 'flex', justifyContent: 'space-between', borderBottom: `1px solid ${T.borderDim}`, padding: '2px 0' }}>
                        <span style={{ color: T.dim }}>{k}</span>
                        <span style={{ color: T.txt, fontWeight: 600 }}>
                          {typeof v === 'boolean' ? (v ? '✓' : '✗') : String(v)}
                        </span>
                      </div>
                    ))}
                </div>
              </div>
            </div>
          </div>
        )}
      </div>
    </div>
  )
}

export default TheatreModal
