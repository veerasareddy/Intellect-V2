/**
 * SpreadPositionsPanel — Crystal-clear spread position management.
 *
 * @product Intellect Fin Lab
 *
 * Shows EXACTLY what the user needs to know:
 *  • What strikes are involved (sell side / buy side)
 *  • How much credit received
 *  • What's the target buy-back price
 *  • Current P&L
 *  • Whether a close order is protecting the position
 */

import { useState, useEffect, useCallback } from 'react'
import type { SpreadPosition } from '../../types/spread-orders'
import { fetchSpreadPositions, closeSpread, cancelCloseOrder } from '../../services/spreadOrdersApi'
import { tradeSounds } from '../../utils/tradeSounds'

const MONO = "'SF Mono', 'Fira Code', Consolas, monospace"

interface Leg { strike: number; right: string; action: string; bid?: number; ask?: number }

function parseLegs(legsJson: string): Leg[] {
  try { return JSON.parse(legsJson) || [] } catch { return [] }
}

function strategyLabel(type: string): string {
  switch (type) {
    case 'credit_spread': return 'CREDIT SPREAD'
    case 'iron_condor': return 'IRON CONDOR'
    case 'straddle': return 'STRADDLE'
    case 'strangle': return 'STRANGLE'
    default: return type.toUpperCase()
  }
}

function strategyColor(type: string): string {
  switch (type) {
    case 'credit_spread': return '#f59e0b'
    case 'iron_condor': return '#a78bfa'
    case 'straddle': return '#60a5fa'
    case 'strangle': return '#22d3ee'
    default: return '#94a3b8'
  }
}

// ═══════════════════════════════════════════════════════════════════════════════
// MODIFY PRICE INPUT — inline ±tick buttons
// ═══════════════════════════════════════════════════════════════════════════════

function ModifyPriceInput({ currentPrice, tick, onModify }: {
  currentPrice: number
  tick: number
  onModify: (newPrice: number) => void
}) {
  const [editing, setEditing] = useState(false)
  const [price, setPrice] = useState(currentPrice)

  if (!editing) {
    return (
      <button onClick={() => { setPrice(currentPrice); setEditing(true) }} style={{
        padding: '2px 6px', borderRadius: 3, border: '1px solid rgba(96,165,250,0.3)',
        background: 'rgba(96,165,250,0.08)', color: '#60a5fa',
        fontWeight: 700, fontSize: 8, fontFamily: MONO, cursor: 'pointer',
      }}>
        MODIFY
      </button>
    )
  }

  return (
    <div style={{ display: 'flex', alignItems: 'center', gap: 3 }}>
      <button onClick={() => setPrice(p => Math.round((p - tick) * 100) / 100)} style={{
        width: 18, height: 18, borderRadius: 3, border: 'none', cursor: 'pointer',
        background: 'rgba(248,113,113,0.2)', color: '#f87171', fontWeight: 900, fontSize: 11,
      }}>−</button>
      <span style={{ fontSize: 10, fontWeight: 800, color: '#e2e8f0', fontFamily: MONO, minWidth: 40, textAlign: 'center' }}>
        ${price.toFixed(2)}
      </span>
      <button onClick={() => setPrice(p => Math.round((p + tick) * 100) / 100)} style={{
        width: 18, height: 18, borderRadius: 3, border: 'none', cursor: 'pointer',
        background: 'rgba(74,222,128,0.2)', color: '#4ade80', fontWeight: 900, fontSize: 11,
      }}>+</button>
      <button onClick={() => { onModify(price); setEditing(false) }} style={{
        padding: '2px 6px', borderRadius: 3, border: 'none', cursor: 'pointer',
        background: 'rgba(74,222,128,0.15)', color: '#4ade80',
        fontWeight: 700, fontSize: 8, fontFamily: MONO,
      }}>OK</button>
      <button onClick={() => setEditing(false)} style={{
        padding: '2px 4px', borderRadius: 3, border: 'none', cursor: 'pointer',
        background: 'rgba(248,113,113,0.1)', color: '#94a3b8',
        fontWeight: 700, fontSize: 8, fontFamily: MONO,
      }}>✕</button>
    </div>
  )
}


// ═══════════════════════════════════════════════════════════════════════════════
// SINGLE POSITION CARD — The "elite grade" clear display
// ═══════════════════════════════════════════════════════════════════════════════

