/**
 * PositionsTable — Aggregated positions from ALL connected brokers.
 *
 * Shows: Symbol, Strike, Right, Qty, Entry, P&L, Broker badge.
 * "Close" button pre-fills order ticket with SELL for that position.
 * Footer: subtotals per broker + grand total P&L.
 * Auto-refreshes every 10 seconds.
 */
import { useEffect, useState, useCallback } from 'react'
import { fetchAllPositions, type BrokerPosition } from '../../services/manualOrdersApi'

const BROKER_BADGE: Record<string, { color: string; label: string }> = {
  ibkr: { color: '#c9a84c', label: 'IBKR' },
  tradier: { color: '#c9a84c', label: 'TDR' },
  tastytrade: { color: '#c9a84c', label: 'TT' },
  zerodha: { color: '#c9a84c', label: 'ZRD' },
  saxo: { color: '#c9a84c', label: 'SAXO' },
}

function formatPnl(pnl: number): { text: string; color: string } {
  if (pnl === 0) return { text: '$0', color: 'rgba(255,255,255,0.5)' }
  const sign = pnl > 0 ? '+' : ''
  return {
    text: `${sign}$${pnl.toFixed(0)}`,
    color: pnl > 0 ? '#22c55e' : '#ef4444',
  }
}

interface PositionsTableProps {
  onClose?: (position: BrokerPosition) => void
}

export function PositionsTable({ onClose }: PositionsTableProps) {
  const [positions, setPositions] = useState<BrokerPosition[]>([])
  const [loading, setLoading] = useState(true)

  const refresh = useCallback(async () => {
    const data = await fetchAllPositions()
    setPositions(data.positions)
    setLoading(false)
  }, [])

  useEffect(() => {
    refresh()
    const interval = setInterval(refresh, 10_000)
    return () => clearInterval(interval)
  }, [refresh])

  if (loading && positions.length === 0) {
    return (
      <div style={{ padding: 16, opacity: 0.5, fontSize: 12, textAlign: 'center' }}>
        Loading positions...
      </div>
    )
  }

  if (positions.length === 0) {
    return (
      <div style={{ padding: 20, textAlign: 'center', opacity: 0.4, fontSize: 13 }}>
        No open positions
      </div>
    )
  }

  // Sort by P&L (worst first)
  const sorted = [...positions].sort((a, b) => a.unrealized_pnl - b.unrealized_pnl)

  // Subtotals per broker
  const brokerTotals: Record<string, number> = {}
  for (const pos of positions) {
    brokerTotals[pos.broker] = (brokerTotals[pos.broker] || 0) + pos.unrealized_pnl
  }
  const grandTotal = Object.values(brokerTotals).reduce((a, b) => a + b, 0)

  return (
    <div>
      {/* Header */}
      <div
        style={{
          display: 'grid',
          gridTemplateColumns: '1fr 70px 35px 40px 65px 60px 60px 50px',
          gap: 4,
          padding: '4px 8px',
          fontSize: 10,
          fontWeight: 600,
          color: 'rgba(255,255,255,0.4)',
          textTransform: 'uppercase',
          letterSpacing: '0.5px',
          borderBottom: '1px solid rgba(255,255,255,0.06)',
        }}
      >
        <span>Symbol</span>
        <span>Strike</span>
        <span>R</span>
        <span>Qty</span>
        <span>Entry</span>
        <span>P&L</span>
        <span>Broker</span>
        <span></span>
      </div>

      {/* Rows */}
      {sorted.map((pos, i) => {
        const pnl = formatPnl(pos.unrealized_pnl)
        const badge = BROKER_BADGE[pos.broker] || { color: '#9ca3af', label: pos.broker.toUpperCase() }
        return (
          <div
            key={`${pos.broker}-${pos.con_id || i}`}
            style={{
              display: 'grid',
              gridTemplateColumns: '1fr 70px 35px 40px 65px 60px 60px 50px',
              gap: 4,
              padding: '6px 8px',
              fontSize: 12,
              alignItems: 'center',
              borderBottom: '1px solid rgba(255,255,255,0.03)',
            }}
          >
            <span style={{ fontWeight: 600, color: 'rgba(255,255,255,0.9)' }}>
              {pos.symbol}
            </span>
            <span style={{ color: 'rgba(255,255,255,0.7)' }}>
              {pos.strike}
            </span>
            <span style={{ color: pos.right === 'C' ? '#22c55e' : '#ef4444', fontWeight: 600 }}>
              {pos.right}
            </span>
            <span style={{ color: 'rgba(255,255,255,0.8)' }}>
              {pos.quantity}
            </span>
            <span style={{ color: 'rgba(255,255,255,0.6)', fontSize: 11 }}>
              ${pos.avg_cost.toFixed(2)}
            </span>
            <span style={{ color: pnl.color, fontWeight: 600, fontSize: 11 }}>
              {pnl.text}
            </span>
            <span
              style={{
                display: 'inline-flex',
                alignItems: 'center',
                gap: 4,
                padding: '2px 6px',
                borderRadius: 8,
                background: `${badge.color}20`,
                border: `1px solid ${badge.color}40`,
                fontSize: 9,
                fontWeight: 700,
                color: badge.color,
              }}
            >
              {badge.label}
            </span>
            {onClose && (
              <button
                onClick={() => onClose(pos)}
                style={{
                  padding: '2px 6px',
                  borderRadius: 4,
                  border: '1px solid rgba(239,68,68,0.3)',
                  background: 'rgba(239,68,68,0.08)',
                  color: '#fca5a5',
                  fontSize: 10,
                  cursor: 'pointer',
                  fontWeight: 600,
                }}
              >
                Close
              </button>
            )}
          </div>
        )
      })}

      {/* Footer: subtotals */}
      <div
        style={{
          display: 'flex',
          justifyContent: 'space-between',
          alignItems: 'center',
          padding: '8px',
          marginTop: 4,
          borderTop: '1px solid rgba(255,255,255,0.08)',
          fontSize: 11,
          color: 'rgba(255,255,255,0.6)',
        }}
      >
        <div style={{ display: 'flex', gap: 12 }}>
          {Object.entries(brokerTotals).map(([broker, total]) => {
            const badge = BROKER_BADGE[broker] || { color: '#9ca3af', label: broker }
            const pnl = formatPnl(total)
            return (
              <span key={broker}>
                <span style={{ color: badge.color, fontWeight: 600 }}>{badge.label}</span>
                {': '}
                <span style={{ color: pnl.color }}>{pnl.text}</span>
              </span>
            )
          })}
        </div>
        <div style={{ fontWeight: 700 }}>
          Total: <span style={{ color: grandTotal >= 0 ? '#22c55e' : '#ef4444' }}>
            {formatPnl(grandTotal).text}
          </span>
        </div>
      </div>
    </div>
  )
}
