/**
 * EliteWealthChart — ported unchanged from V1 (frontend/src/components/common), owner's favourite chart.
 * Only the row field names differ (tradeStart instead of trade_start).
 *
 * Used by:
 *  • WealthSimulatorPage (simulator mode — live sim trades as actual path)
 *  • WealthPage          (real mode — completed stages + current capital as actual path)
 *
 * Visual design:
 *  • Smooth bezier curves (not jagged polylines)
 *  • Gradient fill + glow under the live line
 *  • Phase-band background shading with labels
 *  • Y-axis tick labels ($5K, $30K …)
 *  • X-axis stage marks every 5 stages
 *  • Pulsing dot with capital tooltip at live tip
 *  • Green ✓ finish state when simulation is done
 */
import type { WealthLadderRow as WealthPlanRow } from '../contract/live'

// ─── types ───────────────────────────────────────────────────────────────────

/** Minimal trade entry — only what the chart needs */
export interface ChartTrade {
  stage: number   // 1-based stage index
  to: number      // capital after trade
  isLoss?: boolean
}

export interface EliteWealthChartProps {
  rows: WealthPlanRow[]
  /** Actual-progress trades in NEWEST-FIRST order (or empty for plan-only) */
  trades?: ChartTrade[]
  /** Current stage (1-based) — used for the guide line */
  currentStage?: number
  /** Whether the journey is fully complete */
  done?: boolean
  /** SVG height in px — defaults to 200. Ignored when fillContainer=true */
  height?: number
  /** When true, SVG stretches to fill its flex parent (use inside a flex column container) */
  fillContainer?: boolean
  /** Unique id suffix to avoid SVG def clashes when two charts on one page */
  uid?: string
}

// ─── helpers ─────────────────────────────────────────────────────────────────

function clamp(v: number, lo: number, hi: number) { return Math.min(hi, Math.max(lo, v)) }

function num(v: number | null | undefined, fb = 0): number {
  return typeof v === 'number' && isFinite(v) ? v : fb
}

/** Smooth cubic-bezier path through a series of [x,y] points */
function smoothPath(pts: Array<[number, number]>): string {
  if (pts.length === 0) return ''
  const p0 = pts[0]!
  if (pts.length === 1) return `M ${p0[0].toFixed(1)} ${p0[1].toFixed(1)}`
  let d = `M ${p0[0].toFixed(1)} ${p0[1].toFixed(1)}`
  for (let i = 1; i < pts.length; i++) {
    const [px, py] = pts[i - 1]!
    const [cx, cy] = pts[i]!
    const cpx = (px + cx) / 2
    d += ` C ${cpx.toFixed(1)} ${py.toFixed(1)}, ${cpx.toFixed(1)} ${cy.toFixed(1)}, ${cx.toFixed(1)} ${cy.toFixed(1)}`
  }
  return d
}

/** Compact dollar formatter: $5K, $30K, $1.2M */
function fmtK(v: number): string {
  if (v >= 1_000_000) return `$${(v / 1_000_000).toFixed(1)}M`
  if (v >= 1000)      return `$${Math.round(v / 1000)}K`
  return `$${Math.round(v)}`
}

/** Phase → accent colour */
function phaseColor(phase: string | null | undefined): string {
  if (!phase) return '#a78bfa'
  if (phase.startsWith('Foundation')) return '#60a5fa'
  if (phase.startsWith('Build'))      return '#34d399'
  if (phase.startsWith('Scale'))      return '#f472b6'
  if (phase.startsWith('Protect'))    return '#f59e0b'
  return '#a78bfa'
}

// ─── component ───────────────────────────────────────────────────────────────

