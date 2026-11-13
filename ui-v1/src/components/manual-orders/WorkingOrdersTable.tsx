/**
 * WorkingOrdersTable — All active orders across ALL connected brokers.
 *
 * Shows: Side, Symbol, Qty, Price, Status, Broker, Actions.
 * Cancel button routes to correct broker's cancel endpoint.
 * Auto-refreshes every 5 seconds.
 */
import { useEffect, useState, useCallback } from 'react'
import { fetchAllOrders, cancelBrokerOrder, type BrokerOrder } from '../../services/manualOrdersApi'

const BROKER_BADGE: Record<string, { color: string; label: string }> = {
  ibkr: { color: '#c9a84c', label: 'IBKR' },
  tradier: { color: '#c9a84c', label: 'TDR' },
  tastytrade: { color: '#c9a84c', label: 'TT' },
  zerodha: { color: '#c9a84c', label: 'ZRD' },
  saxo: { color: '#c9a84c', label: 'SAXO' },
}

interface WorkingOrdersTableProps {
  onRefresh?: () => void
}

export function WorkingOrdersTable({ onRefresh }: WorkingOrdersTableProps) {
  const [orders, setOrders] = useState<BrokerOrder[]>([])
  const [loading, setLoading] = useState(true)
  const [cancelling, setCancelling] = useState<string | null>(null)

  const refresh = useCallback(async () => {
    const data = await fetchAllOrders()
    setOrders(data.orders)
    setLoading(false)
  }, [])

  useEffect(() => {
    refresh()
    const interval = setInterval(refresh, 5_000)
    return () => clearInterval(interval)
  }, [refresh])

  const handleCancel = async (order: BrokerOrder) => {
    const key = `${order.broker}-${order.order_id}`
    setCancelling(key)
    try {
      await cancelBrokerOrder(order.broker, order.order_id)
      // Refresh immediately after cancel
      await refresh()
      onRefresh?.()
    } catch (err: any) {
      console.error('Cancel failed:', err)
    } finally {
      setCancelling(null)
    }
  }

  if (loading && orders.length === 0) {
    return (
      <div style={{ padding: 16, opacity: 0.5, fontSize: 12, textAlign: 'center' }}>
        Loading orders...
      </div>
    )
  }

  if (orders.length === 0) {
    return (
      <div style={{ padding: 20, textAlign: 'center', opacity: 0.4, fontSize: 13 }}>
        No working orders
      </div>
    )
  }

  return (
    <div>
      {/* Header */}
      <div
        style={{
          display: 'grid',
          gridTemplateColumns: '45px 1fr 40px 65px 70px 60px 55px',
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
        <span>Side</span>
        <span>Symbol</span>
        <span>Qty</span>
        <span>Price</span>
        <span>Status</span>
        <span>Broker</span>
        <span></span>
      </div>

      {/* Rows */}
      {orders.map((order, i) => {
        const badge = BROKER_BADGE[order.broker] || { color: '#9ca3af', label: order.broker.toUpperCase() }
        const isBuy = order.side.toUpperCase().includes('BUY')
        const key = `${order.broker}-${order.order_id}`
        const isCancelling = cancelling === key

        return (
          <div
            key={key}
            style={{
              display: 'grid',
              gridTemplateColumns: '45px 1fr 40px 65px 70px 60px 55px',
              gap: 4,
              padding: '6px 8px',
              fontSize: 12,
              alignItems: 'center',
              borderBottom: '1px solid rgba(255,255,255,0.03)',
              opacity: isCancelling ? 0.4 : 1,
            }}
          >
            <span
              style={{
                fontWeight: 700,
                fontSize: 11,
                color: isBuy ? '#22c55e' : '#ef4444',
              }}
            >
              {order.side.toUpperCase().replace('_', ' ')}
            </span>
            <span style={{ fontWeight: 600, color: 'rgba(255,255,255,0.9)' }}>
              {order.symbol || '—'}
              {order.strike ? ` ${order.strike}` : ''}
              {order.right ? order.right : ''}
            </span>
            <span style={{ color: 'rgba(255,255,255,0.7)' }}>
              {order.quantity}
            </span>
            <span style={{ color: 'rgba(255,255,255,0.7)' }}>
              {order.price ? `$${Number(order.price).toFixed(2)}` : 'MKT'}
            </span>
            <span
              style={{
                fontSize: 10,
                fontWeight: 600,
                color: order.status === 'submitted' ? '#fbbf24' : 'rgba(255,255,255,0.5)',
              }}
            >
              {order.status || 'working'}
              {order.filled_qty > 0 && ` (${order.filled_qty}/${order.quantity})`}
            </span>
            <span
              style={{
                display: 'inline-flex',
                alignItems: 'center',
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
            <button
              onClick={() => handleCancel(order)}
              disabled={isCancelling}
              style={{
                padding: '2px 6px',
                borderRadius: 4,
                border: '1px solid rgba(239,68,68,0.3)',
                background: 'rgba(239,68,68,0.08)',
                color: '#fca5a5',
                fontSize: 10,
                cursor: isCancelling ? 'not-allowed' : 'pointer',
                fontWeight: 600,
                opacity: isCancelling ? 0.5 : 1,
              }}
            >
              {isCancelling ? '...' : 'Cancel'}
            </button>
          </div>
        )
      })}
    </div>
  )
}
