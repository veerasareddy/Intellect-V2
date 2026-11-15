import { useEffect } from 'react'
import type { ManualOrderState, ManualPreflightResult } from '../../types/manual-orders'

interface ConfirmDialogProps {
  open: boolean
  onClose: () => void
  state: ManualOrderState
  preflightResult: ManualPreflightResult | null
  onPreflight: () => void
  onConfirm: (token: string) => void
  loading: boolean
  error?: string | null
  /** Current live bid for the selected strike — used to show drift since click. */
  liveBid?: number | null
}

const MONO = "'SF Mono', 'Fira Code', Consolas, monospace"

export function ConfirmDialog({
  open,
  onClose,
  state,
  preflightResult,
  onPreflight,
  onConfirm,
  loading,
  error,
  liveBid,
}: ConfirmDialogProps) {
  const pf = preflightResult
  const canConfirm = pf?.can_submit === true && !!pf?.preflight_token && !loading

  useEffect(() => {
    if (open) onPreflight()
  }, [open]) // eslint-disable-line react-hooks/exhaustive-deps

  // Global keyboard handler for Escape to close and Enter to confirm (works with numpad Enter)
  useEffect(() => {
    if (!open) return
    const handler = (e: KeyboardEvent) => {
      if (e.key === 'Escape') { e.preventDefault(); onClose() }
      if (e.key === 'Enter') {
        // Don't intercept if user is in a textarea
        const tag = (e.target as HTMLElement)?.tagName
        if (tag === 'TEXTAREA') return
        e.preventDefault()
        if (canConfirm && pf?.preflight_token) onConfirm(pf.preflight_token)
      }
    }
    window.addEventListener('keydown', handler)
    return () => window.removeEventListener('keydown', handler)
  }, [open, canConfirm, pf, onClose, onConfirm]) // eslint-disable-line react-hooks/exhaustive-deps

  if (!open) return null

  return (
    <div
      style={{
        position: 'fixed',
        inset: 0,
        background: 'rgba(0,0,0,0.7)',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
        zIndex: 10000,
      }}
      onClick={onClose}
    >
      <div
        className="panel"
        style={{
          minWidth: 400,
          maxWidth: 500,
          fontFamily: MONO,
          padding: 20,
        }}
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div style={{
          display: 'flex',
          justifyContent: 'space-between',
          alignItems: 'center',
          marginBottom: 14,
          paddingBottom: 10,
          borderBottom: '1px solid var(--border-panel)',
        }}>
          <span style={{
            fontWeight: 800,
            fontSize: '0.88rem',
            color: 'var(--accent-gold)',
            letterSpacing: '1px',
            textTransform: 'uppercase',
          }}>
            CONFIRM ORDER
          </span>
          <button
            type="button"
            onClick={onClose}
            style={{
              background: 'none',
              border: 'none',
              color: 'var(--text-muted)',
              cursor: 'pointer',
              fontSize: '1.1rem',
            }}
          >✕</button>
        </div>

        {/* Manual orders are ALWAYS sent to the broker.
            Dry Run applies to automated strategies only — manual submission goes
            through the broker adapter and never consults it. The old dry_run row
            in Preflight Checks implied the opposite and got read as the reason an
            order failed; one user pressed Go Live on a live account to clear it.
            State the truth once, here, rather than as a pass/fail check. */}
        <div style={{
          marginBottom: 12,
          padding: '7px 10px',
          borderRadius: 6,
          background: 'rgba(210,177,95,0.07)',
          border: '1px solid rgba(210,177,95,0.28)',
          fontSize: '0.72rem',
          color: '#e2c87a',
          lineHeight: 1.5,
        }}>
          This order goes straight to your broker. Dry Run applies to automated
          strategies only — it does not hold back manual orders, and you do not
          need to press Go Live.
        </div>

        {/* Preflight checks */}
        {loading && !pf && (
          <div style={{ color: 'var(--text-muted)', fontSize: '0.82rem', padding: '10px 0' }}>
            Running preflight checks...
          </div>
        )}

        {pf && (
          <div style={{ marginBottom: 14 }}>
            <div style={{
              fontSize: '0.68rem',
              color: 'var(--text-muted)',
              fontWeight: 700,
              marginBottom: 6,
              textTransform: 'uppercase',
              letterSpacing: '0.5px',
            }}>
              Preflight Checks
            </div>
            {pf.checks.map((c, i) => {
              // Three states, not two. Rendering everything that is not 'pass' as
              // a red ✗ made informational notes (Dry Run state) look like the
              // reason the order was blocked, and sent users off pressing Go Live
              // to "clear" a check that was never a gate. Only a genuine 'fail'
              // gets the red mark; blocking reasons are listed separately below.
              const mark =
                c.status === 'pass' ? { icon: '✓', color: 'var(--accent-green)' }
                : c.status === 'fail' ? { icon: '✗', color: 'var(--accent-red)' }
                : { icon: 'ℹ', color: 'var(--text-muted)' }
              return (
                <div key={i} style={{
                  display: 'flex',
                  alignItems: 'center',
                  gap: 8,
                  padding: '3px 0',
                  fontSize: '0.78rem',
                }}>
                  <span style={{ color: mark.color, fontWeight: 700 }}>{mark.icon}</span>
                  <span style={{ color: 'var(--text-primary)' }}>{c.category}</span>
                  <span style={{ marginLeft: 'auto', fontSize: '0.7rem', color: 'var(--text-muted)' }}>{c.message}</span>
                </div>
              )
            })}
          </div>
        )}

        {/* Blocking reasons */}
        {pf && !pf.can_submit && pf.blocking_reasons.length > 0 && (
          <div style={{
            background: 'rgba(248,113,113,0.06)',
            border: '1px solid rgba(248,113,113,0.2)',
            borderRadius: 6,
            padding: '8px 12px',
            marginBottom: 14,
          }}>
            <div style={{ fontSize: '0.7rem', color: 'var(--accent-red)', fontWeight: 700, marginBottom: 4 }}>BLOCKED</div>
            {pf.blocking_reasons.map((r, i) => (
              <div key={i} style={{ fontSize: '0.78rem', color: 'var(--accent-red)' }}>• {r}</div>
            ))}
          </div>
        )}

        {/* Warnings */}
        {pf && pf.warnings.length > 0 && (
          <div style={{
            background: 'rgba(251,191,36,0.06)',
            border: '1px solid rgba(251,191,36,0.2)',
            borderRadius: 6,
            padding: '8px 12px',
            marginBottom: 14,
          }}>
            {pf.warnings.map((w, i) => (
              <div key={i} style={{ fontSize: '0.78rem', color: 'var(--accent-amber)' }}>⚠ {w}</div>
            ))}
          </div>
        )}

        {/* Order summary */}
        {pf?.can_submit && (
          <div style={{ marginBottom: 14 }}>
            <table className="kv-table" style={{ fontSize: '0.78rem' }}>
              <tbody>
                <SummaryRow label="Symbol" value={state.symbol} />
                <SummaryRow label="Strike" value={String(state.selectedStrike)} />
                <SummaryRow
                  label="Right"
                  value={state.selectedRight || '—'}
                  valueColor={state.selectedRight === 'C' ? 'var(--accent-green)' : 'var(--accent-red)'}
                />
                <SummaryRow label="Qty" value={String(state.quantity)} />
                <SummaryRow label="Type" value={state.orderType.toUpperCase()} />
                {state.orderType === 'limit' && state.limitPrice != null && (
                  <SummaryRow
                    label="Entry (Limit)"
                    value={`$${state.limitPrice.toFixed(2)}`}
                    valueColor="var(--accent-gold)"
                  />
                )}
                {/* Live bid drift — shows whether the click-time price still
                    matches the market.  Helps the operator decide whether to
                    cancel + re-click for a fresher price. */}
                {state.orderType === 'limit' && state.limitPrice != null && liveBid != null && liveBid > 0 && (() => {
                  const drift = liveBid - state.limitPrice
                  const driftPct = state.limitPrice > 0 ? (drift / state.limitPrice) * 100 : 0
                  const stale = Math.abs(driftPct) >= 1
                  const color = stale ? 'var(--accent-amber)' : 'var(--text-muted)'
                  return (
                    <SummaryRow
                      label="Live BID now"
                      value={`$${liveBid.toFixed(2)} (${drift >= 0 ? '+' : ''}${drift.toFixed(2)}${stale ? ' ⚠' : ''})`}
                      valueColor={color}
                    />
                  )
                })()}
                <SummaryRow
                  label="Target %"
                  value={`+${state.sellPercentage}%`}
                  valueColor={state.sellPercentage >= 50 ? 'var(--accent-amber)' : undefined}
                />
                {state.trgMode && state.limitPrice != null && state.sellPercentage > 0 && (
                  <SummaryRow
                    label="Target Sell"
                    value={`$${(state.limitPrice * (1 + state.sellPercentage / 100)).toFixed(2)}`}
                    valueColor="var(--accent-green)"
                  />
                )}
                <SummaryRow label="TRG" value={state.trgMode ? 'ON' : 'OFF'} valueColor={state.trgMode ? 'var(--accent-gold)' : undefined} />
              </tbody>
            </table>
            {state.trgMode && state.sellPercentage >= 50 && (
              <div style={{
                marginTop: 8,
                background: 'rgba(251,191,36,0.08)',
                border: '1px solid rgba(251,191,36,0.35)',
                borderRadius: 6,
                padding: '8px 12px',
                fontSize: '0.74rem',
                color: 'var(--accent-amber)',
                fontWeight: 600,
              }}>
                ⚠ Target {state.sellPercentage}% is unusually high — verify this is intentional. Did you mean a smaller value?
              </div>
            )}
          </div>
        )}

        {/* Submission error */}
        {error && (
          <div style={{
            background: 'rgba(248,113,113,0.06)',
            border: '1px solid rgba(248,113,113,0.2)',
            borderRadius: 6,
            padding: '8px 12px',
            marginBottom: 14,
          }}>
            <div style={{ fontSize: '0.7rem', color: 'var(--accent-red)', fontWeight: 700, marginBottom: 4 }}>SUBMISSION FAILED</div>
            <div style={{ fontSize: '0.78rem', color: 'var(--accent-red)' }}>• {error}</div>
            <button
              type="button"
              onClick={onPreflight}
              style={{
                marginTop: 8,
                padding: '4px 12px',
                borderRadius: 4,
                border: '1px solid rgba(210,177,95,0.35)',
                background: 'rgba(210,177,95,0.1)',
                color: 'var(--accent-gold)',
                fontWeight: 700,
                fontSize: '0.7rem',
                fontFamily: MONO,
                cursor: 'pointer',
              }}
            >
              ↻ Retry Preflight
            </button>
          </div>
        )}

        {/* Actions */}
        <div style={{ display: 'flex', gap: 8, justifyContent: 'flex-end' }}>
          <button
            type="button"
            onClick={onClose}
            style={{
              padding: '7px 16px',
              borderRadius: 6,
              border: '1px solid var(--border-panel)',
              background: 'transparent',
              color: 'var(--text-muted)',
              fontWeight: 600,
              fontSize: '0.78rem',
              cursor: 'pointer',
              fontFamily: MONO,
            }}
          >
            Cancel
          </button>
          <button
            type="button"
            disabled={!canConfirm}
            onClick={() => {
              if (pf?.preflight_token) {
                onConfirm(pf.preflight_token)
              }
            }}
            className={canConfirm ? 'primary-btn' : ''}
            style={{
              padding: '7px 20px',
              borderRadius: 6,
              fontWeight: 700,
              fontSize: '0.78rem',
              fontFamily: MONO,
              cursor: canConfirm ? 'pointer' : 'not-allowed',
              opacity: canConfirm ? 1 : 0.5,
              ...(canConfirm ? {} : {
                background: 'transparent',
                border: '1px solid var(--border-panel)',
                color: 'var(--text-muted)',
              }),
            }}
          >
            {loading ? 'Processing...' : 'Confirm Order'}
          </button>
        </div>
      </div>
    </div>
  )
}

function SummaryRow({ label, value, valueColor }: { label: string; value: string; valueColor?: string }) {
  return (
    <tr>
      <td style={{ color: 'var(--text-muted)', fontFamily: MONO }}>{label}</td>
      <td style={{ color: valueColor || 'var(--text-primary)', fontFamily: MONO, fontWeight: 600 }}>{value}</td>
    </tr>
  )
}
