/**
 * "Why is the engine not trading?" — the self-service answer.
 *
 * The operator's own words: "Even my self i dont know why some times engine wont
 * trade i wil ask kiro but kiro may not be there for ever with me."
 *
 * That is the requirement. Roughly forty conditions can stop an automated entry
 * and each one logs its own line in its own vocabulary. Nobody should have to
 * read source, or ask an engineer, to find out which one is active.
 *
 * Reads /api/system/why-not-trading, which walks the gates in the engine's own
 * order and reports the first one actually blocking. Every check is listed
 * underneath so nothing is hidden, and each carries a Technical line for support.
 *
 * Deliberate choices:
 *  - Benign blocks (EOD cutoff, position limit reached, market closed, boot) are
 *    shown in blue, not red. They are the settings working. Colouring them as
 *    faults is how a healthy platform gets read as broken.
 *  - "Nothing is blocking" is stated explicitly. Silence is not reassurance.
 *  - The engine's own per-strategy refusals are shown, translated. They always
 *    existed at /api/v2-execution/strategy-rejections and nobody could find them.
 */

import { useCallback, useEffect, useState } from 'react'

const POLL_MS = 20_000

type GateStatus = 'ok' | 'blocking' | 'waiting' | 'unknown' | 'not_applicable'

interface Gate {
  key: string
  title: string
  status: GateStatus
  detail?: string
  action?: string
  benign?: boolean
  technical?: string
}

interface Refusal {
  strategy: string
  scanner: string
  direction: string
  when: string
  why: string
  technical?: string
}

interface Diagnosis {
  verdict: 'trading' | 'waiting' | 'blocked' | 'unknown'
  headline: string
  what_to_do?: string
  blocking_count: number
  gates: Gate[]
  recent_refusals: Refusal[]
  counters?: { signals_processed?: number; trades_completed?: number }
}

const VERDICT = {
  trading: { icon: '✓', color: '#4ade80', label: 'Ready to trade' },
  waiting: { icon: '⏳', color: '#93c5fd', label: 'Waiting' },
  blocked: { icon: '⏸', color: '#fbbf24', label: 'Paused' },
  unknown: { icon: '?', color: '#94a3b8', label: 'Unknown' },
} as const

function mark(g: Gate) {
  if (g.status === 'ok') return { icon: '✓', color: '#4ade80' }
  if (g.status === 'blocking') return g.benign
    ? { icon: '⏸', color: '#93c5fd' }   // the settings working, not a fault
    : { icon: '!', color: '#fbbf24' }
  if (g.status === 'waiting') return { icon: '⏳', color: '#93c5fd' }
  return { icon: '·', color: '#64748b' }
}

