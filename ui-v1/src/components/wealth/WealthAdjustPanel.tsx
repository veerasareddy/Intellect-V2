/**
 * WealthAdjustPanel — slide-over panel for Reset and Position Adjustment.
 *
 * Triggered by a ⚙ icon in the WealthPage header. Opens from the right.
 * Zero noise on the main page — completely hidden until the user needs it.
 *
 * Two operations, both on the model the page is showing:
 *  1. RESET — move the ladder back to W1 trade_start. Recorded as a RESET row
 *     in the wealth ledger; trade history and the ledger are kept.
 *  2. ADJUST — jump to any Stage (S1–S25) and milestone (trade_start/T1/T2/T3),
 *     recorded as a MANUAL_ADJUST ledger row.
 *
 * Writes land on the engine's runtime environment (the backend's single
 * write-env authority). When the page views the other environment's ladder,
 * both operations are refused here with a named reason.
 */

import { useState } from 'react'
import {
  buildResetPreview,
  submitWealthOp,
  targetedSnapshot,
  wealthWriteBlockedReason,
  type ResetPreview,
} from './wealthTargeting'

// ─── types ────────────────────────────────────────────────────────────────────

export interface WealthAdjustPanelProps {
  /** Whether the panel is visible */
  open: boolean
  /** Called to close the panel */
  onClose: () => void
  /** Engine runtime environment — where Reset/Adjust write */
  environment: string
  /** Environment whose ladder the page is showing */
  viewedEnvironment: string
  /** Model the page is showing — the panel always targets it */
  currentModel: string
  /** Model the snapshot behind currentCapital/rows belongs to */
  snapshotModel: string
  /** Configured models (from /api/wealth/models) */
  availableModels: string[]
  /** Select a model on the page (the page owns the selection) */
  onSelectModel: (model: string) => void
  /** Current (unfloored) capital of the targeted ladder, for the Reset preview */
  currentCapital: number | null
  /** Plan rows for stage/milestone display */
  rows: Array<{ week: number; trade_start: number; t1: number; t2: number; t3: number; phase?: string | null }>
  /** Called after a successful write so the parent re-fetches */
  onSuccess: () => void
}

type Op = 'reset' | 'adjust'
type MilestoneKey = 'trade_start' | 't1' | 't2' | 't3'

const MILESTONES: Array<{ key: MilestoneKey; label: string; color: string }> = [
  { key: 'trade_start', label: 'Start',  color: '#64748b' },
  { key: 't1',          label: 'T1',     color: '#22c55e' },
  { key: 't2',          label: 'T2',     color: '#3b82f6' },
  { key: 't3',          label: 'T3',     color: '#a78bfa' },
]

function fc(v: number) {
  const r = Math.round(v)
  return `${r < 0 ? '−' : ''}$${Math.abs(r).toLocaleString('en-US')}`
}

function fcSigned(v: number) {
  return `${Math.round(v) >= 0 ? '+' : ''}${fc(v)}`
}

// ─── Reset preview ────────────────────────────────────────────────────────────

/** What a Reset writes, stated before the operator confirms it. */
export function ResetPreviewCard({
  model,
  envLabel,
  preview,
}: {
  model: string
  envLabel: string
  preview: ResetPreview | null
}) {
  return (
    <div style={{
      background: '#1a0000', border: '1px solid #ef444433',
      borderRadius: 8, padding: '12px 14px',
    }}>
      <div style={{ color: '#ef4444', fontWeight: 800, fontSize: 10, marginBottom: 6 }}>
        ↺ Reset {model} on {envLabel} to Week 1
      </div>
      <div style={{ color: '#94a3b8', fontSize: 10, lineHeight: 1.5 }}>
        {preview
          ? `Capital ${fc(preview.from)} → ${fc(preview.to)} (Δ ${fcSigned(preview.delta)}), recorded as a RESET row in the wealth ledger. `
          : 'Capital → Week 1 trade_start, recorded as a RESET row in the wealth ledger. '}
        Trade history and the ledger are kept; only the ladder position restarts.
      </div>
    </div>
  )
}

