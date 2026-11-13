/**
 * GatesPanel — per-strategy "Guards & Gates" editor.
 *
 * Bound to a single lane / Veera strategy's `gates` JSON. Default state
 * (empty `gates`) means NO entry gates are enforced — the strategy fires
 * on every matching signal. Operators opt INTO each gate explicitly so
 * brand-new strategies can never inherit a silent block.
 */
import { useEffect, useState } from 'react'

import { getStrategyRejections, type StrategyGates, type StrategyRejection } from '../../../services/api'

type Props = {
  /**
   * Current gates value. Pass an empty object `{}` to mean "all gates off".
   * A raw JSON string is tolerated and normalised (see normalizeGates).
   */
  value: StrategyGates | string | null | undefined
  /** Called with the new gates value on every edit. */
  onChange: (next: StrategyGates) => void
  /** Strategy/lane id used to fetch rejection history. */
  strategyId: string
  /** Show the rejection feed (defaults to true). */
  showRejections?: boolean
}

const GATE_TAG_COLORS: Record<string, string> = {
  vix: '#fbbf24',           // amber
  session: '#60a5fa',       // blue
  bias: '#a78bfa',          // violet
  whipsaw: '#f87171',       // red
  circuit_breaker: '#fb923c', // orange
  veera_rules: '#34d399',   // emerald
}

function GateTag({ gate }: { gate: string }) {
  const color = GATE_TAG_COLORS[gate] ?? '#94a3b8'
  return (
    <span
      style={{
        display: 'inline-block',
        padding: '2px 6px',
        borderRadius: 4,
        background: `${color}22`,
        color,
        fontSize: 10,
        fontWeight: 700,
        letterSpacing: 0.5,
        textTransform: 'uppercase',
      }}
    >
      {gate.replace(/_/g, ' ')}
    </span>
  )
}

/**
 * Coerce whatever the API handed us into a real gates object.
 *
 * `gates` is a JSON TEXT column. If a raw string ever reaches this component,
 * `Object.keys()` walks its character indices — so "{}" reports 2 active gates —
 * and `{...gates}` spreads to `{0:"{",1:"}"}`, which would be persisted on the
 * next edit. Normalising here keeps the panel correct regardless of producer.
 */
export function normalizeGates(value: StrategyGates | string | null | undefined): StrategyGates {
  if (!value) return {}
  if (typeof value === 'string') {
    try {
      const parsed = JSON.parse(value)
      return parsed && typeof parsed === 'object' && !Array.isArray(parsed) ? parsed : {}
    } catch {
      return {}
    }
  }
  return typeof value === 'object' && !Array.isArray(value) ? value : {}
}