function SpreadCard({ position, onClose, onCancelClose, onModify }: {
  position: SpreadPosition
  onClose: (id: string) => void
  onCancelClose: (id: string) => void
  onModify: (id: string, newPrice: number) => void
}) {
  const legs = parseLegs(position.legs_json)
  const sellLegs = legs.filter(l => l.action === 'SELL')
  const buyLegs = legs.filter(l => l.action === 'BUY')
  const credit = Math.abs(position.net_price)
  const tp = position.take_profit_pct
  const multiplier = position.multiplier || 100
  const qty = position.quantity

  // Calculate target buy-back price
  const isCredit = position.strategy_type !== 'straddle' && position.strategy_type !== 'strangle'
  const targetBuyBack = isCredit ? credit * (1 - tp / 100) : credit * (1 + tp / 100)
  const maxProfit = isCredit ? credit * (tp / 100) * multiplier * qty : 0
  const width = sellLegs.length > 0 && buyLegs.length > 0
    ? Math.abs(sellLegs[0].strike - buyLegs[0].strike)
    : 0
  const maxLoss = width > 0 ? (width - credit) * multiplier * qty : position.max_loss

  const pnl = position.pnl_dollars ?? 0
  const pnlPct = position.pnl_percent ?? 0
  const hasCloseOrder = !!position.close_order_id
  const isClosing = position.status === 'closing'

  const statusColor = hasCloseOrder ? '#4ade80' : '#f87171'
  const statusText = isClosing ? '⏳ CLOSING' : hasCloseOrder ? '✅ PROTECTED' : '⚠️ NO EXIT'

  return (
    <div style={{
      background: 'rgba(15,23,42,0.8)',
      borderRadius: 8,
      padding: '10px 12px',
      border: `1px solid ${hasCloseOrder ? 'rgba(74,222,128,0.2)' : 'rgba(248,113,113,0.3)'}`,
      marginBottom: 6,
    }}>
      {/* Row 1: Strategy type + Symbol + Status */}
      <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 8 }}>
        <span style={{
          fontSize: 9, fontWeight: 800, padding: '2px 6px', borderRadius: 3,
          background: `${strategyColor(position.strategy_type)}20`,
          color: strategyColor(position.strategy_type),
          letterSpacing: '0.5px',
        }}>
          {strategyLabel(position.strategy_type)}
        </span>
        <span style={{ fontSize: 12, fontWeight: 800, color: '#e2e8f0', fontFamily: MONO }}>
          {position.symbol}
        </span>
        <span style={{ fontSize: 9, color: '#64748b' }}>×{qty}</span>
        <span style={{
          fontSize: 8, fontWeight: 700, padding: '2px 5px', borderRadius: 3,
          background: 'rgba(74,222,128,0.1)', color: '#4ade80', border: '1px solid rgba(74,222,128,0.2)',
        }}>
          FILLED — POSITION OPEN
        </span>
        <span style={{
          marginLeft: 'auto', fontSize: 8, fontWeight: 700, color: statusColor,
        }}>
          {statusText}
        </span>
      </div>

      {/* Row 2: Legs — THE KEY INFO */}
      <div style={{
        background: 'rgba(0,0,0,0.3)', borderRadius: 5, padding: '6px 8px',
        marginBottom: 8, border: '1px solid rgba(255,255,255,0.05)',
      }}>
        {sellLegs.map((leg, i) => (
          <div key={`s${i}`} style={{ display: 'flex', gap: 8, fontSize: 11, fontFamily: MONO, marginBottom: 2 }}>
            <span style={{ color: '#f87171', fontWeight: 800, width: 36 }}>SELL</span>
            <span style={{ color: '#e2e8f0', fontWeight: 700 }}>{Math.round(leg.strike)}{leg.right}</span>
            <span style={{ color: '#64748b', fontSize: 9, marginLeft: 'auto' }}>
              {leg.bid && leg.ask ? `${leg.bid.toFixed(2)} / ${leg.ask.toFixed(2)}` : ''}
            </span>
          </div>
        ))}
        {buyLegs.map((leg, i) => (
          <div key={`b${i}`} style={{ display: 'flex', gap: 8, fontSize: 11, fontFamily: MONO }}>
            <span style={{ color: '#4ade80', fontWeight: 800, width: 36 }}>BUY</span>
            <span style={{ color: '#e2e8f0', fontWeight: 700 }}>{Math.round(leg.strike)}{leg.right}</span>
            <span style={{ color: '#64748b', fontSize: 9, marginLeft: 'auto' }}>
              {leg.bid && leg.ask ? `${leg.bid.toFixed(2)} / ${leg.ask.toFixed(2)}` : ''}
            </span>
          </div>
        ))}
        {width > 0 && (
          <div style={{ fontSize: 9, color: '#64748b', marginTop: 3, borderTop: '1px solid rgba(255,255,255,0.05)', paddingTop: 3 }}>
            Width: {width} pts | Max risk: ${(maxLoss).toFixed(0)}
          </div>
        )}
      </div>

      {/* Row 3: Money — Credit, Current, Target, P&L */}
      <div style={{
        display: 'grid', gridTemplateColumns: '1fr 1fr 1fr 1fr', gap: 6,
        marginBottom: 8,
      }}>
        <div style={{ textAlign: 'center' }}>
          <div style={{ fontSize: 8, color: '#64748b', fontWeight: 600, textTransform: 'uppercase' }}>Credit</div>
          <div style={{ fontSize: 13, fontWeight: 900, color: '#4ade80', fontFamily: MONO }}>${credit.toFixed(2)}</div>
        </div>
        <div style={{ textAlign: 'center' }}>
          <div style={{ fontSize: 8, color: '#64748b', fontWeight: 600, textTransform: 'uppercase' }}>Current</div>
          <div style={{ fontSize: 13, fontWeight: 900, color: position.current_value ? '#e2e8f0' : '#475569', fontFamily: MONO }}>
            {position.current_value ? `$${position.current_value.toFixed(2)}` : '—'}
          </div>
        </div>
        <div style={{ textAlign: 'center' }}>
          <div style={{ fontSize: 8, color: '#64748b', fontWeight: 600, textTransform: 'uppercase' }}>Target ({tp}%)</div>
          <div style={{ fontSize: 13, fontWeight: 900, color: '#fbbf24', fontFamily: MONO }}>${targetBuyBack.toFixed(2)}</div>
        </div>
        <div style={{ textAlign: 'center' }}>
          <div style={{ fontSize: 8, color: '#64748b', fontWeight: 600, textTransform: 'uppercase' }}>P&L</div>
          <div style={{ fontSize: 13, fontWeight: 900, color: pnl >= 0 ? '#4ade80' : '#f87171', fontFamily: MONO }}>
            {pnl !== 0 ? `${pnl >= 0 ? '+' : ''}$${pnl.toFixed(0)}` : '—'}
          </div>
        </div>
      </div>

      {/* Row 4: Close order info + Modify */}
      <div style={{ display: 'flex', gap: 6, alignItems: 'center', flexWrap: 'wrap' }}>
        {!hasCloseOrder && position.status === 'filled' && (
          <button onClick={() => onClose(position.trade_id)} style={{
            padding: '4px 10px', borderRadius: 4, border: 'none', cursor: 'pointer',
            background: 'rgba(248,113,113,0.15)', color: '#f87171',
            fontWeight: 700, fontSize: 9, fontFamily: MONO,
          }}>
            Close Position (Market)
          </button>
        )}
        {hasCloseOrder && !isClosing && (
          <>
            <span style={{ fontSize: 9, color: '#4ade80', fontWeight: 600 }}>
              🎯 Close order working @ ${targetBuyBack.toFixed(2)}
            </span>
            <ModifyPriceInput
              currentPrice={targetBuyBack}
              tick={position.symbol === 'ES' || position.symbol === 'NQ' ? 0.25 : 0.05}
              onModify={(newPrice) => onModify(position.trade_id, newPrice)}
            />
            <button onClick={() => onCancelClose(position.trade_id)} style={{
              padding: '4px 10px', borderRadius: 4, border: 'none', cursor: 'pointer',
              background: 'rgba(251,191,36,0.12)', color: '#fbbf24',
              fontWeight: 700, fontSize: 9, fontFamily: MONO, marginLeft: 'auto',
            }}>
              Cancel Close Order
            </button>
          </>
        )}
        {isClosing && (
          <span style={{ fontSize: 9, color: '#60a5fa', fontWeight: 700 }}>⏳ Closing in progress...</span>
        )}
      </div>
    </div>
  )
}


