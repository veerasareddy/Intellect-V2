/**
 * CandidateCard — displays a pre-trade candidate signal.
 *
 * Shows: Candidate Ref (via TradeRefBadge), symbol, direction, strategy,
 * timestamp, status. Handles missing fields with "partial data" indicator.
 */

import { TradeRefBadge } from '../TradeRefBadge'

export interface CandidateView {
  candidate_ref?: string | null
  legacy_trade_id?: string | null
  underlying_symbol?: string | null
  direction?: string | null
  instrument_type?: string | null
  strategy_name?: string | null
  signal_timestamp?: string | null
  current_stage?: string | null
  signal_status?: string | null
  environment?: string | null
  partial_data?: boolean
  details?: Record<string, unknown> | null
}

function formatTimestamp(ts?: string | null): string {
  if (!ts) return '—'
  try {
    const d = new Date(ts)
    return d.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' })
  } catch {
    return '—'
  }
}

function directionLabel(direction?: string | null, instrumentType?: string | null): string {
  if (instrumentType) {
    const upper = instrumentType.toUpperCase()
    if (upper === 'CALL' || upper === 'PUT') return upper
  }
  if (direction) {
    const upper = direction.toUpperCase()
    if (upper === 'BULLISH') return 'CALL'
    if (upper === 'BEARISH') return 'PUT'
    return upper
  }
  return '—'
}

export function CandidateCard({ candidate }: { candidate: CandidateView }) {
  const {
    candidate_ref,
    legacy_trade_id,
    underlying_symbol,
    direction,
    instrument_type,
    strategy_name,
    signal_timestamp,
    signal_status,
    environment,
    partial_data,
  } = candidate

  const hasPartialData = partial_data || (!underlying_symbol && !strategy_name)
  const dir = directionLabel(direction, instrument_type)
  const dirColor = dir === 'CALL' ? '#22c55e' : dir === 'PUT' ? '#ef4444' : '#a9b7d4'

  return (
    <div
      className="candidate-card"
      style={{
        background: 'linear-gradient(135deg, #131b2e 0%, #0f172a 100%)',
        border: '1px solid #1e293b',
        borderRadius: 10,
        padding: '14px 16px',
        display: 'flex',
        flexDirection: 'column',
        gap: 8,
      }}
    >
      {/* Top row: ref + symbol + direction */}
      <div style={{ display: 'flex', alignItems: 'center', gap: 10, flexWrap: 'wrap' }}>
        <TradeRefBadge
          tradeId={legacy_trade_id}
          candidateRef={candidate_ref}
          environment={environment}
        />
        <span style={{ color: '#edf3ff', fontWeight: 600, fontSize: '0.92rem' }}>
          {underlying_symbol || '—'}
        </span>
        <span style={{ color: dirColor, fontWeight: 600, fontSize: '0.82rem' }}>
          {dir}
        </span>
        {hasPartialData && (
          <span style={{
            fontSize: '0.72rem', color: '#f59e0b', background: 'rgba(245,158,11,0.1)',
            padding: '1px 6px', borderRadius: 4, border: '1px solid rgba(245,158,11,0.25)',
          }}>
            partial data
          </span>
        )}
      </div>

      {/* Details row */}
      <div style={{ display: 'flex', gap: 16, flexWrap: 'wrap', fontSize: '0.84rem' }}>
        <span style={{ color: '#a9b7d4' }}>
          Strategy: <span style={{ color: '#edf3ff' }}>{strategy_name || '—'}</span>
        </span>
        <span style={{ color: '#a9b7d4' }}>
          Signal: <span style={{ color: '#edf3ff' }}>{formatTimestamp(signal_timestamp)}</span>
        </span>
        <span style={{ color: '#a9b7d4' }}>
          Status: <span style={{ color: '#7cb4ff' }}>{signal_status || '—'}</span>
        </span>
      </div>
    </div>
  )
}