export function GatesPanel({ value, onChange, strategyId, showRejections = true }: Props) {
  const gates: StrategyGates = normalizeGates(value)
  const isClean = Object.keys(gates).length === 0
  const [open, setOpen] = useState<boolean>(false)
  const [rejections, setRejections] = useState<StrategyRejection[]>([])
  const [loading, setLoading] = useState(false)

  useEffect(() => {
    if (!showRejections || !strategyId) return
    let cancelled = false
    const load = async () => {
      try {
        setLoading(true)
        const res = await getStrategyRejections(strategyId)
        if (cancelled) return
        const list = res?.rejections?.[strategyId] ?? []
        setRejections(list.slice().reverse())
      } catch {
        // silent — no rejections yet is normal
      } finally {
        if (!cancelled) setLoading(false)
      }
    }
    load()
    const t = setInterval(load, 10000)
    return () => {
      cancelled = true
      clearInterval(t)
    }
  }, [strategyId, showRejections])

  const setVixMin = (v: number | null) => {
    const next: StrategyGates = { ...gates }
    next.vix = { ...(next.vix ?? {}), min_entry: v }
    if (v === null) delete next.vix.min_entry
    if (Object.keys(next.vix).length === 0) delete next.vix
    onChange(next)
  }

  const setEod = (v: string | null) => {
    const next: StrategyGates = { ...gates }
    next.session = { ...(next.session ?? {}), eod_cutoff_et: v }
    if (v === null) delete next.session.eod_cutoff_et
    if (Object.keys(next.session).length === 0) delete next.session
    onChange(next)
  }

  const setEntryCutoff = (v: string | null) => {
    const next: StrategyGates = { ...gates }
    next.session = { ...(next.session ?? {}), entry_cutoff_et: v }
    if (v === null) delete next.session.entry_cutoff_et
    if (Object.keys(next.session).length === 0) delete next.session
    onChange(next)
  }

  const setWhipsaw = (on: boolean) => {
    const next: StrategyGates = { ...gates }
    next.whipsaw = { intraday_block_enabled: on }
    if (!on) delete next.whipsaw
    onChange(next)
  }

  const setCircuitBreaker = (count: number | null, minutes: number | null) => {
    const next: StrategyGates = { ...gates }
    next.circuit_breaker = {
      ...(next.circuit_breaker ?? {}),
      consec_loss_count: count,
      consec_loss_minutes: minutes,
    }
    if (count === null && minutes === null) delete next.circuit_breaker
    onChange(next)
  }

  const setBias = (on: boolean) => {
    const next: StrategyGates = { ...gates }
    next.bias = on
      ? { daily_4_8_ema: { enabled: true, symbol: 'SPX', ema_fast: 4, ema_slow: 8 } }
      : {}
    if (!on) delete next.bias
    onChange(next)
  }

  const clearAll = () => onChange({})

  const vixMin = gates.vix?.min_entry ?? null
  const eod = gates.session?.eod_cutoff_et ?? null
  const entryCutoff = gates.session?.entry_cutoff_et ?? null
  const whipsawOn = Boolean(gates.whipsaw?.intraday_block_enabled)
  const cbCount = gates.circuit_breaker?.consec_loss_count ?? null
  const cbMinutes = gates.circuit_breaker?.consec_loss_minutes ?? null
  const biasOn = Boolean(gates.bias?.daily_4_8_ema?.enabled)

  return (
    <div
      style={{
        marginTop: 4,
        border: '1px solid rgba(148, 163, 184, 0.12)',
        borderRadius: 6,
        background: 'rgba(15, 23, 42, 0.3)',
      }}
    >
      <button
        type="button"
        onClick={() => setOpen(o => !o)}
        style={{
          width: '100%',
          padding: '7px 10px',
          background: 'transparent',
          color: isClean ? '#64748b' : '#fbbf24',
          border: 'none',
          textAlign: 'left',
          cursor: 'pointer',
          fontSize: 10,
          fontWeight: 700,
          letterSpacing: 0.5,
          textTransform: 'uppercase',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
        }}
      >
        <span>🛡️ Guards & Gates {isClean ? '— none' : `— ${Object.keys(gates).length} active`}</span>
        <span style={{ fontSize: 9, opacity: 0.6 }}>{open ? '▲' : '▼'}</span>
      </button>

      {open && (
        <div style={{ padding: '4px 12px 12px', display: 'flex', flexDirection: 'column', gap: 10 }}>
          <div style={{ fontSize: 10, color: '#94a3b8', fontStyle: 'italic' }}>
            New strategies start with NO gates. Add a gate ONLY if you need it —
            a missing gate ⇒ trade fires immediately.
          </div>

          {/* VIX min entry */}
          <Row label="VIX Min Entry" hint="Block when VIX < N. Empty = no floor.">
            <input
              type="number"
              min={0}
              max={50}
              step={0.5}
              placeholder="off"
              value={vixMin ?? ''}
              onChange={e => setVixMin(e.target.value === '' ? null : Number(e.target.value))}
              style={inputStyle}
            />
            <span style={unitStyle}>VIX</span>
          </Row>

          {/* Entry cutoff */}
          <Row label="Entry Cutoff (ET)" hint="No new entries after this time. Empty = no cutoff.">
            <select
              value={entryCutoff ?? ''}
              onChange={e => setEntryCutoff(e.target.value === '' ? null : e.target.value)}
              style={selectStyle}
            >
              <option value="">off</option>
              <option value="11:00">11:00</option>
              <option value="12:00">12:00</option>
              <option value="13:00">13:00</option>
              <option value="14:00">14:00</option>
              <option value="14:30">14:30</option>
              <option value="15:00">15:00</option>
            </select>
          </Row>

          {/* EOD cutoff */}
          <Row label="EOD Cutoff (ET)" hint="Block entries from this time until 16:00 ET.">
            <select
              value={eod ?? ''}
              onChange={e => setEod(e.target.value === '' ? null : e.target.value)}
              style={selectStyle}
            >
              <option value="">off</option>
              <option value="14:30">14:30</option>
              <option value="15:00">15:00</option>
              <option value="15:15">15:15</option>
              <option value="15:30">15:30</option>
              <option value="15:45">15:45</option>
            </select>
          </Row>

          {/* Whipsaw */}
          <Row label="Intraday Whipsaw Block" hint="After 1 loss on same scanner+direction, block rest of day.">
            <Toggle on={whipsawOn} onChange={setWhipsaw} />
          </Row>

          {/* Daily bias */}
          <Row label="Daily 4/8 EMA Bias" hint="Block trades that fight the daily SPX 4 vs 8 EMA bias.">
            <Toggle on={biasOn} onChange={setBias} />
          </Row>

          {/* Circuit breaker */}
          <Row label="Consec Loss Pause" hint="Pause lane after N losses in M minutes.">
            <input
              type="number"
              min={0}
              max={20}
              placeholder="N"
              value={cbCount ?? ''}
              onChange={e => setCircuitBreaker(e.target.value === '' ? null : Number(e.target.value), cbMinutes)}
              style={{ ...inputStyle, width: 50 }}
            />
            <span style={unitStyle}>losses</span>
            <input
              type="number"
              min={0}
              max={1440}
              placeholder="min"
              value={cbMinutes ?? ''}
              onChange={e => setCircuitBreaker(cbCount, e.target.value === '' ? null : Number(e.target.value))}
              style={{ ...inputStyle, width: 60 }}
            />
            <span style={unitStyle}>min</span>
          </Row>

          {!isClean && (
            <button
              type="button"
              onClick={clearAll}
              style={{
                marginTop: 4,
                padding: '4px 10px',
                background: 'rgba(248, 113, 113, 0.15)',
                color: '#f87171',
                border: '1px solid rgba(248, 113, 113, 0.3)',
                borderRadius: 4,
                cursor: 'pointer',
                fontSize: 10,
                fontWeight: 700,
                alignSelf: 'flex-start',
              }}
            >
              Clear ALL gates
            </button>
          )}

          {showRejections && (
            <div style={{ marginTop: 8, paddingTop: 8, borderTop: '1px solid rgba(148, 163, 184, 0.15)' }}>
              <div style={{ fontSize: 10, color: '#94a3b8', fontWeight: 700, textTransform: 'uppercase', marginBottom: 4 }}>
                Recent rejections {loading ? '· loading…' : `(${rejections.length})`}
              </div>
              {rejections.length === 0 ? (
                <div style={{ fontSize: 10, color: '#64748b', fontStyle: 'italic' }}>
                  No rejections recorded — strategy is firing or no signals matched.
                </div>
              ) : (
                <div style={{ display: 'flex', flexDirection: 'column', gap: 4, maxHeight: 160, overflowY: 'auto' }}>
                  {rejections.map((r, i) => (
                    <div
                      key={`${r.ts}-${i}`}
                      style={{
                        display: 'flex',
                        gap: 8,
                        alignItems: 'center',
                        fontSize: 10,
                        color: '#cbd5e1',
                        padding: '4px 6px',
                        background: 'rgba(15, 23, 42, 0.6)',
                        borderRadius: 3,
                      }}
                    >
                      <span style={{ color: '#64748b', minWidth: 60 }}>{r.ts.slice(11, 19)}</span>
                      <GateTag gate={r.gate || 'unknown'} />
                      <span style={{ color: '#94a3b8' }}>{r.scanner}</span>
                      <span style={{ color: '#cbd5e1', flex: 1 }}>{r.reason}</span>
                    </div>
                  ))}
                </div>
              )}
            </div>
          )}
        </div>
      )}
    </div>
  )
}