// ═══════════════════════════════════════════════════════════════════════════════
// MAIN PANEL — exported component
// ═══════════════════════════════════════════════════════════════════════════════

export function SpreadPositionsPanel() {
  const [positions, setPositions] = useState<SpreadPosition[]>([])
  const [loading, setLoading] = useState(false)

  // Poll every 5s
  useEffect(() => {
    let active = true
    const poll = async () => {
      try {
        const data = await fetchSpreadPositions()
        if (active && data?.positions) {
          setPositions(data.positions.filter((p: SpreadPosition) =>
            p.status === 'filled' || p.status === 'closing' || p.status === 'close_failed'
          ))
        }
      } catch {}
    }
    poll()
    const interval = setInterval(poll, 5000)
    return () => { active = false; clearInterval(interval) }
  }, [])

  const handleClose = useCallback(async (tradeId: string) => {
    try {
      setLoading(true)
      await closeSpread({ trade_id: tradeId, confirm: true })
      tradeSounds.submitted?.()
      setPositions(prev => prev.map(p =>
        p.trade_id === tradeId ? { ...p, status: 'closing' as any } : p
      ))
    } catch { tradeSounds.rejected?.() }
    finally { setLoading(false) }
  }, [])

  const handleCancelClose = useCallback(async (tradeId: string) => {
    try {
      await cancelCloseOrder(tradeId)
      tradeSounds.submitted?.()
      setPositions(prev => prev.map(p =>
        p.trade_id === tradeId ? { ...p, close_order_id: null } : p
      ))
    } catch { tradeSounds.rejected?.() }
  }, [])

  const handleModify = useCallback(async (tradeId: string, newPrice: number) => {
    try {
      const { modifyCloseOrder } = await import('../../services/spreadOrdersApi')
      await modifyCloseOrder({ trade_id: tradeId, new_price: newPrice, confirm: true })
      tradeSounds.submitted?.()
    } catch { tradeSounds.rejected?.() }
  }, [])

  if (positions.length === 0) {
    return (
      <div style={{
        padding: '12px 10px', textAlign: 'center',
        color: 'var(--text-muted)', fontSize: 10, fontFamily: MONO,
        background: 'rgba(15,23,42,0.4)', borderRadius: 6,
        border: '1px solid var(--border-panel)',
      }}>
        No open spread positions
      </div>
    )
  }

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 4, fontFamily: MONO }}>
      {/* Header */}
      <div style={{
        display: 'flex', alignItems: 'center', gap: 8,
        padding: '4px 8px', borderRadius: 5,
        background: 'rgba(15,23,42,0.5)', border: '1px solid var(--border-panel)',
      }}>
        <span style={{ fontSize: 9, fontWeight: 700, color: '#c084fc', textTransform: 'uppercase', letterSpacing: '1px' }}>
          ◈ OPEN SPREADS
        </span>
        <span style={{ fontSize: 11, fontWeight: 800, color: '#e2e8f0' }}>{positions.length}</span>
      </div>

      {/* Position Cards */}
      {positions.map(p => (
        <SpreadCard
          key={p.trade_id}
          position={p}
          onClose={handleClose}
          onCancelClose={handleCancelClose}
          onModify={handleModify}
        />
      ))}

      {/* Bulk Actions */}
      {positions.length > 0 && (
        <div style={{ display: 'flex', gap: 4, marginTop: 2 }}>
          <button onClick={async () => {
            const open = positions.filter(p => p.status === 'filled' && (p.pnl_dollars ?? 0) > 0)
            await Promise.all(open.map(p => handleClose(p.trade_id)))
          }} disabled={loading} style={{
            flex: 1, padding: '5px 0', borderRadius: 4, border: 'none',
            background: 'rgba(74,222,128,0.10)', color: '#4ade80',
            fontWeight: 700, fontSize: 9, fontFamily: MONO, cursor: 'pointer',
          }}>
            Close Profitable
          </button>
          <button onClick={async () => {
            const open = positions.filter(p => p.status === 'filled')
            await Promise.all(open.map(p => handleClose(p.trade_id)))
          }} disabled={loading} style={{
            flex: 1, padding: '5px 0', borderRadius: 4, border: 'none',
            background: 'rgba(248,113,113,0.10)', color: '#f87171',
            fontWeight: 700, fontSize: 9, fontFamily: MONO, cursor: 'pointer',
          }}>
            Close All
          </button>
        </div>
      )}
    </div>
  )
}
