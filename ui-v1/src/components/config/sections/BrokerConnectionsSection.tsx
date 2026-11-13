/**
 * Broker Connections — the Brokers page.
 *
 * One status source (GET /api/brokers → BrokerConnectionService), one Connect
 * per broker, and two plain engine choices. Per-instrument routing and option
 * history tools live under "Advanced".
 * Design: docs/specs/2026-10-29-broker-connections-design.md
 */
import { useCallback, useEffect, useState } from 'react'
import type { ConfigSectionProps } from './types'
import { BrokersPanel } from '../../brokers/BrokersPanel'

export function BrokerConnectionsSection({ showToast, onNavigateSection }: ConfigSectionProps) {
  const [advanced, setAdvanced] = useState(false)
  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 16 }}>
      <BrokersPanel showToast={showToast} onNavigateSection={onNavigateSection} />
      <button
        data-testid="brokers-advanced-toggle"
        onClick={() => setAdvanced(a => !a)}
        style={{
          alignSelf: 'flex-start', background: 'none', border: 'none', cursor: 'pointer',
          color: '#94a3b8', fontSize: 12, fontWeight: 600, padding: '4px 0',
        }}
      >
        {advanced ? '▾' : '▸'} Advanced — per-instrument routing and option history
      </button>
      {advanced && (
        <>
          <InstrumentRoutingMatrix showToast={showToast} />
          <OptionBarHistorySection showToast={showToast} />
        </>
      )}
    </div>
  )
}


// ── Per-Instrument Routing Matrix ────────────────────────────────────────────

const INSTRUMENT_INFO: Record<string, { label: string; type: string; brokers: string[] }> = {
  ES:  { label: 'E-mini S&P 500', type: 'Futures Option', brokers: ['default', 'ibkr', 'tastytrade'] },
  NQ:  { label: 'E-mini Nasdaq',  type: 'Futures Option', brokers: ['default', 'ibkr', 'tastytrade'] },
  SPX: { label: 'S&P 500 Index',  type: 'Index Option',   brokers: ['default', 'ibkr', 'tastytrade', 'tradier'] },
  SPY: { label: 'SPDR S&P ETF',   type: 'Equity Option',  brokers: ['default', 'ibkr', 'tastytrade', 'tradier'] },
  QQQ: { label: 'Nasdaq ETF',     type: 'Equity Option',  brokers: ['default', 'ibkr', 'tastytrade', 'tradier'] },
  IWM: { label: 'Russell 2000',   type: 'Equity Option',  brokers: ['default', 'ibkr', 'tastytrade', 'tradier'] },
}

const BROKER_LABELS: Record<string, string> = {
  default: '↑ Global',
  ibkr: 'IBKR',
  tastytrade: 'Tastytrade',
  tradier: 'Tradier',
}

const BROKER_COLORS: Record<string, string> = {
  default: '#64748b',
  ibkr: '#ef4444',
  tastytrade: '#22c55e',
  tradier: '#3b82f6',
}

