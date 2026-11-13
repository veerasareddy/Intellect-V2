/**
 * Colored text for positive/negative values.
 * Green for positive, red for negative, muted for zero/null.
 */

interface Props {
  value: number | null | undefined
  prefix?: string
  suffix?: string
  decimals?: number
  showSign?: boolean
}

export function DeltaText({ value, prefix = '', suffix = '', decimals = 2, showSign = true }: Props) {
  if (value == null) {
    return <span style={{ color: '#64748b' }}>—</span>
  }

  const isPositive = value > 0
  const isNegative = value < 0
  const color = isPositive ? '#22c55e' : isNegative ? '#ef4444' : '#94a3b8'
  const sign = showSign && isPositive ? '+' : ''
  const formatted = value.toFixed(decimals)

  return (
    <span style={{ color, fontWeight: 600, fontVariantNumeric: 'tabular-nums' }}>
      {prefix}{sign}{formatted}{suffix}
    </span>
  )
}
