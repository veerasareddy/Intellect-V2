import { useMemo } from 'react'
import type { ManualOrderState, ContractQuote } from '../../types/manual-orders'
import { LiveQuotePanel } from './LiveQuotePanel'
import { calcCost } from '../../utils/instruments'

interface OrderTicketProps {
  state: ManualOrderState
  onStateChange: (partial: Partial<ManualOrderState>) => void
  onSubmit: () => void
  onActionChange: (action: 'BUY' | 'SELL') => void
  disabled: boolean
  quote: ContractQuote | null
}

const MONO = "'SF Mono', 'Fira Code', Consolas, monospace"

export function OrderTicket({ state, onStateChange, onSubmit, onActionChange, disabled, quote }: OrderTicketProps) {
  const hasStrike = state.selectedStrike != null
  const action = state.selectedRight === 'P' ? 'SELL' : 'BUY'

  const canSubmit =
    hasStrike &&
    state.quantity >= 1 &&
    (state.orderType === 'market' || (state.limitPrice != null && state.limitPrice > 0))

  const estCost = useMemo(() => {
    if (!hasStrike || !state.limitPrice) return null
    return calcCost(state.quantity, state.limitPrice, state.symbol)
  }, [hasStrike, state.limitPrice, state.quantity, state.symbol])

  const rightColor = state.selectedRight === 'C' ? '#4ade80' : state.selectedRight === 'P' ? '#f87171' : '#334155'
  const rightLabel = state.selectedRight === 'C' ? 'CALL' : state.selectedRight === 'P' ? 'PUT' : '—'

  const trgTarget = state.trgMode && state.limitPrice && state.sellPercentage > 0
    ? (state.limitPrice * (1 + state.sellPercentage / 100)).toFixed(2)
    : null

  return (
    <div style={{
      display: 'flex',
      flexDirection: 'column',
      height: '100%',
      background: 'linear-gradient(180deg, #0d1525 0%, #0b1120 100%)',
      border: `1px solid ${rightColor}44`,
      borderRadius: 10,
      overflow: 'hidden',
      fontFamily: MONO,
    }}>
      {/* ── Header ── */}
      <div style={{
        padding: '8px 12px',
        borderBottom: '1px solid #1e293b',
        background: 'rgba(0,0,0,0.2)',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'space-between',
      }}>
        <span style={{ fontSize: 10, fontWeight: 800, color: '#94a3b8', letterSpacing: '1.5px', textTransform: 'uppercase' }}>Order Ticket</span>
        {hasStrike && (
          <span style={{
            fontSize: 12, fontWeight: 800,
            color: rightColor,
            background: `${rightColor}18`,
            border: `1px solid ${rightColor}44`,
            borderRadius: 6,
            padding: '2px 8px',
          }}>
            {state.selectedStrike} {rightLabel}
          </span>
        )}
      </div>

      <div style={{ padding: '10px 12px', display: 'flex', flexDirection: 'column', gap: 10, flex: 1, overflowY: 'auto' }}>

        {/* ── Strike display ── */}
        <div style={{
          background: hasStrike ? `${rightColor}0d` : '#0b1120',
          border: `1px solid ${hasStrike ? rightColor + '33' : '#1e293b'}`,
          borderRadius: 8,
          padding: '10px 14px',
          textAlign: 'center',
          transition: 'all 0.2s',
        }}>
          {hasStrike ? (
            <>
              <div style={{ fontSize: 28, fontWeight: 900, color: rightColor, fontFamily: MONO, lineHeight: 1 }}>
                {state.selectedStrike}
              </div>
              <div style={{ fontSize: 11, color: rightColor + 'cc', marginTop: 3, fontWeight: 700 }}>
                {state.symbol} {rightLabel} · {state.orderType === 'limit' ? `Limit $${state.limitPrice?.toFixed(2) ?? '—'}` : 'Market'}
              </div>
            </>
          ) : (
            <div style={{ fontSize: 12, color: '#475569', padding: '4px 0' }}>
              ← Click a strike in the chain
            </div>
          )}
        </div>

        {/* ── BUY / SELL toggle ── */}
        <div>
          <div style={{ fontSize: 9, color: '#64748b', fontWeight: 700, letterSpacing: '1px', textTransform: 'uppercase', marginBottom: 5 }}>Action</div>
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 6 }}>
            <button type="button" onClick={() => onActionChange('BUY')} style={{
              padding: '10px 0',
              borderRadius: 8,
              border: action === 'BUY' ? '2px solid #4ade80' : '1px solid #1e293b',
              background: action === 'BUY' ? 'rgba(74,222,128,0.15)' : 'rgba(255,255,255,0.02)',
              color: action === 'BUY' ? '#4ade80' : '#475569',
              fontWeight: 900, fontSize: 14, fontFamily: MONO,
              cursor: 'pointer', letterSpacing: '1px',
              transition: 'all 0.15s',
              boxShadow: action === 'BUY' ? '0 0 12px rgba(74,222,128,0.15)' : 'none',
            }}>BUY</button>
            <button type="button" onClick={() => onActionChange('SELL')} style={{
              padding: '10px 0',
              borderRadius: 8,
              border: action === 'SELL' ? '2px solid #f87171' : '1px solid #1e293b',
              background: action === 'SELL' ? 'rgba(248,113,113,0.15)' : 'rgba(255,255,255,0.02)',
              color: action === 'SELL' ? '#f87171' : '#475569',
              fontWeight: 900, fontSize: 14, fontFamily: MONO,
              cursor: 'pointer', letterSpacing: '1px',
              transition: 'all 0.15s',
              boxShadow: action === 'SELL' ? '0 0 12px rgba(248,113,113,0.15)' : 'none',
            }}>SELL</button>
          </div>
        </div>

        {/* ── Qty + Order Type ── */}
        <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 8 }}>
          <div>
            <div style={{ fontSize: 9, color: '#64748b', fontWeight: 700, letterSpacing: '1px', textTransform: 'uppercase', marginBottom: 5 }}>Quantity</div>
            <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
              <button type="button" onClick={() => onStateChange({ quantity: Math.max(1, state.quantity - 1) })} style={spinBtn}>−</button>
              <input
                type="number" min={1} step={1}
                value={state.quantity}
                onChange={(e) => onStateChange({ quantity: Math.max(1, parseInt(e.target.value) || 1) })}
                onFocus={(e) => e.currentTarget.select()}
                style={{ ...inp, flex: 1, textAlign: 'center', fontSize: 16, fontWeight: 800, padding: '6px 4px' }}
              />
              <button type="button" onClick={() => onStateChange({ quantity: state.quantity + 1 })} style={spinBtn}>+</button>
            </div>
          </div>
          <div>
            <div style={{ fontSize: 9, color: '#64748b', fontWeight: 700, letterSpacing: '1px', textTransform: 'uppercase', marginBottom: 5 }}>Order Type</div>
            <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 4 }}>
              <button type="button" onClick={() => onStateChange({ orderType: 'limit' })} style={tog(state.orderType === 'limit', '#c9a84c')}>LMT</button>
              <button type="button" onClick={() => onStateChange({ orderType: 'market' })} style={tog(state.orderType === 'market', '#c9a84c')}>MKT</button>
            </div>
          </div>
        </div>

        {/* ── Limit Price ── */}
        {state.orderType === 'limit' && (
          <div>
            <div style={{ fontSize: 9, color: '#64748b', fontWeight: 700, letterSpacing: '1px', textTransform: 'uppercase', marginBottom: 5 }}>Limit Price</div>
            <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
              <button
                type="button"
                onClick={() => onStateChange({ limitPrice: Math.max(0.10, parseFloat(((state.limitPrice ?? 0) - 0.10).toFixed(2))) })}
                style={spinBtn}
              >−</button>
              <input
                type="number" min={0.10} step={0.10}
                value={state.limitPrice ?? ''}
                onChange={(e) => {
                  const v = parseFloat(e.target.value)
                  onStateChange({ limitPrice: isNaN(v) ? null : v })
                }}
                onFocus={(e) => e.currentTarget.select()}
                style={{ ...inp, flex: 1, fontSize: 16, fontWeight: 800, textAlign: 'center', padding: '8px 4px', color: '#c9a84c' }}
                placeholder="0.00"
              />
              <button
                type="button"
                onClick={() => onStateChange({ limitPrice: parseFloat(((state.limitPrice ?? 0) + 0.10).toFixed(2)) })}
                style={spinBtn}
              >+</button>
            </div>
          </div>
        )}

        {/* ── Live Quote ── */}
        <LiveQuotePanel quote={quote} hasSelection={hasStrike} />

        {/* ── Target % + TRG ── */}
        <div style={{ background: '#0b1120', border: '1px solid #1e293b', borderRadius: 8, padding: '8px 10px' }}>
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 7 }}>
            <span style={{ fontSize: 9, color: '#64748b', fontWeight: 700, letterSpacing: '1px', textTransform: 'uppercase' }}>Auto Target</span>
            <button type="button" onClick={() => onStateChange({ trgMode: !state.trgMode })} style={{
              padding: '2px 12px', borderRadius: 4,
              border: state.trgMode ? '1px solid #c9a84c88' : '1px solid #1e293b',
              background: state.trgMode ? 'rgba(201,168,76,0.18)' : 'transparent',
              color: state.trgMode ? '#c9a84c' : '#475569',
              fontWeight: 800, fontSize: 11, fontFamily: MONO, cursor: 'pointer',
              boxShadow: state.trgMode ? '0 0 8px rgba(201,168,76,0.12)' : 'none',
            }}>{state.trgMode ? '● ON' : 'OFF'}</button>
          </div>

          {/* Quick-pick % buttons */}
          <div style={{ display: 'grid', gridTemplateColumns: 'repeat(5, 1fr)', gap: 4, marginBottom: 7 }}>
            {[5, 6, 10, 15, 25].map((pct) => {
              const active = state.sellPercentage === pct
              return (
                <button
                  key={pct}
                  type="button"
                  onClick={() => onStateChange({ sellPercentage: pct })}
                  style={{
                    padding: '5px 0',
                    borderRadius: 5,
                    border: active ? '1px solid #c9a84c88' : '1px solid #1e293b',
                    background: active ? 'rgba(201,168,76,0.18)' : 'rgba(255,255,255,0.02)',
                    color: active ? '#c9a84c' : '#64748b',
                    fontWeight: active ? 800 : 600,
                    fontSize: 11,
                    fontFamily: MONO,
                    cursor: 'pointer',
                    transition: 'all 0.12s',
                  }}
                >
                  {pct}%
                </button>
              )
            })}
          </div>

          {/* Custom % input + target price */}
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <div style={{ flex: 1 }}>
              <div style={{ fontSize: 8, color: '#475569', marginBottom: 3 }}>Custom %</div>
              <input
                type="number" min={0} max={200} step={1}
                value={state.sellPercentage}
                onChange={(e) => onStateChange({ sellPercentage: Math.min(200, Math.max(0, parseInt(e.target.value) || 0)) })}
                onFocus={(e) => e.currentTarget.select()}
                style={{ ...inp, textAlign: 'center', padding: '4px 6px', fontSize: 13, fontWeight: 700, color: '#c9a84c' }}
              />
            </div>
            {trgTarget && (
              <div style={{ flex: 1.2, textAlign: 'center', background: 'rgba(201,168,76,0.06)', border: '1px solid rgba(201,168,76,0.2)', borderRadius: 6, padding: '4px 6px' }}>
                <div style={{ fontSize: 8, color: '#64748b', marginBottom: 2 }}>Target price</div>
                <div style={{ fontSize: 15, fontWeight: 900, color: '#c9a84c', fontFamily: MONO }}>${trgTarget}</div>
              </div>
            )}
          </div>
        </div>

        {/* ── Est. Cost ── */}
        {estCost != null && estCost > 0 && (
          <div style={{
            display: 'flex', justifyContent: 'space-between', alignItems: 'center',
            padding: '6px 10px', background: '#0b1120', borderRadius: 6, border: '1px solid #1e293b',
          }}>
            <span style={{ fontSize: 9, color: '#64748b', fontWeight: 700, textTransform: 'uppercase', letterSpacing: '0.5px' }}>Est. Cost</span>
            <span style={{ fontSize: 14, color: '#fbbf24', fontWeight: 800, fontFamily: MONO }}>
              ${estCost.toLocaleString('en-US', { minimumFractionDigits: 0, maximumFractionDigits: 0 })}
            </span>
          </div>
        )}

        {/* ── Submit ── */}
        <button
          type="button"
          disabled={!canSubmit}
          onClick={onSubmit}
          style={{
            width: '100%',
            padding: '14px 0',
            borderRadius: 10,
            border: canSubmit
              ? `2px solid ${action === 'BUY' ? 'rgba(74,222,128,0.6)' : 'rgba(248,113,113,0.6)'}`
              : '1px solid #1e293b',
            background: canSubmit
              ? action === 'BUY'
                ? disabled ? 'rgba(74,222,128,0.08)' : 'linear-gradient(180deg, rgba(74,222,128,0.22) 0%, rgba(34,197,94,0.28) 100%)'
                : disabled ? 'rgba(248,113,113,0.08)' : 'linear-gradient(180deg, rgba(248,113,113,0.22) 0%, rgba(239,68,68,0.28) 100%)'
              : '#0b1120',
            color: canSubmit
              ? action === 'BUY' ? '#4ade80' : '#f87171'
              : '#334155',
            fontWeight: 900,
            fontSize: 15,
            fontFamily: MONO,
            letterSpacing: '2px',
            textTransform: 'uppercase',
            cursor: canSubmit ? 'pointer' : 'not-allowed',
            transition: 'all 0.15s ease',
            boxShadow: canSubmit && !disabled
              ? action === 'BUY' ? '0 0 20px rgba(74,222,128,0.12)' : '0 0 20px rgba(248,113,113,0.12)'
              : 'none',
            marginTop: 'auto',
          }}
        >
          {canSubmit ? `${action} ${state.quantity}ct` : 'Select a Strike'}
        </button>

        {disabled && canSubmit && (
          <div style={{ fontSize: 9, color: '#fbbf24', textAlign: 'center', fontFamily: MONO, marginTop: -6 }}>
            ⚠ Broker disconnected — preflight will validate
          </div>
        )}
      </div>
    </div>
  )
}

const inp: React.CSSProperties = {
  width: '100%',
  padding: '5px 8px',
  background: '#0b1120',
  border: '1px solid #1e293b',
  borderRadius: 6,
  color: '#e2e8f0',
  fontSize: 12,
  fontFamily: "'SF Mono', 'Fira Code', Consolas, monospace",
  outline: 'none',
  boxSizing: 'border-box',
}

const spinBtn: React.CSSProperties = {
  width: 30, height: 30,
  borderRadius: 6,
  border: '1px solid #1e293b',
  background: '#0b1120',
  color: '#94a3b8',
  fontWeight: 700, fontSize: 16,
  cursor: 'pointer',
  display: 'flex', alignItems: 'center', justifyContent: 'center',
  padding: 0, flexShrink: 0,
}

function tog(active: boolean, accent: string): React.CSSProperties {
  return {
    padding: '6px 0',
    borderRadius: 6,
    border: active ? `1px solid ${accent}66` : '1px solid #1e293b',
    background: active ? `${accent}18` : 'transparent',
    color: active ? accent : '#475569',
    fontWeight: 700, fontSize: 11,
    fontFamily: "'SF Mono', 'Fira Code', Consolas, monospace",
    cursor: 'pointer',
  }
}
