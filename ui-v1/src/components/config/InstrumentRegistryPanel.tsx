/**
 * InstrumentRegistryPanel — CRUD UI for Config → Symbols page.
 *
 * Fetches instruments from the InstrumentRegistry API and provides:
 *  - View: all instruments with metadata (color, type, exchange)
 *  - Enable/disable: toggle per instrument
 *  - Add: dialog to create a new instrument
 *  - Edit: modify instrument properties (inline)
 *  - Delete: with confirmation
 *
 * Hot-reloads automatically via useInstruments() WebSocket invalidation.
 */

import { useState, useCallback } from 'react'
import {
  useInstrumentsAdmin,
  useToggleInstrument,
  useCreateInstrument,
  useDeleteInstrument,
  useUpdateInstrument,
} from '../../hooks/useInstruments'
import type { InstrumentDef, InstrumentCreatePayload } from '../../types/instruments'

// ── Styles ───────────────────────────────────────────────────────────────────

const MONO = "'SF Mono', 'Fira Code', Consolas, monospace"

const cardStyle = (color: string, enabled: boolean): React.CSSProperties => ({
  background: enabled ? 'var(--bg-panel)' : 'var(--bg-panel-alt)',
  border: `1px solid ${enabled ? color + '40' : 'var(--border-panel)'}`,
  borderRadius: 8,
  padding: '12px 14px',
  display: 'flex',
  flexDirection: 'column',
  gap: 6,
  opacity: enabled ? 1 : 0.55,
  transition: 'all 0.2s ease',
})

const badgeStyle = (type: string): React.CSSProperties => ({
  fontSize: '0.65rem',
  padding: '2px 6px',
  borderRadius: 3,
  fontWeight: 700,
  fontFamily: MONO,
  textTransform: 'uppercase',
  background: type === 'futures' ? '#22c55e18' : type === 'index' ? '#3b82f618' : '#8b5cf618',
  color: type === 'futures' ? '#22c55e' : type === 'index' ? '#3b82f6' : '#8b5cf6',
})

// ── Add Instrument Dialog ────────────────────────────────────────────────────

const EMPTY_FORM: InstrumentCreatePayload = {
  symbol: '',
  name: '',
  type: 'etf',
  exchange: 'SMART',
  sec_type: 'STK',
  market_hours: 'eth',
  color: '#64748b',
  icon: '📊',
}