const inputStyle: React.CSSProperties = {
  width: 70,
  padding: '4px 6px',
  background: 'rgba(15, 23, 42, 0.6)',
  border: '1px solid rgba(148, 163, 184, 0.3)',
  borderRadius: 4,
  color: '#e2e8f0',
  fontSize: 11,
}
const selectStyle: React.CSSProperties = { ...inputStyle, width: 90 }
const unitStyle: React.CSSProperties = { fontSize: 10, color: '#64748b' }

function Row({
  label,
  hint,
  children,
}: {
  label: string
  hint?: string
  children: React.ReactNode
}) {
  return (
    <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
      <div style={{ flex: 1 }}>
        <div style={{ fontSize: 11, color: '#e2e8f0', fontWeight: 600 }}>{label}</div>
        {hint && <div style={{ fontSize: 9, color: '#64748b' }}>{hint}</div>}
      </div>
      <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>{children}</div>
    </div>
  )
}

function Toggle({ on, onChange }: { on: boolean; onChange: (next: boolean) => void }) {
  return (
    <button
      type="button"
      onClick={() => onChange(!on)}
      style={{
        width: 36,
        height: 18,
        borderRadius: 9,
        background: on ? '#22c55e' : 'rgba(148, 163, 184, 0.3)',
        border: 'none',
        cursor: 'pointer',
        position: 'relative',
        transition: 'background 0.15s',
      }}
    >
      <div
        style={{
          position: 'absolute',
          top: 2,
          left: on ? 20 : 2,
          width: 14,
          height: 14,
          borderRadius: '50%',
          background: '#fff',
          transition: 'left 0.15s',
        }}
      />
    </button>
  )
}
