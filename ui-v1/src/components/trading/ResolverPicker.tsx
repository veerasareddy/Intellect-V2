/**
 * ResolverPicker — disambiguation UI when a deep link matches multiple trades.
 *
 * Shows timestamp, symbol, environment, strategy per match.
 * User picks one → navigates to story tab.
 *
 * Validates: Requirements 5.4
 */

import { TradeRefBadge } from '../TradeRefBadge'

export interface ResolverMatch {
  trade_id: string
  session_trade_num?: number | null
  candidate_ref?: string | null
  timestamp?: string | null
  symbol?: string | null
  environment?: string | null
  strategy_name?: string | null
  current_stage?: string | null
}

interface ResolverPickerProps {
  query: string
  matches: ResolverMatch[]
  onSelect: (tradeId: string) => void
}

function formatTs(ts?: string | null): string {
  if (!ts) return '—'
  try {
    return new Date(ts).toLocaleString([], {
      month: 'short', day: 'numeric',
      hour: '2-digit', minute: '2-digit',
    })
  } catch {
    return '—'
  }
}

export function ResolverPicker({ query, matches, onSelect }: ResolverPickerProps) {
  return (
    <div style={{ padding: '12px 0' }}>
      <div style={{ color: '#a9b7d4', fontSize: '0.88rem', marginBottom: 12 }}>
        Multiple matches for <span style={{ color: '#c9a84c', fontWeight: 600 }}>"{query}"</span> — pick one:
      </div>
      <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
        {matches.map((m) => (
          <button
            key={m.trade_id}
            type="button"
            onClick={() => onSelect(m.trade_id)}
            style={{
              background: 'linear-gradient(135deg, #131b2e 0%, #0f172a 100%)',
              border: '1px solid #1e293b',
              borderRadius: 8,
              padding: '10px 14px',
              cursor: 'pointer',
              display: 'flex',
              alignItems: 'center',
              gap: 12,
              flexWrap: 'wrap',
              textAlign: 'left',
              color: '#edf3ff',
              fontSize: '0.86rem',
              transition: 'border-color 0.15s',
            }}
            onMouseEnter={(e) => { (e.currentTarget as HTMLElement).style.borderColor = '#c9a84c44' }}
            onMouseLeave={(e) => { (e.currentTarget as HTMLElement).style.borderColor = '#1e293b' }}
          >
            <TradeRefBadge
              tradeId={m.trade_id}
              sessionTradeNum={m.session_trade_num}
              candidateRef={m.candidate_ref}
              environment={m.environment}
              linkToTimeline={false}
              compact
            />
            <span style={{ color: '#a9b7d4' }}>{m.symbol || '—'}</span>
            <span style={{ color: '#64748b' }}>{m.strategy_name || '—'}</span>
            <span style={{ color: '#64748b', fontSize: '0.78rem' }}>{formatTs(m.timestamp)}</span>
          </button>
        ))}
      </div>
    </div>
  )
}
