/**
 * Circular gauge showing day trades remaining (PDT rule).
 * IBKR returns -1 for unlimited (accounts over $25k or paper).
 * Max is 3 for PDT-restricted accounts.
 */
export function DayTradesGauge({ remaining }: { remaining: number | null | undefined }) {
  const max = 3
  const available = remaining != null
  const unlimited = available && remaining < 0

  // For unlimited accounts, show full ring
  const value = unlimited ? max : (remaining ?? 0)
  const ratio = available ? Math.min(value / max, 1) : 0

  // SVG circle math
  const size = 96
  const stroke = 7
  const radius = (size - stroke) / 2
  const circumference = 2 * Math.PI * radius
  const dashOffset = circumference * (1 - ratio)

  // Color: cyan for unlimited, green 2-3, amber 1, red 0
  const arcColor = !available
    ? '#334155'
    : unlimited
      ? '#67b8e3'
      : value >= 2
        ? '#7fb8a0'
        : value === 1
          ? '#e2c87a'
          : '#d4807a'

  const labelColor = !available ? '#64748b' : arcColor

  return (
    <div className="day-trades-gauge">
      <svg width={size} height={size} viewBox={`0 0 ${size} ${size}`}>
        {/* Background track */}
        <circle
          cx={size / 2}
          cy={size / 2}
          r={radius}
          fill="none"
          stroke="#1e293b"
          strokeWidth={stroke}
        />
        {/* Filled arc */}
        <circle
          cx={size / 2}
          cy={size / 2}
          r={radius}
          fill="none"
          stroke={arcColor}
          strokeWidth={stroke}
          strokeLinecap="round"
          strokeDasharray={circumference}
          strokeDashoffset={dashOffset}
          transform={`rotate(-90 ${size / 2} ${size / 2})`}
          style={{ transition: 'stroke-dashoffset 0.6s ease, stroke 0.3s ease' }}
        />
        {/* Center text */}
        <text
          x={size / 2}
          y={unlimited ? size / 2 : size / 2 - 4}
          textAnchor="middle"
          dominantBaseline="central"
          fill={labelColor}
          fontSize={unlimited ? '32' : '26'}
          fontWeight="900"
          fontFamily="inherit"
        >
          {!available ? '—' : unlimited ? '∞' : value}
        </text>
        {!unlimited && (
          <text
            x={size / 2}
            y={size / 2 + 18}
            textAnchor="middle"
            dominantBaseline="central"
            fill="#64748b"
            fontSize="8"
            letterSpacing="1"
            fontFamily="inherit"
          >
            OF {max}
          </text>
        )}
      </svg>
      <div className="day-trades-gauge-label">DAY TRADES LEFT THIS WEEK</div>
    </div>
  )
}
