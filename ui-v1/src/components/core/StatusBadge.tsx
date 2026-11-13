/**
 * Status badge with colored background.
 * Replaces the basic one with proper styling.
 */

import type { Freshness } from '../../types/ws'

type BadgeVariant = Freshness | 'ready' | 'loading' | 'failed' | 'closed' | 'partial'

const styles: Record<BadgeVariant, { bg: string; color: string; border: string }> = {
  live: { bg: '#16a34a22', color: '#22c55e', border: '#22c55e44' },
  ready: { bg: '#16a34a22', color: '#22c55e', border: '#22c55e44' },
  warming: { bg: '#ca8a0422', color: '#eab308', border: '#eab30844' },
  loading: { bg: '#ca8a0422', color: '#eab308', border: '#eab30844' },
  partial: { bg: '#ca8a0422', color: '#eab308', border: '#eab30844' },
  stale: { bg: '#ca8a0422', color: '#eab308', border: '#eab30844' },
  disconnected: { bg: '#dc262622', color: '#ef4444', border: '#ef444444' },
  error: { bg: '#dc262622', color: '#ef4444', border: '#ef444444' },
  failed: { bg: '#dc262622', color: '#ef4444', border: '#ef444444' },
  closed: { bg: '#64748b22', color: '#94a3b8', border: '#94a3b844' },
}

interface Props {
  status: string
  label?: string
}

export function StatusBadge({ status, label }: Props) {
  const key = status.toLowerCase() as BadgeVariant
  const style = styles[key] || styles.disconnected
  const text = label ?? status.toUpperCase()

  return (
    <span
      style={{
        display: 'inline-flex',
        alignItems: 'center',
        padding: '1px 8px',
        borderRadius: 8,
        fontSize: 9,
        fontWeight: 700,
        letterSpacing: '0.5px',
        background: style.bg,
        color: style.color,
        border: `1px solid ${style.border}`,
      }}
    >
      {text}
    </span>
  )
}