// ─── component ────────────────────────────────────────────────────────────────

export function WealthAdjustPanel({
  open,
  onClose,
  environment,
  viewedEnvironment,
  currentModel,
  snapshotModel,
  availableModels,
  onSelectModel,
  currentCapital: snapshotCapital,
  rows: snapshotRows,
  onSuccess,
}: WealthAdjustPanelProps) {
  const [op, setOp]         = useState<Op>('adjust')
  const [week, setWeek]     = useState<number>(1)
  const [ms, setMs]         = useState<MilestoneKey>('trade_start')
  const [busy, setBusy]     = useState(false)
  const [result, setResult] = useState<{ ok: boolean; msg: string } | null>(null)

  if (!open) return null

  const isLive    = environment?.toLowerCase().startsWith('live')
  const envLabel  = isLive ? 'LIVE' : 'PAPER'
  const envColor  = isLive ? '#ef4444' : '#22c55e'
  const envBg     = isLive ? '#1a0000' : '#001a0a'

  // The panel always targets the page's model; the page owns the selection.
  const model        = currentModel
  // Numbers come from the page snapshot; withheld while it is another model's.
  const { staleReason, currentCapital, rows } =
    targetedSnapshot(snapshotModel, model, snapshotCapital, snapshotRows)

  const selectedRow = rows.find(r => r.week === week)
  const milestoneVal = selectedRow
    ? (ms === 'trade_start' ? selectedRow.trade_start
      : ms === 't1'         ? selectedRow.t1
      : ms === 't2'         ? selectedRow.t2
      :                       selectedRow.t3)
    : null

  const modelChoices = availableModels.length ? availableModels : [currentModel]
  // Writes land on the runtime env; refuse when the page shows the other ladder.
  const blocked      = wealthWriteBlockedReason(viewedEnvironment, environment) || staleReason
  const resetPreview = buildResetPreview(currentCapital, rows)

  // ── confirm labels ──────────────────────────────────────────────────────────
  const confirmReset = `Reset ${model} on ${envLabel} → W1, trade_start capital`
  const confirmAdj   = selectedRow
    ? `Jump ${model} on ${envLabel} → S${week} ${ms === 'trade_start' ? 'Start' : ms.toUpperCase()} (${milestoneVal != null ? fc(milestoneVal) : '?'})`
    : `Select a valid stage`

  const confirmLabel = op === 'reset' ? confirmReset : confirmAdj
  const canSubmit    = !blocked && (op === 'reset'
    ? !!model
    : !!model && week >= 1 && !!selectedRow)

  async function handleSubmit() {
    if (!canSubmit || busy) return
    setBusy(true)
    setResult(null)
    try {
      const res = op === 'reset'
        ? await submitWealthOp({ op: 'reset', model })
        : await submitWealthOp({ op: 'adjust', model, week, milestone: ms })
      const where = res.env ? ` · ${res.env.toUpperCase()}` : ''
      if (res.ok && 'reset_to' in res && res.reset_to) {
        const r = res.reset_to
        setResult({ ok: true, msg: `✓ ${model}${where} reset to W1 · ${fc(r.capital)} · ${r.phase}` })
        onSuccess()
      } else if (res.ok && 'adjusted_to' in res && res.adjusted_to) {
        const a = res.adjusted_to
        setResult({ ok: true, msg: `✓ ${model}${where} jumped to S${a.week} ${a.milestone === 'trade_start' ? 'Start' : a.milestone.toUpperCase()} · ${fc(a.capital)} · ${a.phase}` })
        onSuccess()
      } else {
        setResult({ ok: false, msg: `✗ ${res.error || (op === 'reset' ? 'Reset failed' : 'Adjust failed')}` })
      }
    } catch (e: unknown) {
      setResult({ ok: false, msg: `✗ ${e instanceof Error ? e.message : String(e)}` })
    } finally {
      setBusy(false)
    }
  }

  // ── styles ─────────────────────────────────────────────────────────────────
  const font = "'SF Mono','Fira Code','Consolas',monospace"

  return (
    <>
      {/* Backdrop */}
      <div
        onClick={onClose}
        style={{
          position: 'fixed', inset: 0, zIndex: 998,
          background: 'rgba(0,0,0,0.55)', backdropFilter: 'blur(3px)',
        }}
      />

      {/* Panel */}
      <div
        data-export-ignore="true"
        style={{
          position: 'fixed', top: 0, right: 0, bottom: 0,
          width: 340, zIndex: 999,
          background: 'linear-gradient(180deg, #0c111f 0%, #08101e 100%)',
          borderLeft: '1px solid #1e293b',
          boxShadow: '-12px 0 48px rgba(0,0,0,0.6)',
          display: 'flex', flexDirection: 'column',
          fontFamily: font, fontSize: 12,
          color: '#e2e8f0',
        }}
      >
        {/* Header */}
        <div style={{
          display: 'flex', alignItems: 'center', gap: 8,
          padding: '14px 16px 12px',
          borderBottom: '1px solid #1e293b',
          flexShrink: 0,
        }}>
          <span style={{ fontSize: 14 }}>⚙</span>
          <span style={{ fontWeight: 800, fontSize: 11, letterSpacing: '1.5px', textTransform: 'uppercase', color: '#c9a84c' }}>
            Wealth Controls
          </span>
          <span style={{
            marginLeft: 4,
            background: envBg, border: `1px solid ${envColor}44`,
            borderRadius: 4, padding: '1px 7px',
            fontSize: 8, fontWeight: 800, color: envColor, letterSpacing: '1px',
          }}>
            {envLabel}
          </span>
          <div style={{ flex: 1 }} />
          <button
            type="button"
            onClick={onClose}
            style={{
              background: 'none', border: 'none', cursor: 'pointer',
              color: '#475569', fontSize: 16, lineHeight: 1, padding: 4,
            }}
            title="Close"
          >×</button>
        </div>

        {/* Scrollable body */}
        <div style={{ flex: 1, overflowY: 'auto', padding: '14px 16px', display: 'flex', flexDirection: 'column', gap: 16 }}>

          {/* Operation toggle */}
          <div style={{ display: 'flex', background: '#0b1120', border: '1px solid #1e293b', borderRadius: 8, padding: 3, gap: 3 }}>
            {(['adjust', 'reset'] as Op[]).map(o => (
              <button
                key={o}
                type="button"
                onClick={() => { setOp(o); setResult(null) }}
                style={{
                  flex: 1, padding: '6px 0',
                  background: op === o ? (o === 'reset' ? '#2a0a0a' : '#0a1a2a') : 'transparent',
                  border: `1px solid ${op === o ? (o === 'reset' ? '#ef444466' : '#c9a84c66') : 'transparent'}`,
                  borderRadius: 6,
                  color: op === o ? (o === 'reset' ? '#ef4444' : '#c9a84c') : '#475569',
                  fontSize: 10, fontWeight: 800, fontFamily: font,
                  cursor: 'pointer', letterSpacing: '0.8px',
                  textTransform: 'uppercase',
                  transition: 'all 0.15s',
                }}
              >
                {o === 'reset' ? '↺  Reset' : '⇢  Adjust'}
              </button>
            ))}
          </div>

          {/* Model selector */}
          <div>
            <div style={{ fontSize: 8, color: '#64748b', fontWeight: 700, letterSpacing: '1px', textTransform: 'uppercase', marginBottom: 6 }}>
              Model
            </div>
            <div style={{ display: 'flex', gap: 5 }}>
              {modelChoices.map(m => (
                <button
                  key={m}
                  type="button"
                  onClick={() => { onSelectModel(m); setResult(null) }}
                  style={{
                    flex: 1, padding: '6px 0',
                    background: model === m ? '#1a1500' : '#0b1120',
                    border: `1px solid ${model === m ? '#c9a84c66' : '#1e293b'}`,
                    borderRadius: 6,
                    color: model === m ? '#c9a84c' : '#475569',
                    fontSize: 9, fontWeight: 800, fontFamily: font,
                    cursor: 'pointer',
                    transition: 'all 0.15s',
                  }}
                >
                  {m}
                </button>
              ))}
            </div>
          </div>

          {/* ── ADJUST mode: Stage + Milestone selectors ── */}
          {op === 'adjust' && (
            <>
              {/* Stage selector */}
              <div>
                <div style={{ fontSize: 8, color: '#64748b', fontWeight: 700, letterSpacing: '1px', textTransform: 'uppercase', marginBottom: 6 }}>
                  Stage (S1–S{rows.length || 25})
                </div>
                {/* Scrollable stage grid */}
                <div style={{
                  display: 'grid', gridTemplateColumns: 'repeat(5, 1fr)', gap: 3,
                  maxHeight: 160, overflowY: 'auto',
                  scrollbarWidth: 'thin', scrollbarColor: '#1e293b #0b1120',
                }}>
                  {(rows.length > 0 ? rows : Array.from({ length: 25 }, (_, i) => ({ week: i + 1 }))).map(r => {
                    const w = r.week
                    const ph = (r as { phase?: string | null }).phase || ''
                    const phColor = ph.startsWith('Foundation') ? '#60a5fa'
                      : ph.startsWith('Build') ? '#34d399'
                      : ph.startsWith('Scale') ? '#f472b6'
                      : ph.startsWith('Protect') ? '#f59e0b'
                      : '#a78bfa'
                    return (
                      <button
                        key={w}
                        type="button"
                        onClick={() => setWeek(w)}
                        title={ph || undefined}
                        style={{
                          padding: '5px 2px',
                          background: week === w ? `${phColor}22` : '#0b1120',
                          border: `1px solid ${week === w ? phColor : '#1e293b'}`,
                          borderRadius: 5,
                          color: week === w ? phColor : '#475569',
                          fontSize: 9, fontWeight: week === w ? 800 : 500,
                          fontFamily: font, cursor: 'pointer',
                          transition: 'all 0.1s',
                        }}
                      >
                        S{w}
                      </button>
                    )
                  })}
                </div>
              </div>

              {/* Milestone selector */}
              <div>
                <div style={{ fontSize: 8, color: '#64748b', fontWeight: 700, letterSpacing: '1px', textTransform: 'uppercase', marginBottom: 6 }}>
                  Milestone
                </div>
                <div style={{ display: 'grid', gridTemplateColumns: 'repeat(4, 1fr)', gap: 5 }}>
                  {MILESTONES.map(m => {
                    const val = selectedRow
                      ? (m.key === 'trade_start' ? selectedRow.trade_start
                        : m.key === 't1'         ? selectedRow.t1
                        : m.key === 't2'         ? selectedRow.t2
                        :                          selectedRow.t3)
                      : null
                    return (
                      <button
                        key={m.key}
                        type="button"
                        onClick={() => setMs(m.key)}
                        style={{
                          padding: '7px 4px',
                          background: ms === m.key ? `${m.color}18` : '#0b1120',
                          border: `1px solid ${ms === m.key ? `${m.color}88` : '#1e293b'}`,
                          borderRadius: 6,
                          color: ms === m.key ? m.color : '#475569',
                          fontSize: 9, fontWeight: 700, fontFamily: font,
                          cursor: 'pointer', textAlign: 'center',
                          transition: 'all 0.15s',
                        }}
                      >
                        <div style={{ fontSize: 10, fontWeight: 800 }}>{m.label}</div>
                        {val != null && (
                          <div style={{ fontSize: 8, opacity: 0.7, marginTop: 2 }}>
                            {fc(val)}
                          </div>
                        )}
                      </button>
                    )
                  })}
                </div>
              </div>

              {/* Preview card */}
              {selectedRow && (
                <div style={{
                  background: '#0b1120', border: '1px solid #1e293b',
                  borderRadius: 8, padding: '10px 12px',
                }}>
                  <div style={{ fontSize: 8, color: '#475569', textTransform: 'uppercase', letterSpacing: '0.8px', marginBottom: 6 }}>
                    Preview
                  </div>
                  <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 5 }}>
                    {[
                      { label: 'Stage',     value: `S${selectedRow.week}`, color: '#c9a84c' },
                      { label: 'Milestone', value: ms === 'trade_start' ? 'Start' : ms.toUpperCase(), color: '#22d3ee' },
                      { label: 'Capital',   value: milestoneVal != null ? fc(milestoneVal) : '—', color: '#4ade80' },
                      { label: 'Phase',     value: selectedRow.phase?.split(' ')[0] || '—', color: '#a78bfa' },
                    ].map(item => (
                      <div key={item.label} style={{ background: '#0a0f1a', border: '1px solid #1e293b', borderRadius: 5, padding: '6px 8px' }}>
                        <div style={{ color: item.color, fontSize: 12, fontWeight: 800, fontFamily: font }}>{item.value}</div>
                        <div style={{ color: '#334155', fontSize: 7, textTransform: 'uppercase', letterSpacing: '0.5px', marginTop: 2 }}>{item.label}</div>
                      </div>
                    ))}
                  </div>
                </div>
              )}
            </>
          )}

          {/* ── RESET mode: preview of the ledgered reset ── */}
          {op === 'reset' && (
            <ResetPreviewCard model={model} envLabel={envLabel} preview={resetPreview} />
          )}

          {/* Write refused (other env's ladder, or another model's snapshot) — named reason */}
          {blocked && (
            <div role="alert" style={{
              background: '#2a1a0a', border: '1px solid #f59e0b66',
              borderRadius: 6, padding: '8px 10px',
              fontSize: 10, fontWeight: 700, color: '#f59e0b', lineHeight: 1.4,
            }}>
              {blocked}
            </div>
          )}

          {/* Confirm label */}
          <div style={{
            background: '#0b1120', border: '1px solid #1e293b',
            borderRadius: 6, padding: '8px 10px',
            fontSize: 9, color: '#64748b', lineHeight: 1.4,
          }}>
            {confirmLabel}
          </div>

          {/* Result feedback */}
          {result && (
            <div style={{
              background: result.ok ? '#001a0a' : '#1a0000',
              border: `1px solid ${result.ok ? '#22c55e44' : '#ef444444'}`,
              borderRadius: 6, padding: '8px 10px',
              fontSize: 10, fontWeight: 700,
              color: result.ok ? '#4ade80' : '#ef4444',
            }}>
              {result.msg}
            </div>
          )}
        </div>

        {/* Footer — submit button */}
        <div style={{
          padding: '12px 16px',
          borderTop: '1px solid #1e293b',
          flexShrink: 0,
        }}>
          <button
            type="button"
            onClick={handleSubmit}
            disabled={!canSubmit || busy}
            style={{
              width: '100%',
              padding: '10px 0',
              background: op === 'reset'
                ? (canSubmit && !busy ? 'linear-gradient(135deg,#3a0000,#1a0000)' : '#0b1120')
                : (canSubmit && !busy ? 'linear-gradient(135deg,#1a1000,#0b1120)' : '#0b1120'),
              border: `1px solid ${op === 'reset'
                ? (canSubmit && !busy ? '#ef444466' : '#1e293b')
                : (canSubmit && !busy ? '#c9a84c66' : '#1e293b')}`,
              borderRadius: 8,
              color: op === 'reset'
                ? (canSubmit && !busy ? '#ef4444' : '#334155')
                : (canSubmit && !busy ? '#c9a84c' : '#334155'),
              fontSize: 11, fontWeight: 800, fontFamily: font,
              letterSpacing: '1px', textTransform: 'uppercase',
              cursor: canSubmit && !busy ? 'pointer' : 'not-allowed',
              transition: 'all 0.2s',
            }}
          >
            {busy
              ? '⟳  Working…'
              : op === 'reset'
              ? `↺  Confirm Reset (${envLabel})`
              : `⇢  Apply Adjustment (${envLabel})`}
          </button>
        </div>
      </div>
    </>
  )
}
