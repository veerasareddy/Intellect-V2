/**
 * ReconnectingBanner — displays "Reconnecting..." when WebSocket is disconnected.
 *
 * On reconnect: parent hook fetches full state via GET /api/views/trade-center,
 * replaces local state entirely, then resumes incremental WebSocket updates.
 *
 * Validates: Requirements 15.5
 */

import { useLiveStore } from '../../store/liveStore'
import { selectConnection } from '../../store/liveStore'

export function ReconnectingBanner({ channel = 'trade-center' }: { channel?: string }) {
  const state = useLiveStore(selectConnection(channel))

  if (state === 'connected' || state === 'connecting') return null

  return (
    <div
      role="alert"
      style={{
        background: 'rgba(245, 158, 11, 0.12)',
        border: '1px solid rgba(245, 158, 11, 0.3)',
        borderRadius: 8,
        padding: '8px 16px',
        color: '#f59e0b',
        fontSize: '0.84rem',
        fontWeight: 600,
        display: 'flex',
        alignItems: 'center',
        gap: 8,
        marginBottom: 12,
      }}
    >
      <span style={{ animation: 'pulse 1.5s ease-in-out infinite' }}>⟳</span>
      Reconnecting to live updates...
    </div>
  )
}