function InstrumentRoutingMatrix({ showToast }: { showToast: (type: 'ok'|'err', msg: string) => void }) {
  const [routing, setRouting] = useState<Record<string, string>>({})
  const [globalExec, setGlobalExec] = useState('')
  const [dataBroker, setDataBroker] = useState('')
  const [loading, setLoading] = useState(true)
  const [saving, setSaving] = useState(false)

  useEffect(() => {
    fetch('/api/config/brokers/routing')
      .then(r => r.json())
      .then(data => {
        const perInst: Record<string, string> = {}
        if (data.per_instrument) {
          for (const [sym, info] of Object.entries(data.per_instrument as Record<string, any>)) {
            perInst[sym] = info.broker || 'default'
          }
        }
        setRouting(perInst)
        setGlobalExec(data.global_execution_broker || 'ibkr')
        setDataBroker(data.data_broker || 'ibkr')
        setLoading(false)
      })
      .catch(() => setLoading(false))
  }, [])

  const handleChange = (symbol: string, broker: string) => {
    setRouting(prev => ({ ...prev, [symbol]: broker }))
  }

  const handleSave = async () => {
    setSaving(true)
    try {
      const res = await fetch('/api/config/brokers/routing', {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ routing }),
      })
      const data = await res.json()
      if (data.success) {
        showToast('ok', 'Instrument routing saved ✓')
      } else {
        showToast('err', data.error || 'Failed to save routing')
      }
    } catch {
      showToast('err', 'Network error saving routing')
    }
    setSaving(false)
  }

  const resolvedBroker = (sym: string) => {
    const b = routing[sym] || 'default'
    return b === 'default' ? globalExec : b
  }

  if (loading) return null

  return (
    <div className="config-panel-card accent-gold" style={{ marginTop: 16 }}>
      <div className="config-panel-header">
        <div>
          <div className="config-panel-title">⚡ Per-Instrument Execution Routing</div>
          <div className="config-panel-subtitle">
            Route each instrument to a specific broker. "Global" uses the execution broker above ({BROKER_LABELS[globalExec] || globalExec}).
          </div>
        </div>
        <button
          onClick={handleSave}
          disabled={saving}
          style={{
            padding: '6px 14px', borderRadius: 6,
            background: 'linear-gradient(135deg, #c9a84c 0%, #b8953f 100%)',
            border: 'none', color: '#0f172a', fontSize: 11, fontWeight: 700,
            cursor: 'pointer', opacity: saving ? 0.5 : 1,
          }}
        >
          {saving ? 'Saving...' : 'Save Routing'}
        </button>
      </div>

      {/* Matrix Grid */}
      <div style={{
        display: 'grid', gridTemplateColumns: 'repeat(3, 1fr)',
        gap: 10, marginTop: 14,
      }}>
        {Object.entries(INSTRUMENT_INFO).map(([sym, info]) => {
          const currentBroker = routing[sym] || 'default'
          const resolved = resolvedBroker(sym)
          const color = BROKER_COLORS[resolved] || '#64748b'

          return (
            <div key={sym} style={{
              background: 'rgba(15,23,42,0.6)',
              border: `1px solid ${color}33`,
              borderRadius: 10, padding: '12px 14px',
              position: 'relative',
            }}>
              {/* Instrument badge */}
              <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 8 }}>
                <span style={{
                  fontSize: 14, fontWeight: 800, color: '#e2e8f0',
                  letterSpacing: '0.5px',
                }}>{sym}</span>
                <span style={{
                  fontSize: 8, color: '#475569', fontWeight: 600,
                  padding: '2px 6px', borderRadius: 4,
                  background: 'rgba(71,85,105,0.2)',
                }}>{info.type}</span>
              </div>

              {/* Broker selector */}
              <select
                value={currentBroker}
                onChange={e => handleChange(sym, e.target.value)}
                style={{
                  width: '100%', padding: '7px 10px',
                  background: '#0b1120', color: color,
                  border: `1px solid ${color}44`, borderRadius: 6,
                  fontSize: 11, fontWeight: 700, cursor: 'pointer',
                  fontFamily: 'inherit',
                }}
              >
                {info.brokers.map(b => (
                  <option key={b} value={b}>
                    {BROKER_LABELS[b] || b}{b === 'default' ? ` (${BROKER_LABELS[globalExec] || globalExec})` : ''}
                  </option>
                ))}
              </select>

              {/* Resolved indicator */}
              <div style={{
                marginTop: 6, fontSize: 9, color: color,
                display: 'flex', alignItems: 'center', gap: 4,
              }}>
                <span style={{
                  width: 5, height: 5, borderRadius: '50%',
                  background: color, boxShadow: `0 0 4px ${color}`,
                }}/>
                Orders → {BROKER_LABELS[resolved] || resolved}
              </div>
            </div>
          )
        })}
      </div>

      {/* Summary */}
      <div style={{
        marginTop: 14, padding: '10px 14px', borderRadius: 8,
        background: 'rgba(201,168,76,0.04)', border: '1px solid rgba(201,168,76,0.12)',
        fontSize: 10, color: '#94a3b8', lineHeight: 1.6,
      }}>
        <strong style={{ color: '#c9a84c' }}>Active Mode:</strong>{' '}
        Data from <strong style={{ color: BROKER_COLORS[dataBroker] || '#fff' }}>{BROKER_LABELS[dataBroker] || dataBroker}</strong>
        {' → '}Execution via{' '}
        {Object.entries(routing).filter(([,b]) => b !== 'default').length === 0
          ? <strong style={{ color: BROKER_COLORS[globalExec] || '#fff' }}>{BROKER_LABELS[globalExec] || globalExec} (all instruments)</strong>
          : <span>per-instrument routing (see above)</span>
        }
      </div>
    </div>
  )
}

