/**
 * Explains why a data surface is empty.
 *
 * Charts, option chains and the delta ladder are fed only from a live broker
 * session. When there is none, the backend used to answer HTTP 200 with an empty
 * array and this UI swallowed it (`catch { /* skip failed TF *\/ }`), so the user
 * saw a blank chart with no indication whether the platform was broken, still
 * loading, or simply waiting for them to connect a broker. That ambiguity is why
 * a correctly-installed build was reported as untrustworthy.
 *
 * The backend now returns an `availability` object on those endpoints. This
 * renders it. Nothing is shown when data is flowing.
 */

export type DataState =
  | 'OK'
  | 'NO_BROKER'
  | 'NOT_ENTITLED'
  | 'WARMING'
  | 'MARKET_CLOSED'

export interface Availability {
  state: DataState
  reason: string
  detail?: string
  broker?: string
  hint?: string
}

const STYLES: Record<DataState, { color: string; bg: string; border: string; icon: string }> = {
  OK:            { color: '#4ade80', bg: 'rgba(34,197,94,0.06)',  border: 'rgba(34,197,94,0.25)',  icon: '✓' },
  NO_BROKER:     { color: '#fca5a5', bg: 'rgba(239,68,68,0.06)',  border: 'rgba(239,68,68,0.25)',  icon: '🔌' },
  NOT_ENTITLED:  { color: '#fbbf24', bg: 'rgba(245,158,11,0.07)', border: 'rgba(245,158,11,0.3)',  icon: '🔒' },
  WARMING:       { color: '#93c5fd', bg: 'rgba(59,130,246,0.06)', border: 'rgba(59,130,246,0.25)', icon: '⏳' },
  MARKET_CLOSED: { color: '#94a3b8', bg: 'rgba(100,116,139,0.06)', border: 'rgba(100,116,139,0.25)', icon: '🌙' },
}

export function DataAvailabilityBanner({
  availability,
  compact = false,
}: {
  availability?: Availability | null
  compact?: boolean
}) {
  // Nothing to say when data is flowing, or when the backend did not report
  // (older build) — never invent a problem.
  if (!availability || availability.state === 'OK') return null

  const s = STYLES[availability.state] ?? STYLES.WARMING

  if (compact) {
    return (
      <div
        role="status"
        style={{
          display: 'flex', alignItems: 'center', gap: 6,
          padding: '4px 8px', borderRadius: 6, fontSize: 10,
          background: s.bg, border: `1px solid ${s.border}`, color: s.color,
        }}
      >
        <span aria-hidden="true">{s.icon}</span>
        <span style={{ fontWeight: 600 }}>{availability.reason}</span>
      </div>
    )
  }

  return (
    <div
      role="status"
      aria-live="polite"
      style={{
        padding: '12px 16px', borderRadius: 10, marginBottom: 12,
        background: s.bg, border: `1px solid ${s.border}`,
      }}
    >
      <div style={{ display: 'flex', alignItems: 'flex-start', gap: 10 }}>
        <span aria-hidden="true" style={{ fontSize: 16, lineHeight: '20px' }}>{s.icon}</span>
        <div style={{ minWidth: 0 }}>
          <div style={{ fontSize: 13, fontWeight: 700, color: s.color }}>
            {availability.reason}
            {availability.broker ? (
              <span style={{ marginLeft: 8, fontSize: 10, fontWeight: 500, color: '#94a3b8' }}>
                via {availability.broker}
              </span>
            ) : null}
          </div>
          {availability.detail ? (
            <div style={{ fontSize: 11, color: '#cbd5e1', marginTop: 4, lineHeight: 1.5 }}>
              {availability.detail}
            </div>
          ) : null}
          {availability.hint ? (
            <div style={{ fontSize: 11, color: '#94a3b8', marginTop: 6, lineHeight: 1.5 }}>
              {availability.hint}
            </div>
          ) : null}
        </div>
      </div>
    </div>
  )
}

export default DataAvailabilityBanner
