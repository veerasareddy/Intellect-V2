/**
 * TradeActionCard — displays an active in-flight trade with live P/L.
 *
 * Shows: session_trade_num (via TradeRefBadge), symbol, direction, entry,
 * current price, P/L, stop, target, risk remaining, elapsed time, next-event.
 * Missing stop → "—" with "No stop configured"
 * Missing target → "—" with "No target set"
 * Risk remaining only when stop is known.
 */

import { TradeRefBadge } from '../TradeRefBadge'

export interface ActiveTradeView {
  trade_id?: string | null
  session_trade_num?: number | null
  candidate_ref?: string | null
  underlying_symbol?: string | null
  direction?: string | null
  entry_price?: number | null
  current_price?: number | null
  unrealized_pnl?: number | null
  unrealized_pnl_pct?: number | null
  stop_price?: number | null
  target_price?: number | null
  risk_remaining_dollars?: number | null
  risk_remaining_pct?: number | null
  elapsed_seconds?: number | null
  next_event?: string | null
  current_stage?: string | null
  environment?: string | null
  strategy_name?: string | null
  option_symbol?: string | null
  stop_available?: boolean | null
  target_available?: boolean | null
}

function fmt(val: number | null | undefined, decimals = 2): string {
  if (val == null) return '—'
  return val.toFixed(decimals)
}

function fmtPnl(val: number | null | undefined): string {
  if (val == null) return '—'
  const sign = val >= 0 ? '+' : ''
  return `${sign}$${val.toFixed(2)}`
}

function pnlColor(val: number | null | undefined): string {
  if (val == null) return '#a9b7d4'
  return val >= 0 ? '#22c55e' : '#ef4444'
}

function formatElapsed(seconds: number | null | undefined): string {
  if (seconds == null) return '—'
  const m = Math.floor(seconds / 60)
  const s = Math.floor(seconds % 60)
  if (m >= 60) {
    const h = Math.floor(m / 60)
    const rm = m % 60
    return `${h}h ${rm}m`
  }
  return `${m}m ${s}s`
}

function dirLabel(direction?: string | null): string {
  if (!direction) return '—'
  const upper = direction.toUpperCase()
  if (upper === 'BULLISH') return 'LONG'
  if (upper === 'BEARISH') return 'SHORT'
  return upper
}

export function TradeActionCard({ trade }: { trade: ActiveTradeView }) {
  const {
    trade_id, session_trade_num, candidate_ref, underlying_symbol,
    direction, entry_price, current_price, unrealized_pnl,
    stop_price, target_price, risk_remaining_dollars,
    elapsed_seconds, next_event, environment,
  } = trade

  const stopAvailable = stop_price != null
  const targetAvailable = target_price != null
  const dir = dirLabel(direction)
  const dirColor = dir === 'LONG' ? '#22c55e' : dir === 'SHORT' ? '#ef4444' : '#a9b7d4'

  return (
    <div
      className="trade-action-card"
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
      {/* Top row: ref + symbol + direction + P/L */}
      <div style={{ display: 'flex', alignItems: 'center', gap: 10, flexWrap: 'wrap' }}>
        <TradeRefBadge
          tradeId={trade_id}
          sessionTradeNum={session_trade_num}
          candidateRef={candidate_ref}
          environment={environment}
        />
        <span style={{ color: '#edf3ff', fontWeight: 600, fontSize: '0.92rem' }}>
          {underlying_symbol || '—'}
        </span>
        <span style={{ color: dirColor, fontWeight: 600, fontSize: '0.82rem' }}>
          {dir}
        </span>
        <span style={{ color: pnlColor(unrealized_pnl), fontWeight: 700, fontSize: '0.92rem', marginLeft: 'auto' }}>
          {fmtPnl(unrealized_pnl)}
        </span>
      </div>

      {/* Price row */}
      <div style={{ display: 'flex', gap: 16, flexWrap: 'wrap', fontSize: '0.84rem' }}>
        <span style={{ color: '#a9b7d4' }}>
          Entry: <span style={{ color: '#edf3ff' }}>{fmt(entry_price)}</span>
        </span>
        <span style={{ color: '#a9b7d4' }}>
          Current: <span style={{ color: '#edf3ff' }}>{fmt(current_price)}</span>
        </span>
        <span style={{ color: '#a9b7d4' }}>
          Elapsed: <span style={{ color: '#edf3ff' }}>{formatElapsed(elapsed_seconds)}</span>
        </span>
      </div>

      {/* Stop / Target / Risk row */}
      <div style={{ display: 'flex', gap: 16, flexWrap: 'wrap', fontSize: '0.84rem' }}>
        <span style={{ color: '#a9b7d4' }}>
          Stop:{' '}
          {stopAvailable ? (
            <span style={{ color: '#ef4444' }}>{fmt(stop_price)}</span>
          ) : (
            <span style={{ color: '#64748b', fontStyle: 'italic' }}>— No stop configured</span>
          )}
        </span>
        <span style={{ color: '#a9b7d4' }}>
          Target:{' '}
          {targetAvailable ? (
            <span style={{ color: '#22c55e' }}>{fmt(target_price)}</span>
          ) : (
            <span style={{ color: '#64748b', fontStyle: 'italic' }}>— No target set</span>
          )}
        </span>
        <span style={{ color: '#a9b7d4' }}>
          Risk:{' '}
          {stopAvailable && risk_remaining_dollars != null ? (
            <span style={{ color: '#f59e0b' }}>${fmt(risk_remaining_dollars)}</span>
          ) : (
            <span style={{ color: '#64748b' }}>—</span>
          )}
        </span>
      </div>

      {/* Next event */}
      {next_event && (
        <div style={{ fontSize: '0.82rem', color: '#7cb4ff' }}>
          Next: {next_event}
        </div>
      )}
    </div>
  )
}