export function WhyNotTrading({ onClose }: { onClose?: () => void }) {
  const [data, setData] = useState<Diagnosis | null>(null)
  const [showAll, setShowAll] = useState(false)
  const [showTech, setShowTech] = useState(false)
  const [busy, setBusy] = useState(false)

  const load = useCallback(async () => {
    try {
      const res = await fetch('/api/system/why-not-trading', { cache: 'no-store' })
      if (!res.ok) return
      const body = await res.json()
      const d = body?.data ?? body
      if (d && Array.isArray(d.gates)) setData(d as Diagnosis)
    } catch { /* keep the last good answer */ }
  }, [])

  useEffect(() => {
    load()
    const id = window.setInterval(load, POLL_MS)
    return () => window.clearInterval(id)
  }, [load])

  if (!data) {
    return (
      <div style={{ padding: 16, fontSize: 12, color: '#94a3b8' }}>
        Checking why the engine is or is not trading…
      </div>
    )
  }

  const v = VERDICT[data.verdict] ?? VERDICT.unknown
  const blockers = data.gates.filter(g => g.status === 'blocking' || g.status === 'waiting')
  const visible = showAll ? data.gates : blockers

  return (
    <section
      aria-label="Why the engine is not trading"
      style={{
        borderRadius: 12,
        border: `1px solid ${v.color}44`,
        background: 'linear-gradient(135deg, rgba(20,28,45,0.96), rgba(11,17,32,0.98))',
        overflow: 'hidden',
      }}
    >
      {/* Verdict */}
      <div style={{
        display: 'flex', alignItems: 'flex-start', gap: 12,
        padding: '14px 16px', borderBottom: '1px solid rgba(30,41,59,0.9)',
      }}>
        <span aria-hidden="true" style={{
          flexShrink: 0, width: 26, height: 26, borderRadius: '50%',
          display: 'flex', alignItems: 'center', justifyContent: 'center',
          fontSize: 13, fontWeight: 800,
          background: `${v.color}1f`, color: v.color, border: `1px solid ${v.color}55`,
        }}>{v.icon}</span>

        <div style={{ flex: 1, minWidth: 0 }}>
          <div style={{
            fontSize: 10, fontWeight: 700, letterSpacing: '0.6px',
            textTransform: 'uppercase', color: v.color, marginBottom: 3,
          }}>
            {v.label}
          </div>
          <div style={{ fontSize: 13, color: '#e2e8f0', lineHeight: 1.55, fontWeight: 600 }}>
            {data.headline}
          </div>
          {data.what_to_do && (
            <div style={{ fontSize: 12, color: '#fbbf24', marginTop: 6, lineHeight: 1.55 }}>
              → {data.what_to_do}
            </div>
          )}
          {data.counters && (
            <div style={{ fontSize: 10, color: '#64748b', marginTop: 6, fontFamily: 'ui-monospace, monospace' }}>
              {data.counters.signals_processed ?? 0} signal(s) evaluated
              {' · '}{data.counters.trades_completed ?? 0} trade(s) completed
            </div>
          )}
        </div>

        <button
          type="button"
          onClick={async () => { setBusy(true); await load(); window.setTimeout(() => setBusy(false), 400) }}
          disabled={busy}
          style={{
            flexShrink: 0, padding: '6px 12px', borderRadius: 7, fontSize: 11, fontWeight: 700,
            background: 'rgba(201,168,76,0.12)', color: '#e2c87a',
            border: '1px solid rgba(201,168,76,0.4)',
            cursor: busy ? 'default' : 'pointer', opacity: busy ? 0.6 : 1,
          }}
        >{busy ? 'Checking…' : 'Re-check'}</button>

        {onClose && (
          <button
            type="button" onClick={onClose} aria-label="Close"
            style={{
              flexShrink: 0, padding: '6px 10px', borderRadius: 7, fontSize: 11,
              background: 'transparent', color: '#64748b',
              border: '1px solid #1e293b', cursor: 'pointer',
            }}
          >✕</button>
        )}
      </div>

      {/* Checks */}
      <div style={{ padding: '8px 16px 12px' }}>
        {visible.length === 0 && (
          <div style={{ fontSize: 12, color: '#4ade80', padding: '8px 0' }}>
            Every check passed.
          </div>
        )}

        {visible.map(g => {
          const m = mark(g)
          return (
            <div key={g.key} style={{
              display: 'flex', gap: 11, padding: '9px 0',
              borderBottom: '1px solid rgba(30,41,59,0.5)',
              opacity: g.status === 'ok' ? 0.6 : 1,
            }}>
              <span aria-hidden="true" style={{
                flexShrink: 0, width: 18, height: 18, borderRadius: '50%',
                display: 'flex', alignItems: 'center', justifyContent: 'center',
                fontSize: 10, fontWeight: 800,
                background: `${m.color}1f`, color: m.color, border: `1px solid ${m.color}44`,
              }}>{m.icon}</span>
              <div style={{ minWidth: 0, flex: 1 }}>
                <div style={{ fontSize: 12, fontWeight: 700, color: g.status === 'ok' ? '#94a3b8' : '#e2e8f0' }}>
                  {g.title}
                  {g.benign && g.status === 'blocking' && (
                    <span style={{
                      marginLeft: 8, fontSize: 9, fontWeight: 600, color: '#93c5fd',
                      textTransform: 'uppercase', letterSpacing: '0.4px',
                    }}>by design</span>
                  )}
                </div>
                {g.detail && (
                  <div style={{ fontSize: 11, color: '#cbd5e1', marginTop: 3, lineHeight: 1.55 }}>
                    {g.detail}
                  </div>
                )}
                {g.action && g.status !== 'ok' && (
                  <div style={{ fontSize: 11, color: '#fbbf24', marginTop: 4, lineHeight: 1.55 }}>
                    → {g.action}
                  </div>
                )}
                {showTech && g.technical && (
                  <div style={{
                    fontSize: 10, color: '#64748b', marginTop: 4,
                    fontFamily: 'ui-monospace, monospace', wordBreak: 'break-all',
                  }}>
                    {g.technical}
                  </div>
                )}
              </div>
            </div>
          )
        })}

        {/* Strategy refusals — the engine's own record, translated */}
        {data.recent_refusals.length > 0 && (
          <div style={{ marginTop: 14 }}>
            <div style={{
              fontSize: 10, fontWeight: 700, letterSpacing: '0.6px',
              textTransform: 'uppercase', color: '#94a3b8', marginBottom: 6,
            }}>
              Signals your strategies turned down
            </div>
            {data.recent_refusals.map((r, i) => (
              <div key={i} style={{
                display: 'flex', gap: 8, padding: '5px 0', fontSize: 11,
                borderBottom: '1px solid rgba(30,41,59,0.35)',
              }}>
                <span style={{ color: '#7dd3fc', fontWeight: 600, flexShrink: 0, minWidth: 108 }}>
                  {r.strategy || r.scanner || '—'}
                </span>
                <span style={{ color: '#cbd5e1', flex: 1, lineHeight: 1.5 }}>
                  {r.why}
                  {showTech && r.technical && (
                    <span style={{ color: '#64748b', fontFamily: 'ui-monospace, monospace', marginLeft: 6 }}>
                      {r.technical}
                    </span>
                  )}
                </span>
                <span style={{ color: '#475569', flexShrink: 0, fontFamily: 'ui-monospace, monospace', fontSize: 10 }}>
                  {(r.when || '').slice(11, 19)}
                </span>
              </div>
            ))}
            <div style={{ fontSize: 10, color: '#64748b', marginTop: 6, lineHeight: 1.5 }}>
              These are not errors. Each strategy has its own rules and refuses
              signals that do not meet them.
            </div>
          </div>
        )}

        {/* Controls */}
        <div style={{ display: 'flex', gap: 8, marginTop: 12, flexWrap: 'wrap' }}>
          <button
            type="button" onClick={() => setShowAll(s => !s)}
            style={{
              padding: '5px 11px', borderRadius: 6, fontSize: 10, fontWeight: 700,
              background: 'transparent', color: '#94a3b8',
              border: '1px solid #1e293b', cursor: 'pointer',
            }}
          >
            {showAll ? 'Show only what matters' : `Show all ${data.gates.length} checks`}
          </button>
          <button
            type="button" onClick={() => setShowTech(s => !s)}
            style={{
              padding: '5px 11px', borderRadius: 6, fontSize: 10, fontWeight: 700,
              background: 'transparent', color: '#64748b',
              border: '1px solid #1e293b', cursor: 'pointer',
            }}
            title="Include the technical detail to paste to support"
          >
            {showTech ? 'Hide technical detail' : 'Technical detail (for support)'}
          </button>
        </div>
      </div>
    </section>
  )
}

export default WhyNotTrading