function AddInstrumentDialog({ onClose }: { onClose: () => void }) {
  const [form, setForm] = useState<InstrumentCreatePayload>({ ...EMPTY_FORM })
  const [error, setError] = useState('')
  const createMutation = useCreateInstrument()

  const handleSubmit = async () => {
    setError('')
    if (!form.symbol.trim()) { setError('Symbol is required'); return }
    if (!form.name.trim()) { setError('Name is required'); return }
    try {
      await createMutation.mutateAsync({
        ...form,
        symbol: form.symbol.toUpperCase().trim(),
      })
      onClose()
    } catch (e: any) {
      setError(e.message || 'Failed to create instrument')
    }
  }

  const set = (key: keyof InstrumentCreatePayload, value: any) =>
    setForm(prev => ({ ...prev, [key]: value }))

  return (
    <div style={{
      position: 'fixed', inset: 0, background: 'rgba(0,0,0,0.6)',
      display: 'flex', alignItems: 'center', justifyContent: 'center', zIndex: 9999,
    }} onClick={onClose}>
      <div style={{
        background: 'var(--bg-panel)', border: '1px solid var(--border-panel)',
        borderRadius: 12, padding: 24, width: 420, maxHeight: '80vh', overflowY: 'auto',
      }} onClick={e => e.stopPropagation()}>
        <h3 style={{ margin: '0 0 16px', fontSize: '1rem', color: 'var(--text-primary)' }}>
          Add Instrument
        </h3>

        <div style={{ display: 'grid', gap: 10 }}>
          <label style={{ fontSize: '0.75rem', color: 'var(--text-muted)' }}>
            Symbol *
            <input value={form.symbol} onChange={e => set('symbol', e.target.value)}
              style={{ width: '100%', padding: '6px 8px', marginTop: 4, background: 'var(--bg-panel-alt)', border: '1px solid var(--border-panel)', borderRadius: 4, color: 'var(--text-primary)', fontFamily: MONO }}
              placeholder="e.g. XLF" />
          </label>

          <label style={{ fontSize: '0.75rem', color: 'var(--text-muted)' }}>
            Name *
            <input value={form.name} onChange={e => set('name', e.target.value)}
              style={{ width: '100%', padding: '6px 8px', marginTop: 4, background: 'var(--bg-panel-alt)', border: '1px solid var(--border-panel)', borderRadius: 4, color: 'var(--text-primary)' }}
              placeholder="e.g. Financial Select Sector SPDR" />
          </label>

          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 8 }}>
            <label style={{ fontSize: '0.75rem', color: 'var(--text-muted)' }}>
              Type
              <select value={form.type} onChange={e => {
                const t = e.target.value
                set('type', t)
                // Auto-set sec_type from type
                set('sec_type', t === 'futures' ? 'FUT' : t === 'index' ? 'IND' : 'STK')
                // Auto-set exchange — use SMART for universal routing (IBKR resolves correct exchange)
                set('exchange', t === 'index' ? 'CBOE' : 'SMART')
                // Auto-set market hours
                set('market_hours', t === 'futures' ? 'futures_24h' : t === 'index' ? 'rth' : 'eth')
              }}
                style={{ width: '100%', padding: '6px 8px', marginTop: 4, background: 'var(--bg-panel-alt)', border: '1px solid var(--border-panel)', borderRadius: 4, color: 'var(--text-primary)' }}>
                <option value="etf">Stock / ETF</option>
                <option value="futures">Futures</option>
                <option value="index">Index</option>
              </select>
            </label>
            <label style={{ fontSize: '0.75rem', color: 'var(--text-muted)' }}>
              Color
              <div style={{ marginTop: 4, display: 'flex', alignItems: 'center', gap: 8 }}>
                <input type="color" value={form.color} onChange={e => set('color', e.target.value)}
                  style={{ width: 36, height: 30, border: 'none', background: 'transparent', cursor: 'pointer' }} />
                <span style={{ fontSize: '0.7rem', fontFamily: MONO, color: 'var(--text-muted)' }}>{form.color}</span>
              </div>
            </label>
          </div>
        </div>

        {error && <div style={{ color: '#ef4444', fontSize: '0.75rem', marginTop: 10 }}>{error}</div>}

        <div style={{ display: 'flex', gap: 8, marginTop: 16, justifyContent: 'flex-end' }}>
          <button onClick={onClose} style={{ padding: '6px 14px', borderRadius: 4, border: '1px solid var(--border-panel)', background: 'transparent', color: 'var(--text-muted)', cursor: 'pointer' }}>
            Cancel
          </button>
          <button onClick={handleSubmit} disabled={createMutation.isPending}
            style={{ padding: '6px 14px', borderRadius: 4, border: 'none', background: '#22c55e', color: '#000', fontWeight: 700, cursor: 'pointer', opacity: createMutation.isPending ? 0.6 : 1 }}>
            {createMutation.isPending ? 'Creating...' : 'Add Instrument'}
          </button>
        </div>
      </div>
    </div>
  )
}

// ── Main Panel ───────────────────────────────────────────────────────────────