export function EliteWealthChart({
  rows,
  trades = [],
  currentStage,
  done = false,
  height = 200,
  fillContainer = false,
  uid = 'chart',
}: EliteWealthChartProps) {
  const n = rows.length
  if (n < 2) return null

  // ── Layout constants ──────────────────────────────────────────────────────
  const W = 580, H = height
  const PL = 44   // left padding (Y-axis labels)
  const PR = 16   // right
  const PT = 16   // top
  const PB = 26   // bottom (X-axis labels)
  const chartW = W - PL - PR
  const chartH = H - PT - PB

  // ── Data ──────────────────────────────────────────────────────────────────
  const planT3 = rows.map(r => num(r.t3))
  const bases  = rows.map(r => num(r.tradeStart))

  // Actual path: build from trades (newest-first → reverse to chronological)
  interface APoint { xi: number; y: number }
  const actualPoints: APoint[] = []

  if (trades.length > 0) {
    // Anchor at S1 trade_start
    actualPoints.push({ xi: 0, y: num(rows[0]?.tradeStart) })

    const chrono = [...trades].reverse()
    chrono.forEach(t => {
      const si  = clamp(t.stage - 1, 0, n - 1)
      const row = rows[si]
      if (!row) return
      const ts   = num(row.tradeStart)
      const t3v  = num(row.t3)
      const stgR = t3v - ts || 1
      // Within-stage fraction clamped to allow a little overshoot before next stage
      const wf   = clamp((t.to - ts) / stgR, -0.2, 1.1)
      const xi   = clamp((si + wf) / n, 0, 1.05)
      actualPoints.push({ xi, y: t.to })
    })
  }

  // ── Y range ───────────────────────────────────────────────────────────────
  const allY   = [...planT3, ...bases, ...actualPoints.map(p => p.y)]
  const rawMin = Math.min(...allY)
  const rawMax = Math.max(...allY)
  const span   = rawMax - rawMin || rawMax * 0.5
  const minY   = Math.max(0, rawMin - span * 0.05)
  const maxY   = rawMax + span * 0.14
  const rangeY = maxY - minY || 1

  // ── Coordinate helpers ────────────────────────────────────────────────────
  const toX  = (xi: number) => PL + xi * chartW
  const stgX = (i: number)  => toX(i / (n - 1))
  const toY  = (v: number)  => PT + (1 - (v - minY) / rangeY) * chartH

  // ── Phase bands ───────────────────────────────────────────────────────────
  interface Band { label: string; x0: number; x1: number; color: string }
  const bands: Band[] = []
  let curPh = '', bandIdx = 0
  rows.forEach((r, i) => {
    const ph = r.phase || 'Unknown'
    if (ph !== curPh) {
      if (curPh) bands.push({ label: curPh, x0: stgX(bandIdx), x1: stgX(i), color: phaseColor(curPh) })
      curPh = ph; bandIdx = i
    }
    if (i === n - 1) bands.push({ label: curPh, x0: stgX(bandIdx), x1: stgX(i), color: phaseColor(curPh) })
  })

  // ── Y-axis ticks ──────────────────────────────────────────────────────────
  const TICK_COUNT = 5
  const ticks = Array.from({ length: TICK_COUNT + 1 }, (_, i) => minY + (rangeY * i) / TICK_COUNT)

  // ── Smooth paths ──────────────────────────────────────────────────────────
  const planSvgPts: Array<[number, number]>   = planT3.map((v, i) => [stgX(i), toY(v)])
  const baseSvgPts: Array<[number, number]>   = bases.map((v, i)  => [stgX(i), toY(v)])
  const actualSvgPts: Array<[number, number]> = actualPoints.map(p => [toX(p.xi), toY(p.y)])

  const planPath   = smoothPath(planSvgPts)
  const basePath   = smoothPath(baseSvgPts)
  const actualPath = smoothPath(actualSvgPts)

  const hasActual = actualSvgPts.length >= 2
  const tip        = actualSvgPts[actualSvgPts.length - 1]
  const [dotX, dotY] = tip ?? [-1, -1]
  const tipVal     = actualPoints[actualPoints.length - 1]?.y ?? 0

  // Area paths
  const baselineY = (PT + chartH).toFixed(1)
  const planArea  = planPath
    ? `${planPath} L ${stgX(n - 1).toFixed(1)} ${baselineY} L ${PL.toFixed(1)} ${baselineY} Z`
    : ''
  const actualArea = hasActual
    ? `M ${PL.toFixed(1)} ${baselineY} ${actualPath.slice(1)} L ${toX(actualPoints[actualPoints.length - 1]!.xi).toFixed(1)} ${baselineY} Z`
    : ''

  // Current stage guide x
  const curX = currentStage != null && n > 1
    ? stgX(clamp(currentStage - 1, 0, n - 1))
    : -1

  const liveColor = done ? '#4ade80' : '#f59e0b'

  return (
    <svg
      width="100%"
      height={fillContainer ? '100%' : undefined}
      viewBox={`0 0 ${W} ${H}`}
      preserveAspectRatio={fillContainer ? 'none' : 'xMidYMid meet'}
      style={{ display: 'block', overflow: 'visible', flex: fillContainer ? 1 : undefined }}
    >
      <defs>
        <linearGradient id={`pg-${uid}`} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%"   stopColor="#22d3ee" stopOpacity="0.16" />
          <stop offset="100%" stopColor="#22d3ee" stopOpacity="0.01" />
        </linearGradient>
        <linearGradient id={`ag-${uid}`} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%"   stopColor={liveColor} stopOpacity="0.28" />
          <stop offset="100%" stopColor={liveColor} stopOpacity="0.02" />
        </linearGradient>
        <filter id={`glow-${uid}`} x="-30%" y="-60%" width="160%" height="220%">
          <feGaussianBlur stdDeviation="4" result="blur" />
          <feMerge><feMergeNode in="blur" /><feMergeNode in="SourceGraphic" /></feMerge>
        </filter>
        <filter id={`softglow-${uid}`} x="-20%" y="-40%" width="140%" height="180%">
          <feGaussianBlur stdDeviation="2.5" result="blur" />
          <feMerge><feMergeNode in="blur" /><feMergeNode in="SourceGraphic" /></feMerge>
        </filter>
        <clipPath id={`clip-${uid}`}>
          <rect x={PL} y={PT} width={chartW} height={chartH} />
        </clipPath>
      </defs>

      {/* ── Phase band shading ── */}
      <g clipPath={`url(#clip-${uid})`}>
        {bands.map((b, i) => (
          <rect key={i} x={b.x0} y={PT}
            width={Math.max(0, b.x1 - b.x0)} height={chartH}
            fill={b.color} fillOpacity="0.04"
          />
        ))}
        {/* Band dividers */}
        {bands.slice(1).map((b, i) => (
          <line key={`bd-${i}`}
            x1={b.x0} y1={PT} x2={b.x0} y2={PT + chartH}
            stroke={b.color} strokeWidth="0.5" strokeOpacity="0.2"
          />
        ))}
      </g>

      {/* ── Y-axis grid + labels ── */}
      {ticks.map((v, i) => {
        const y = toY(v)
        return (
          <g key={`tick-${i}`}>
            <line x1={PL} y1={y} x2={W - PR} y2={y}
              stroke="#1e293b" strokeWidth="0.5" opacity="0.7" />
            <text x={PL - 5} y={y + 3.5}
              textAnchor="end" fontSize="8" fill="#334155"
              fontFamily="ui-monospace,monospace">
              {fmtK(v)}
            </text>
          </g>
        )
      })}

      {/* ── X-axis stage marks ── */}
      {rows.map((r, i) => {
        const isEdge = i === 0 || i === n - 1
        const is5th  = i > 0 && i < n - 1 && i % 5 === 0
        if (!isEdge && !is5th) return null
        const x = stgX(i)
        return (
          <g key={`xm-${i}`}>
            <line x1={x} y1={PT + chartH} x2={x} y2={PT + chartH + 4}
              stroke="#1e293b" strokeWidth="0.8" />
            <text x={x} y={PT + chartH + 13}
              textAnchor="middle" fontSize="7.5" fill="#334155">
              S{r.week}
            </text>
          </g>
        )
      })}

      {/* ── Current stage guide ── */}
      {curX > 0 && (
        <line x1={curX} y1={PT} x2={curX} y2={PT + chartH}
          stroke="#f59e0b" strokeWidth="1" strokeDasharray="4,3"
          opacity="0.3" clipPath={`url(#clip-${uid})`}
        />
      )}

      {/* ── Plan area fill ── */}
      <path d={planArea} fill={`url(#pg-${uid})`} clipPath={`url(#clip-${uid})`} />

      {/* ── Plan T3 line ── */}
      <path d={planPath} fill="none"
        stroke="#22d3ee"
        strokeWidth={hasActual ? 1.2 : 2}
        strokeLinejoin="round"
        opacity={hasActual ? 0.28 : 0.85}
        clipPath={`url(#clip-${uid})`}
      />

      {/* ── Base (trade_start) dashed ── */}
      <path d={basePath} fill="none"
        stroke="#c9a84c" strokeWidth="0.8"
        strokeDasharray="4,6" opacity="0.18"
        clipPath={`url(#clip-${uid})`}
      />

      {/* ── Actual area fill ── */}
      {hasActual && (
        <path d={actualArea} fill={`url(#ag-${uid})`}
          clipPath={`url(#clip-${uid})`}
        />
      )}

      {/* ── Actual line — glow layer ── */}
      {hasActual && (
        <path d={actualPath} fill="none"
          stroke={liveColor} strokeWidth="6"
          opacity="0.12"
          filter={`url(#glow-${uid})`}
          clipPath={`url(#clip-${uid})`}
        />
      )}
      {/* ── Actual line — main ── */}
      {hasActual && (
        <path d={actualPath} fill="none"
          stroke={liveColor} strokeWidth="2.6"
          strokeLinejoin="round" strokeLinecap="round"
          filter={`url(#softglow-${uid})`}
          clipPath={`url(#clip-${uid})`}
        />
      )}

      {/* ── Phase labels ── */}
      {bands.map((b, i) => {
        const midX = (b.x0 + b.x1) / 2
        if (b.x1 - b.x0 < 20) return null
        return (
          <text key={`pl-${i}`} x={midX} y={PT + 9}
            textAnchor="middle" fontSize="7" fill={b.color}
            opacity="0.55" fontWeight="700" letterSpacing="0.3">
            {b.label.split(' ')[0]}
          </text>
        )
      })}

      {/* ── Pulsing dot (live) ── */}
      {dotX >= 0 && !done && (
        <>
          {/* Outer pulse */}
          <circle cx={dotX} cy={dotY} r="4" fill={liveColor} fillOpacity="0">
            <animate attributeName="r" values="4;14;4" dur="2s" repeatCount="indefinite" />
            <animate attributeName="fill-opacity" values="0.18;0;0.18" dur="2s" repeatCount="indefinite" />
          </circle>
          {/* Ring */}
          <circle cx={dotX} cy={dotY} r="6" fill="none"
            stroke={liveColor} strokeWidth="1" strokeOpacity="0.4"
            filter={`url(#softglow-${uid})`}
          />
          {/* Core */}
          <circle cx={dotX} cy={dotY} r="4.5"
            fill={liveColor} stroke="#0b1120" strokeWidth="1.8"
            filter={`url(#glow-${uid})`}
          />
          <circle cx={dotX} cy={dotY} r="1.8" fill="#fff" opacity="0.85" />

          {/* Capital tooltip */}
          {tipVal > 0 && (() => {
            const label = fmtK(tipVal)
            const lw = label.length * 6 + 12
            const tx = clamp(dotX - lw / 2, PL, W - PR - lw)
            return (
              <g>
                <rect x={tx} y={dotY - 21} width={lw} height={14}
                  rx="4" fill="#0b1120" stroke={liveColor}
                  strokeWidth="0.8" opacity="0.95"
                />
                <text x={tx + lw / 2} y={dotY - 10.5}
                  textAnchor="middle" fontSize="8"
                  fill={liveColor} fontFamily="ui-monospace,monospace" fontWeight="700">
                  {label}
                </text>
              </g>
            )
          })()}
        </>
      )}

      {/* ── Done marker ── */}
      {dotX >= 0 && done && (
        <>
          <circle cx={dotX} cy={dotY} r="10" fill="#4ade80" fillOpacity="0.12" />
          <circle cx={dotX} cy={dotY} r="6"
            fill="#4ade80" stroke="#0b1120" strokeWidth="2"
            filter={`url(#glow-${uid})`}
          />
          <text x={dotX} y={dotY + 4}
            textAnchor="middle" fontSize="8" fill="#0b1120" fontWeight="900">
            ✓
          </text>
        </>
      )}

      {/* ── Legend ── */}
      <g transform={`translate(${PL}, ${H - 8})`}>
        <line x1="0" y1="0" x2="16" y2="0" stroke="#22d3ee" strokeWidth="1.5" opacity="0.35" />
        <text x="19" y="4" fontSize="8" fill="#22d3ee" opacity="0.4">Plan T3</text>
        {hasActual && (
          <>
            <line x1="68" y1="0" x2="84" y2="0" stroke={liveColor} strokeWidth="2.2" />
            <circle cx="76" cy="-1" r="2" fill={liveColor} />
            <text x="87" y="4" fontSize="8" fill={liveColor} fontWeight="700">
              {done ? 'Completed ✓' : 'Actual'}
            </text>
          </>
        )}
        <line x1="160" y1="0" x2="174" y2="0"
          stroke="#c9a84c" strokeWidth="0.8" strokeDasharray="3,3" opacity="0.25" />
        <text x="177" y="4" fontSize="8" fill="#c9a84c" opacity="0.3">Base</text>
      </g>
    </svg>
  )
}
