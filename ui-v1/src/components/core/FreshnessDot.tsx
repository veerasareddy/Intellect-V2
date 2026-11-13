/**
 * Pulsing dot indicator for freshness state.
 * live = green pulsing, warming = yellow, stale = yellow static, disconnected/error = red
 */

import type { Freshness } from '../../types/ws'

const colors: Record<Freshness, string> = {
  live: '#22c55e',
  warming: '#eab308',
  stale: '#eab308',
  disconnected: '#ef4444',
  error: '#ef4444',
}

export function FreshnessDot({ status, size = 8 }: { status: Freshness; size?: number }) {
  const color = colors[status] || colors.disconnected
  const pulse = status === 'live'

  return (
    <span
      style={{
        display: 'inline-block',
        width: size,
        height: size,
        borderRadius: '50%',
        backgroundColor: color,
        animation: pulse ? 'freshness-pulse 1.5s ease-in-out infinite' : undefined,
        flexShrink: 0,
      }}
      title={status}
    />
  )
}