// ── Option Bar History Section ────────────────────────────────────────────────

interface OptionBarHistoryConfig {
  history_source: string
  history_instruments: string[]
  history_min_bars: number
  history_refresh_interval_minutes: number
}

interface OptionBarHistoryResponse {
  success: boolean
  config: OptionBarHistoryConfig
  tastytrade_connected: boolean
  dxfeed_available: boolean
  current_bar_counts: Record<string, { total: number; ready: number }>
  valid_instruments: string[]
  valid_sources: string[]
}

const INSTRUMENT_LABELS: Record<string, string> = {
  SPX: 'SPX — Index options (CBOE)',
  ES:  'ES  — Futures options (CME)',
  NQ:  'NQ  — Nasdaq futures options (CME)',
  SPY: 'SPY — S&P 500 ETF options',
  QQQ: 'QQQ — Nasdaq 100 ETF options',
  IWM: 'IWM — Russell 2000 ETF options',
  TQQQ:'TQQQ — 3× Nasdaq ETF options',
  GLD: 'GLD — Gold ETF options',
}

const INSTRUMENT_COLORS: Record<string, string> = {
  SPX: '#c9a84c', ES: '#22c55e', NQ: '#3b82f6',
  SPY: '#8b5cf6', QQQ: '#ec4899', IWM: '#f97316',
  TQQQ: '#ef4444', GLD: '#eab308',
}

const SOURCE_LABELS: Record<string, { label: string; detail: string; color: string }> = {
  auto:   { label: 'Auto (Recommended)', detail: 'DXFeed if Tastytrade connected, IBKR otherwise', color: '#22c55e' },
  dxfeed: { label: 'DXFeed / Tastytrade', detail: 'Always use DXFeed — all strikes in ~30s, 0DTE included', color: '#3b82f6' },
  ibkr:   { label: 'IBKR HMDS only',      detail: 'Original behaviour — 10s/strike pacing, no 0DTE same-day', color: '#f59e0b' },
  none:   { label: 'Disabled',             detail: 'Live ticks only — no historical seed at startup', color: '#64748b' },
}

const INTERVAL_OPTIONS = [
  { value: 0,   label: 'Startup only (no top-up)' },
  { value: 15,  label: 'Every 15 minutes' },
  { value: 30,  label: 'Every 30 minutes' },
  { value: 60,  label: 'Every 60 minutes' },
  { value: 120, label: 'Every 2 hours' },
]