export function InstrumentRegistryPanel() {
  const { instruments, isLoading, error } = useInstrumentsAdmin()
  const toggleMutation = useToggleInstrument()
  const deleteMutation = useDeleteInstrument()
  const [showAdd, setShowAdd] = useState(false)
  const [confirmDelete, setConfirmDelete] = useState<string | null>(null)

  const [deleteError, setDeleteError] = useState<string | null>(null)
  const [deleteSuccess, setDeleteSuccess] = useState<string | null>(null)

  const handleToggle = useCallback((symbol: string, currentEnabled: boolean) => {
    toggleMutation.mutate({ symbol, enabled: !currentEnabled })
  }, [toggleMutation])

  const handleDelete = useCallback(async (symbol: string) => {
    setDeleteError(null)
    setDeleteSuccess(null)
    try {
      await deleteMutation.mutateAsync(symbol)
      setConfirmDelete(null)
      setDeleteSuccess(`✓ ${symbol} deleted — removed from all pages`)
      setTimeout(() => setDeleteSuccess(null), 5000)
    } catch (err: any) {
      setConfirmDelete(null)
      setDeleteError(err.message || 'Delete failed')
      setTimeout(() => setDeleteError(null), 6000)
    }
  }, [deleteMutation])

  if (isLoading) {
    return <div style={{ padding: 16, color: 'var(--text-muted)' }}>Loading instruments...</div>
  }

  if (error) {
    return <div style={{ padding: 16, color: '#ef4444' }}>Failed to load instruments: {error.message}</div>
  }

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
      {/* Header */}
      <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
        <div>
          <div style={{ fontSize: '0.85rem', fontWeight: 700, color: 'var(--text-primary)' }}>
            Instrument Registry
          </div>
          <div style={{ fontSize: '0.7rem', color: 'var(--text-muted)', marginTop: 2 }}>
            {instruments.length} instruments • Config-driven — zero code changes for new instruments
          </div>
        </div>
        <button onClick={() => setShowAdd(true)}
          style={{ padding: '6px 12px', borderRadius: 4, border: 'none', background: '#22c55e', color: '#000', fontWeight: 700, fontSize: '0.75rem', cursor: 'pointer' }}>
          + Add Instrument
        </button>
      </div>

      {/* Toast banners */}
      {deleteSuccess && (
        <div style={{ padding: '8px 12px', borderRadius: 6, background: '#22c55e18', border: '1px solid #22c55e44', color: '#22c55e', fontSize: '0.75rem', fontWeight: 600 }}>
          ✓ {deleteSuccess}
        </div>
      )}
      {deleteError && (
        <div style={{ padding: '8px 12px', borderRadius: 6, background: '#ef444418', border: '1px solid #ef444444', color: '#ef4444', fontSize: '0.75rem', fontWeight: 600 }}>
          ⚠️ {deleteError}
        </div>
      )}

      {/* Grid */}
      <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fill, minmax(200px, 1fr))', gap: 10 }}>
        {instruments.map((inst: InstrumentDef) => (
          <div key={inst.symbol} style={cardStyle(inst.color, inst.enabled)}>
            {/* Header row */}
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
              <span style={{ fontWeight: 700, fontSize: '0.85rem', fontFamily: MONO, color: inst.color }}>
                {inst.icon} {inst.symbol}
              </span>
              <span style={badgeStyle(inst.type)}>{inst.type}</span>
            </div>

            {/* Details */}
            <div style={{ fontSize: '0.7rem', color: 'var(--text-muted)', lineHeight: 1.4 }}>
              {inst.name}
            </div>
            <div style={{ fontSize: '0.65rem', color: 'var(--text-muted)', fontFamily: MONO }}>
              {inst.exchange}{inst.primary_exchange ? ` / ${inst.primary_exchange}` : ''} • {inst.market_hours} • Δ{inst.strike_step}
            </div>

            {/* Actions */}
            <div style={{ display: 'flex', gap: 6, marginTop: 4 }}>
              <button
                onClick={() => handleToggle(inst.symbol, inst.enabled)}
                disabled={toggleMutation.isPending}
                style={{
                  flex: 1, padding: '4px 8px', borderRadius: 3, border: 'none', fontSize: '0.65rem',
                  fontWeight: 700, cursor: 'pointer',
                  background: inst.enabled ? '#22c55e20' : '#64748b20',
                  color: inst.enabled ? '#22c55e' : '#94a3b8',
                }}>
                {inst.enabled ? '✓ Enabled' : '○ Disabled'}
              </button>
              {confirmDelete === inst.symbol ? (
                <>
                  <button onClick={() => handleDelete(inst.symbol)}
                    disabled={deleteMutation.isPending}
                    style={{ padding: '4px 8px', borderRadius: 3, border: 'none', background: '#ef444430', color: '#ef4444', fontSize: '0.65rem', fontWeight: 700, cursor: 'pointer' }}>
                    {deleteMutation.isPending ? '...' : `Delete ${inst.symbol}?`}
                  </button>
                  <button onClick={() => setConfirmDelete(null)}
                    style={{ padding: '4px 8px', borderRadius: 3, border: 'none', background: 'var(--bg-panel-alt)', color: 'var(--text-muted)', fontSize: '0.65rem', cursor: 'pointer' }}>
                    ✕
                  </button>
                </>
              ) : (
                <button onClick={() => setConfirmDelete(inst.symbol)}
                  style={{ padding: '4px 8px', borderRadius: 3, border: 'none', background: 'var(--bg-panel-alt)', color: 'var(--text-muted)', fontSize: '0.65rem', cursor: 'pointer' }}>
                  🗑
                </button>
              )}
            </div>
          </div>
        ))}
      </div>

      {/* Flags legend */}
      <div style={{ fontSize: '0.65rem', color: 'var(--text-muted)', display: 'flex', gap: 12, flexWrap: 'wrap', marginTop: 4 }}>
        <span>T = Tradeable (trade_preference)</span>
        <span>S = Scannable (bar_cache)</span>
        <span>Hot-reload: changes take effect immediately — no restart needed</span>
      </div>

      {/* Add dialog */}
      {showAdd && <AddInstrumentDialog onClose={() => setShowAdd(false)} />}
    </div>
  )
}
