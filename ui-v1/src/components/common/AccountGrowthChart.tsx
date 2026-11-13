/**
 * AccountGrowthChart — Elite-grade account growth / equity curve visualization.
 *
 * Anchored to wealth_seed (W1 start_capital) so Portfolio, Analytics, and
 * Review all show the same curve shape. Supports optional T1/T2/T3 milestone
 * markers from the wealth plan.
 *
 * Two modes:
 *   - Standard: trades[] with pnl/realized_pnl fields + startingBalance
 *   - Equity points: equityPoints[] with capital field (pre-computed absolute values)
 */

export interface MilestoneMarker {
  label: string   // "T1", "T2", "T3"
  value: number   // absolute capital value
  color: string
}

interface EquityPoint {
  capital?: number | null
  cumulative_pnl?: number | null
  label?: string | null
  trade_id?: string | null
}

interface AccountGrowthChartProps {
  // Standard mode: raw trade list
  trades?: Array<{ pnl?: number | null; realized_pnl?: number | null }>
  startingBalance?: number
  // Equity-point mode: pre-computed points from analytics endpoint
  equityPoints?: EquityPoint[]
  // Shared
  title?: string
  width?: number
  height?: number
  showStartingBalance?: boolean
  milestones?: MilestoneMarker[]
}

function formatMoney(value: number, includeSign = false): string {
  const sign = includeSign ? (value >= 0 ? '+' : '') : ''
  return `${sign}$${Math.round(value).toLocaleString('en-US')}`
}

export function AccountGrowthChart({
  trades,
  startingBalance = 0,
  equityPoints,
  title = 'ACCOUNT GROWTH',
  width = 280,
  height = 90,
  showStartingBalance = true,
  milestones,
}: AccountGrowthChartProps) {
  // ── Resolve cumulative capital series ──
  let cumulative: number[] = []

  if (equityPoints && equityPoints.length > 0) {
    // Equity-point mode: use pre-computed absolute capital values
    cumulative = equityPoints
      .map(p => p.capital ?? (startingBalance + (p.cumulative_pnl ?? 0)))
      .filter(v => Number.isFinite(v))
  } else if (trades && trades.length > 0) {
    // Standard mode: build from trade P&L list
    const closedTrades = trades.filter(t => (t.pnl ?? t.realized_pnl) != null)
    const pnlList = closedTrades.map(t => t.pnl ?? t.realized_pnl ?? 0).reverse()
    let running = startingBalance
    for (const p of pnlList) {
      running += p
      cumulative.push(running)
    }
  }

  if (cumulative.length === 0) {
    return (
      <div style={{ textAlign: 'center', padding: '20px 10px' }}>
        <div style={{ color: '#64748b', fontSize: '0.65rem', fontWeight: 700, letterSpacing: '0.5px', marginBottom: 8 }}>
          {title}
        </div>
        <div style={{ color: '#475569', fontSize: '0.72rem' }}>No closed trades yet</div>
      </div>
    )
  }

  if (cumulative.length === 1) {
    const singleValue = cumulative[0]
    const change = singleValue - startingBalance
    const lineColor = change >= 0 ? '#22c55e' : '#ef4444'
    return (
      <div>
        <div style={{ color: '#64748b', fontSize: '0.65rem', fontWeight: 700, letterSpacing: '0.5px', marginBottom: 2, textAlign: 'center' }}>{title}</div>
        <div style={{ textAlign: 'center', marginBottom: 4 }}>
          <span style={{ color: '#edf3ff', fontSize: '1.1rem', fontWeight: 800, fontFamily: 'ui-monospace, monospace' }}>{formatMoney(singleValue)}</span>
          <span style={{ color: lineColor, fontSize: '0.75rem', fontWeight: 700, marginLeft: 6 }}>{formatMoney(change, true)}</span>
        </div>
        <div style={{ textAlign: 'center', padding: '20px 0', color: '#64748b', fontSize: '0.7rem' }}>1 closed trade • Need more data for chart</div>
      </div>
    )
  }

  const pad = 4
  const baseline = showStartingBalance ? startingBalance : Math.min(...cumulative)
  const allValues = [...cumulative, baseline]
  if (milestones) milestones.forEach(m => allValues.push(m.value))
  const minY = Math.min(...allValues)
  const maxY = Math.max(...allValues)
  const rangeY = maxY - minY || 1

  const toSvgY = (v: number) => height - pad - ((v - minY) / rangeY) * (height - pad * 2)
  const toSvgX = (i: number, total: number) => pad + (i / Math.max(total - 1, 1)) * (width - pad * 2)

  const points = cumulative.map((v, i) => `${toSvgX(i, cumulative.length)},${toSvgY(v)}`)
  const lastVal = cumulative[cumulative.length - 1]
  const change = lastVal - startingBalance
  const lineColor = change >= 0 ? '#22c55e' : '#ef4444'
  const fillColor = change >= 0 ? '#22c55e15' : '#ef444415'

  // Baseline Y (seed line)
  const baselineY = toSvgY(baseline)

  return (
    <div>
      <div style={{ color: '#64748b', fontSize: '0.65rem', fontWeight: 700, letterSpacing: '0.5px', marginBottom: 2, textAlign: 'center' }}>{title}</div>
      <div style={{ textAlign: 'center', marginBottom: 4 }}>
        <span style={{ color: '#edf3ff', fontSize: '1.1rem', fontWeight: 800, fontFamily: 'ui-monospace, monospace' }}>{formatMoney(lastVal)}</span>
        <span style={{ color: lineColor, fontSize: '0.75rem', fontWeight: 700, marginLeft: 6 }}>{formatMoney(change, true)}</span>
      </div>
      <svg width="100%" viewBox={`0 0 ${width} ${height}`} preserveAspectRatio="none" style={{ display: 'block', overflow: 'visible' }}>
        {/* Seed / baseline reference line */}
        {showStartingBalance && startingBalance > 0 && (
          <line
            x1={pad} y1={baselineY} x2={width - pad} y2={baselineY}
            stroke="#c9a84c33" strokeWidth="0.8" strokeDasharray="3 3"
          />
        )}

        {/* Milestone horizontal lines (T1/T2/T3) */}
        {milestones?.map((m) => {
          const my = toSvgY(m.value)
          return (
            <g key={m.label}>
              <line x1={pad} y1={my} x2={width - pad} y2={my}
                stroke={m.color + '55'} strokeWidth="0.8" strokeDasharray="4 3" />
              <text x={width - pad + 2} y={my + 3} fontSize="5" fill={m.color} fontWeight="700"
                style={{ fontFamily: 'ui-monospace, monospace' }}>
                {m.label}
              </text>
            </g>
          )
        })}

        {/* Area fill */}
        <polygon
          points={`${pad},${height - pad} ${points.join(' ')} ${width - pad},${height - pad}`}
          fill={fillColor}
        />
        {/* Equity line */}
        <polyline
          points={points.join(' ')}
          fill="none"
          stroke={lineColor}
          strokeWidth="1.5"
          strokeLinejoin="round"
        />
        {/* End point dot */}
        {(() => {
          const lp = points[points.length - 1].split(',')
          return <circle cx={lp[0]} cy={lp[1]} r="2.5" fill={lineColor} />
        })()}
      </svg>
      <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: '0.58rem', color: '#475569', padding: '0 4px' }}>
        {showStartingBalance && startingBalance > 0
          ? <span>{formatMoney(startingBalance)}</span>
          : <span>Trade 1</span>}
        <span>{cumulative.length} closed trades</span>
      </div>
    </div>
  )
}