function OptionBarHistorySection({ showToast }: { showToast: (type: 'ok' | 'err', msg: string) => void }) {
  const [data, setData]       = useState<OptionBarHistoryResponse | null>(null)
  const [loading, setLoading] = useState(true)
  const [saving, setSaving]   = useState(false)
  const [seeding, setSeeding] = useState(false)
  const [dirty, setDirty]     = useState(false)

  // Local draft state
  const [source, setSource]       = useState('auto')
  const [instruments, setInstruments] = useState<string[]>([])
  const [minBars, setMinBars]     = useState(200)
  const [refreshInterval, setRefreshInterval] = useState(30)

  const load = useCallback(async () => {
    try {
      const res = await fetch('/api/config/brokers/option-bar-history')
      const json: OptionBarHistoryResponse = await res.json()
      setData(json)
      if (json.config) {
        setSource(json.config.history_source || 'auto')
        setInstruments(json.config.history_instruments || [])
        setMinBars(json.config.history_min_bars ?? 200)
        setRefreshInterval(json.config.history_refresh_interval_minutes ?? 30)
      }
      setDirty(false)
    } catch (e) {
      showToast('err', `Failed to load option bar history config: ${(e as Error).message}`)
    } finally {
      setLoading(false)
    }
  }, [showToast])

  useEffect(() => { load() }, [load])

  const toggleInstrument = (sym: string) => {
    setInstruments(prev =>
      prev.includes(sym) ? prev.filter(i => i !== sym) : [...prev, sym]
    )
    setDirty(true)
  }

  const handleSave = async () => {
    setSaving(true)
    try {
      const res = await fetch('/api/config/brokers/option-bar-history', {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          history_source: source,
          history_instruments: instruments,
          history_min_bars: minBars,
          history_refresh_interval_minutes: refreshInterval,
        }),
      })
      const json = await res.json()
      if (json.success) {
        showToast('ok', 'Option bar history config saved ✓')
        setDirty(false)
        await load()
      } else {
        showToast('err', json.error || 'Save failed')
      }
    } catch (e) {
      showToast('err', `Save error: ${(e as Error).message}`)
    }
    setSaving(false)
  }

  const handleSeedNow = async () => {
    setSeeding(true)
    try {
      const res = await fetch('/api/config/brokers/option-bar-history/seed-now', { method: 'POST' })
      const json = await res.json()
      if (json.success) {
        showToast('ok', json.message || 'Seeding started')
        // Refresh bar counts after a short delay
        setTimeout(() => load(), 5000)
      } else {
        showToast('err', json.error || 'Seed failed')
      }
    } catch (e) {
      showToast('err', `Seed error: ${(e as Error).message}`)
    }
    setSeeding(false)
  }

  if (loading) {
    return (
      <div className="config-panel-card accent-slate" style={{ marginTop: 16 }}>
        <div className="config-panel-header">
          <div className="config-panel-title">📊 Option Historical Data</div>
        </div>
        <div style={{ padding: '16px', color: '#64748b', fontSize: 12 }}>Loading…</div>
      </div>
    )
  }

  const tastyConnected = data?.tastytrade_connected ?? false
  const barCounts      = data?.current_bar_counts ?? {}
  const allInstruments = data?.valid_instruments ?? Object.keys(INSTRUMENT_LABELS)
  const srcInfo        = SOURCE_LABELS[source] ?? SOURCE_LABELS.auto

  // Compute readiness summary
  const totalReady = Object.values(barCounts).reduce((s, v) => s + v.ready, 0)
  const totalAll   = Object.values(barCounts).reduce((s, v) => s + v.total, 0)
  const readyPct   = totalAll > 0 ? Math.round((totalReady / totalAll) * 100) : 0

  return (
    <div className="config-panel-card" style={{
      marginTop: 20,
      borderLeft: '3px solid #3b82f6',
      background: 'rgba(15,23,42,0.7)',
    }}>
      {/* ── Header ── */}
      <div className="config-panel-header">
        <div>
          <div className="config-panel-title" style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <span>📊</span>
            <span>Option Historical Data</span>
            {totalAll > 0 && (
              <span style={{
                fontSize: 10, padding: '2px 8px', borderRadius: 4, fontWeight: 700,
                background: readyPct >= 90 ? 'rgba(34,197,94,0.15)' : readyPct >= 50 ? 'rgba(245,158,11,0.15)' : 'rgba(239,68,68,0.15)',
                color: readyPct >= 90 ? '#4ade80' : readyPct >= 50 ? '#fbbf24' : '#f87171',
                border: `1px solid ${readyPct >= 90 ? 'rgba(34,197,94,0.3)' : readyPct >= 50 ? 'rgba(245,158,11,0.3)' : 'rgba(239,68,68,0.3)'}`,
              }}>
                {readyPct}% warm ({totalReady}/{totalAll} strikes)
              </span>
            )}
          </div>
          <div className="config-panel-subtitle">
            Seeds 5-day 2-min option bars at startup so VOG and OSS have full indicator history immediately.
          </div>
        </div>

        {/* Seed Now button */}
        <button
          onClick={handleSeedNow}
          disabled={seeding || !tastyConnected && source === 'dxfeed'}
          title={!tastyConnected ? 'Tastytrade not connected' : 'Trigger immediate DXFeed seed'}
          style={{
            padding: '7px 14px', borderRadius: 6, fontSize: 11, fontWeight: 700,
            cursor: (seeding || (!tastyConnected && source === 'dxfeed')) ? 'not-allowed' : 'pointer',
            background: seeding ? '#1e293b' : 'linear-gradient(135deg, #3b82f6 0%, #2563eb 100%)',
            border: '1px solid rgba(59,130,246,0.5)',
            color: seeding ? '#64748b' : '#fff',
            opacity: (!tastyConnected && source === 'dxfeed') ? 0.5 : 1,
            transition: 'all 0.2s',
            whiteSpace: 'nowrap',
          }}
        >
          {seeding ? '⏳ Seeding…' : '⚡ Seed Now'}
        </button>
      </div>

      <div className="config-panel-body" style={{ padding: '0 16px 16px' }}>

        {/* ── Tastytrade status banner ── */}
        <div style={{
          marginBottom: 14, padding: '9px 12px', borderRadius: 7,
          background: tastyConnected
            ? 'rgba(34,197,94,0.06)' : 'rgba(245,158,11,0.06)',
          border: `1px solid ${tastyConnected ? 'rgba(34,197,94,0.25)' : 'rgba(245,158,11,0.25)'}`,
          display: 'flex', alignItems: 'center', gap: 8,
        }}>
          <span style={{
            width: 7, height: 7, borderRadius: '50%', flexShrink: 0,
            background: tastyConnected ? '#22c55e' : '#f59e0b',
            boxShadow: tastyConnected ? '0 0 6px #22c55e' : 'none',
          }} />
          <div style={{ fontSize: 11 }}>
            {tastyConnected ? (
              <span style={{ color: '#4ade80', fontWeight: 600 }}>
                Tastytrade connected — DXFeed seeding available ✓
                <span style={{ color: '#64748b', fontWeight: 400, marginLeft: 6 }}>
                  All strikes seed in ~30s · 0DTE same-day history included
                </span>
              </span>
            ) : (
              <span style={{ color: '#fbbf24', fontWeight: 600 }}>
                Tastytrade not connected
                <span style={{ color: '#64748b', fontWeight: 400, marginLeft: 6 }}>
                  DXFeed seeding unavailable · IBKR fallback active (pacing applies)
                </span>
              </span>
            )}
          </div>
        </div>

        {/* ── History Source ── */}
        <div style={{ marginBottom: 14 }}>
          <div style={{ fontSize: 11, color: '#94a3b8', fontWeight: 600, marginBottom: 8, textTransform: 'uppercase', letterSpacing: '0.5px' }}>
            History Source
          </div>
          <div style={{ display: 'grid', gridTemplateColumns: 'repeat(2, 1fr)', gap: 8 }}>
            {(data?.valid_sources ?? Object.keys(SOURCE_LABELS)).map(s => {
              const info = SOURCE_LABELS[s] ?? { label: s, detail: '', color: '#64748b' }
              const active = source === s
              const unavailable = s === 'dxfeed' && !tastyConnected
              return (
                <button
                  key={s}
                  type="button"
                  disabled={unavailable}
                  onClick={() => { setSource(s); setDirty(true) }}
                  style={{
                    padding: '10px 12px', borderRadius: 7, cursor: unavailable ? 'not-allowed' : 'pointer',
                    background: active ? `${info.color}18` : 'rgba(15,23,42,0.6)',
                    border: `1px solid ${active ? info.color + '60' : '#1e293b'}`,
                    textAlign: 'left', transition: 'all 0.15s',
                    opacity: unavailable ? 0.45 : 1,
                  }}
                >
                  <div style={{ fontSize: 11, fontWeight: 700, color: active ? info.color : '#e2e8f0' }}>
                    {active && <span style={{ marginRight: 5 }}>●</span>}
                    {info.label}
                  </div>
                  <div style={{ fontSize: 10, color: '#64748b', marginTop: 3 }}>
                    {info.detail}
                  </div>
                </button>
              )
            })}
          </div>
        </div>

        {/* ── Instruments to seed ── */}
        <div style={{ marginBottom: 14 }}>
          <div style={{ fontSize: 11, color: '#94a3b8', fontWeight: 600, marginBottom: 4, textTransform: 'uppercase', letterSpacing: '0.5px' }}>
            Instruments to Seed
          </div>
          <div style={{ fontSize: 10, color: '#475569', marginBottom: 8 }}>
            Only selected instruments get historical bars seeded at startup. Pick only what you trade — each instrument adds ~5–15s to startup seeding.
            Leave all unchecked to follow the active trade preference.
          </div>
          <div style={{ display: 'grid', gridTemplateColumns: 'repeat(2, 1fr)', gap: 6 }}>
            {allInstruments.map(sym => {
              const selected = instruments.includes(sym)
              const color    = INSTRUMENT_COLORS[sym] || '#64748b'
              const counts   = barCounts[sym]
              const symReady = counts ? Math.round((counts.ready / (counts.total || 1)) * 100) : null

              return (
                <label
                  key={sym}
                  style={{
                    display: 'flex', alignItems: 'center', gap: 10,
                    padding: '9px 12px', borderRadius: 7, cursor: 'pointer',
                    background: selected ? `${color}12` : 'rgba(15,23,42,0.5)',
                    border: `1px solid ${selected ? color + '50' : '#1e293b'}`,
                    transition: 'all 0.15s', userSelect: 'none',
                  }}
                >
                  <input
                    type="checkbox"
                    checked={selected}
                    onChange={() => toggleInstrument(sym)}
                    style={{ width: 14, height: 14, accentColor: color, cursor: 'pointer', flexShrink: 0 }}
                  />
                  <div style={{ flex: 1, minWidth: 0 }}>
                    <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                      <span style={{ fontSize: 12, fontWeight: 700, color: selected ? color : '#94a3b8' }}>
                        {sym}
                      </span>
                      {/* Live readiness pill */}
                      {symReady !== null && (
                        <span style={{
                          fontSize: 9, padding: '1px 6px', borderRadius: 3, fontWeight: 600,
                          background: symReady >= 90 ? 'rgba(34,197,94,0.15)' : symReady >= 50 ? 'rgba(245,158,11,0.12)' : 'rgba(239,68,68,0.12)',
                          color: symReady >= 90 ? '#4ade80' : symReady >= 50 ? '#fbbf24' : '#f87171',
                        }}>
                          {symReady}% warm
                        </span>
                      )}
                    </div>
                    <div style={{ fontSize: 9, color: '#475569', marginTop: 1 }}>
                      {INSTRUMENT_LABELS[sym]?.split('—')[1]?.trim() ?? ''}
                    </div>
                  </div>
                </label>
              )
            })}
          </div>
          {instruments.length === 0 && (
            <div style={{ marginTop: 6, fontSize: 10, color: '#475569', fontStyle: 'italic', paddingLeft: 2 }}>
              ↳ No instruments selected — will seed the active trade preference at startup
            </div>
          )}
        </div>

        {/* ── Min Bars + Refresh Interval (side by side) ── */}
        <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 12, marginBottom: 16 }}>

          {/* Min bars required */}
          <div>
            <div style={{ fontSize: 11, color: '#94a3b8', fontWeight: 600, marginBottom: 6, textTransform: 'uppercase', letterSpacing: '0.5px' }}>
              Min Bars Required
            </div>
            <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
              <input
                type="number"
                min={50} max={2500} step={25}
                value={minBars}
                onChange={e => { setMinBars(Number(e.target.value)); setDirty(true) }}
                style={{
                  width: 80, padding: '7px 10px', textAlign: 'center',
                  background: '#0f172a', border: '1px solid #334155',
                  borderRadius: 6, fontSize: 13, fontWeight: 700,
                  color: minBars >= 200 ? '#4ade80' : minBars >= 100 ? '#fbbf24' : '#f87171',
                }}
              />
              <div>
                <div style={{ fontSize: 10, color: '#64748b' }}>
                  {minBars * 2} min of bars
                </div>
                <div style={{ fontSize: 9, color: minBars >= 200 ? '#4ade80' : '#f59e0b' }}>
                  {minBars >= 200 ? '✓ EMA50 converged' : '⚠ EMA accuracy limited'}
                </div>
              </div>
            </div>
            <div style={{ fontSize: 9, color: '#475569', marginTop: 4 }}>
              200 = full indicator accuracy · 100 = good for RTH · 50 = minimal
            </div>
            <div style={{ fontSize: 9, color: '#475569', marginTop: 2 }}>
              This value is synced to all VOG strategy lanes on save.
            </div>
          </div>

          {/* Top-up interval */}
          <div>
            <div style={{ fontSize: 11, color: '#94a3b8', fontWeight: 600, marginBottom: 6, textTransform: 'uppercase', letterSpacing: '0.5px' }}>
              Mid-Session Top-Up
            </div>
            <select
              value={refreshInterval}
              onChange={e => { setRefreshInterval(Number(e.target.value)); setDirty(true) }}
              style={{
                width: '100%', padding: '7px 10px',
                background: '#0f172a', border: '1px solid #334155',
                borderRadius: 6, fontSize: 11, color: '#e2e8f0', cursor: 'pointer',
              }}
            >
              {INTERVAL_OPTIONS.map(opt => (
                <option key={opt.value} value={opt.value}>{opt.label}</option>
              ))}
            </select>
            <div style={{ fontSize: 9, color: '#475569', marginTop: 4 }}>
              Re-seeds far-OTM strikes added mid-session by the sliding window.
              Has no effect if all strikes already have ≥ {minBars} bars.
            </div>
          </div>
        </div>

        {/* ── Live bar count table ── */}
        {Object.keys(barCounts).length > 0 && (
          <div style={{ marginBottom: 14 }}>
            <div style={{ fontSize: 11, color: '#94a3b8', fontWeight: 600, marginBottom: 6, textTransform: 'uppercase', letterSpacing: '0.5px' }}>
              Current Readiness
            </div>
            <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
              {Object.entries(barCounts).map(([sym, counts]) => {
                const pct   = counts.total > 0 ? Math.round((counts.ready / counts.total) * 100) : 0
                const color = pct >= 90 ? '#22c55e' : pct >= 50 ? '#f59e0b' : '#ef4444'
                return (
                  <div key={sym} style={{
                    padding: '7px 12px', borderRadius: 7, minWidth: 80, textAlign: 'center',
                    background: 'rgba(15,23,42,0.7)', border: `1px solid ${color}33`,
                  }}>
                    <div style={{ fontSize: 12, fontWeight: 700, color: INSTRUMENT_COLORS[sym] || '#e2e8f0' }}>{sym}</div>
                    <div style={{ fontSize: 14, fontWeight: 800, color, marginTop: 2 }}>{pct}%</div>
                    <div style={{ fontSize: 9, color: '#475569', marginTop: 1 }}>
                      {counts.ready}/{counts.total} strikes
                    </div>
                  </div>
                )
              })}
            </div>
          </div>
        )}

        {/* ── Save + restart note ── */}
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', flexWrap: 'wrap', gap: 10 }}>
          <div style={{ fontSize: 10, color: '#475569', fontStyle: 'italic' }}>
            {dirty
              ? '● Unsaved changes — save to persist, then restart to apply seeding'
              : 'Changes require restart to apply the new seeding strategy.'}
          </div>
          <button
            onClick={handleSave}
            disabled={saving || !dirty}
            style={{
              padding: '8px 20px', borderRadius: 6, fontSize: 12, fontWeight: 700,
              cursor: (saving || !dirty) ? 'not-allowed' : 'pointer',
              background: dirty
                ? 'linear-gradient(135deg, #c9a84c 0%, #b8953f 100%)'
                : '#1e293b',
              border: `1px solid ${dirty ? '#c9a84c60' : '#334155'}`,
              color: dirty ? '#0f172a' : '#475569',
              transition: 'all 0.2s',
            }}
          >
            {saving ? 'Saving…' : dirty ? 'Save Changes' : 'Saved ✓'}
          </button>
        </div>

      </div>
    </div>
  )
}
