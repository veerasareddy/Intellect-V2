/**
 * RAPID_SCALPER DirectionEngine — Elite Gate Configuration
 *
 * Lets you toggle data-mined precision gates for the RAPID_SCALPER scanner
 * directly from the Config UI. Changes take effect within 5 seconds
 * (scanner reads DB with 5s TTL — no restart required).
 *
 * Gate precision tiers (mined May 2026, 2-yr ES bars, 3-fold WF):
 *   Baseline (no gates):         CALL 70% / PUT 75%    — max volume
 *   VIX≥15 only:                 CALL 74% / PUT 78%
 *   VIX≥15 + RTH:                CALL 76% / PUT 81%    ← balanced
 *   VIX≥18 + RTH:                CALL 82% / PUT 85%
 *   VIX≥18 + Morning:            CALL 87% / PUT 89%
 *   All-frames strong + 2m≥6:   CALL 87% / PUT 87%    ← elite (may block all signals)
 */

import { useCallback, useEffect, useRef, useState } from 'react'
import { useRapidScalperGates, useSaveRapidScalperGates } from '../../../hooks/useConfig'
import type { RapidScalperGates } from '../../../services/api'
import type { ConfigSectionProps } from './types'
import {
  ConfigPanelCard,
  ConfigToggleRow,
  ConfigInputRow,
  ConfigRangeRow,
  LegacySaveArea,
  asBoolean,
  asNumber,
} from './shared'

// ── Preset profiles derived from data mining ─────────────────────
interface GatePreset {
  id: string
  label: string
  emoji: string
  desc: string
  wr: string
  gates: Partial<RapidScalperGates>
}

const PRESETS: GatePreset[] = [
  {
    id: 'baseline',
    label: 'Baseline',
    emoji: '📊',
    desc: 'All gates off — maximum signal volume',
    wr: 'CALL 70% / PUT 75%',
    gates: {
      gate_vix_min: 0,
      gate_rth_only: false,
      gate_morning_only: false,
      gate_require_3m_strong: false,
      gate_require_5m_strong: false,
      gate_require_all_frames_strong: false,
      gate_2m_strong_threshold: 0,
    },
  },
  {
    id: 'balanced',
    label: 'Balanced (Recommended)',
    emoji: '⚖️',
    desc: 'VIX≥15 + RTH — proven from May 19 live paper trades',
    wr: 'CALL 76% / PUT 81%',
    gates: {
      gate_vix_min: 15,
      gate_rth_only: true,
      gate_morning_only: false,
      gate_require_3m_strong: false,
      gate_require_5m_strong: false,
      gate_require_all_frames_strong: false,
      gate_2m_strong_threshold: 0,
    },
  },
  {
    id: 'morning_sniper',
    label: 'Morning Sniper',
    emoji: '🌅',
    desc: 'VIX≥18 + Morning only — highest precision, fewest trades',
    wr: 'CALL 87% / PUT 89%',
    gates: {
      gate_vix_min: 18,
      gate_rth_only: false,
      gate_morning_only: true,
      gate_require_3m_strong: false,
      gate_require_5m_strong: false,
      gate_require_all_frames_strong: false,
      gate_2m_strong_threshold: 0,
    },
  },
  {
    id: 'elite',
    label: 'Elite',
    emoji: '💎',
    desc: 'All-frames strong + 2m≥6 — data-mined elite grade, may block all signals in choppy market',
    wr: 'CALL 87% / PUT 87%',
    gates: {
      gate_vix_min: 15,
      gate_rth_only: false,
      gate_morning_only: false,
      gate_require_3m_strong: false,
      gate_require_5m_strong: false,
      gate_require_all_frames_strong: true,
      gate_2m_strong_threshold: 6,
    },
  },
]

function detectPreset(gates: RapidScalperGates): string | null {
  for (const p of PRESETS) {
    if (
      (p.gates.gate_vix_min === undefined || p.gates.gate_vix_min === gates.gate_vix_min) &&
      (p.gates.gate_rth_only === undefined || p.gates.gate_rth_only === gates.gate_rth_only) &&
      (p.gates.gate_morning_only === undefined || p.gates.gate_morning_only === gates.gate_morning_only) &&
      (p.gates.gate_require_3m_strong === undefined || p.gates.gate_require_3m_strong === gates.gate_require_3m_strong) &&
      (p.gates.gate_require_5m_strong === undefined || p.gates.gate_require_5m_strong === gates.gate_require_5m_strong) &&
      (p.gates.gate_require_all_frames_strong === undefined || p.gates.gate_require_all_frames_strong === gates.gate_require_all_frames_strong) &&
      (p.gates.gate_2m_strong_threshold === undefined || p.gates.gate_2m_strong_threshold === gates.gate_2m_strong_threshold)
    ) {
      return p.id
    }
  }
  return null
}

// ── Effective precision label ─────────────────────────────────────
function getEffectiveWR(gates: RapidScalperGates): { wr: string; tier: 'low' | 'mid' | 'high' | 'elite' } {
  if (gates.gate_require_all_frames_strong || gates.gate_2m_strong_threshold >= 6) {
    return { wr: 'CALL ~87% / PUT ~87%', tier: 'elite' }
  }
  if (gates.gate_morning_only && gates.gate_vix_min >= 18) {
    return { wr: 'CALL ~87% / PUT ~89%', tier: 'elite' }
  }
  if (gates.gate_vix_min >= 18 && gates.gate_rth_only) {
    return { wr: 'CALL ~82% / PUT ~85%', tier: 'high' }
  }
  if (gates.gate_vix_min >= 15 && gates.gate_rth_only) {
    return { wr: 'CALL ~76% / PUT ~81%', tier: 'high' }
  }
  if (gates.gate_vix_min >= 15) {
    return { wr: 'CALL ~74% / PUT ~78%', tier: 'mid' }
  }
  return { wr: 'CALL ~70% / PUT ~75%', tier: 'low' }
}

const TIER_COLOR: Record<string, string> = {
  low: '#f59e0b',
  mid: '#22c55e',
  high: '#3b82f6',
  elite: '#a855f7',
}

// ═══════════════════════════════════════════════════════════════════
// COMPONENT
// ═══════════════════════════════════════════════════════════════════

export function RapidScalperSection({ onConfigChanged, showToast, registerSave }: ConfigSectionProps) {
  const { data, isLoading, error } = useRapidScalperGates()
  const saveMutation = useSaveRapidScalperGates()
  const [draft, setDraft] = useState<Partial<RapidScalperGates>>({})

  const serverGates = (data?.data ?? null) as RapidScalperGates | null
  const isDirty = Object.keys(draft).length > 0

  // Merge server + draft
  const gates: RapidScalperGates = {
    gate_vix_min: asNumber(draft.gate_vix_min ?? serverGates?.gate_vix_min, 0),
    gate_rth_only: asBoolean(draft.gate_rth_only ?? serverGates?.gate_rth_only, false),
    gate_morning_only: asBoolean(draft.gate_morning_only ?? serverGates?.gate_morning_only, false),
    gate_require_3m_strong: asBoolean(draft.gate_require_3m_strong ?? serverGates?.gate_require_3m_strong, false),
    gate_require_5m_strong: asBoolean(draft.gate_require_5m_strong ?? serverGates?.gate_require_5m_strong, false),
    gate_require_all_frames_strong: asBoolean(draft.gate_require_all_frames_strong ?? serverGates?.gate_require_all_frames_strong, false),
    gate_2m_strong_threshold: asNumber(draft.gate_2m_strong_threshold ?? serverGates?.gate_2m_strong_threshold, 0),
  }

  const update = <K extends keyof RapidScalperGates>(key: K, value: RapidScalperGates[K]) => {
    setDraft(prev => ({ ...prev, [key]: value }))
  }

  const applyPreset = (preset: GatePreset) => {
    setDraft(prev => ({ ...prev, ...preset.gates }))
  }

  const save = useCallback(async () => {
    try {
      await saveMutation.mutateAsync(gates)
      setDraft({})
      onConfigChanged()
      showToast('ok', 'RAPID_SCALPER gates saved — active within 5 seconds')
    } catch (e: unknown) {
      showToast('err', (e as Error).message || 'Save failed')
    }
  }, [gates, saveMutation, onConfigChanged, showToast])

  const saveRef = useRef(save)
  useEffect(() => { saveRef.current = save }, [save])
  useEffect(() => {
    if (!registerSave) return
    registerSave('rapid_scalper', isDirty ? () => saveRef.current() : null)
    return () => { registerSave('rapid_scalper', null) }
  }, [isDirty, registerSave])

  if (isLoading) return <div className="scanner-loading">Loading RAPID_SCALPER gates…</div>
  if (error) return <div className="scanner-loading">Failed to load gates: {(error as Error).message}</div>

  const activePreset = detectPreset(gates)
  const { wr, tier } = getEffectiveWR(gates)

  return (
    <div className="config-section-stack">

      {/* ── Status Banner ─────────────────────────────────────── */}
      <div style={{
        background: '#0f172a',
        border: `1px solid ${TIER_COLOR[tier]}40`,
        borderRadius: 8,
        padding: '12px 16px',
        display: 'flex',
        alignItems: 'center',
        gap: 12,
      }}>
        <div style={{
          width: 10, height: 10, borderRadius: '50%',
          background: TIER_COLOR[tier], flexShrink: 0,
        }} />
        <div style={{ flex: 1 }}>
          <div style={{ fontSize: 13, color: '#e2e8f0', fontWeight: 500 }}>
            Effective Win Rate Estimate
          </div>
          <div style={{ fontSize: 12, color: '#94a3b8', marginTop: 2 }}>
            {wr} — based on 2-year ES bar mining (May 2026)
          </div>
        </div>
        <div style={{
          fontSize: 11, fontWeight: 600, color: TIER_COLOR[tier],
          background: `${TIER_COLOR[tier]}18`, borderRadius: 4,
          padding: '3px 10px', textTransform: 'uppercase', letterSpacing: '0.05em',
        }}>
          {tier}
        </div>
      </div>

      {/* ── Presets ───────────────────────────────────────────── */}
      <ConfigPanelCard
        title="Presets"
        subtitle="One-click profiles based on data-mined precision tiers. Apply then save."
        accent="gold"
      >
        <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fill, minmax(220px, 1fr))', gap: 10 }}>
          {PRESETS.map(preset => {
            const isActive = activePreset === preset.id && !isDirty
            return (
              <button
                key={preset.id}
                onClick={() => applyPreset(preset)}
                style={{
                  background: isActive ? '#1e293b' : '#0f172a',
                  border: `1px solid ${isActive ? '#c9a84c' : '#334155'}`,
                  borderRadius: 8,
                  padding: '12px 14px',
                  cursor: 'pointer',
                  textAlign: 'left',
                  transition: 'border-color 0.15s',
                }}
              >
                <div style={{ fontSize: 14, color: isActive ? '#c9a84c' : '#e2e8f0', marginBottom: 4 }}>
                  {preset.emoji} {preset.label}
                  {isActive && <span style={{ fontSize: 10, color: '#c9a84c', marginLeft: 6 }}>ACTIVE</span>}
                </div>
                <div style={{ fontSize: 11, color: '#64748b', marginBottom: 4, lineHeight: 1.4 }}>
                  {preset.desc}
                </div>
                <div style={{ fontSize: 11, color: '#22c55e', fontFamily: 'monospace' }}>
                  {preset.wr}
                </div>
              </button>
            )
          })}
        </div>
      </ConfigPanelCard>

      {/* ── VIX Gate ──────────────────────────────────────────── */}
      <ConfigPanelCard
        title="VIX Minimum Gate"
        subtitle="Blocks RAPID_SCALPER when VIX is below this floor. Higher VIX = more directional momentum."
        accent="amber"
      >
        <ConfigRangeRow
          label="VIX Minimum"
          help="0 = disabled. 15 = balanced (+4-6pp WR). 18 = high precision (+10-15pp WR)."
          min={0}
          max={30}
          step={1}
          value={gates.gate_vix_min}
          onChange={v => update('gate_vix_min', v)}
          display={gates.gate_vix_min === 0 ? 'OFF' : `VIX ≥ ${gates.gate_vix_min}`}
        />
      </ConfigPanelCard>

      {/* ── Session Gates ─────────────────────────────────────── */}
      <ConfigPanelCard
        title="Session Gates"
        subtitle="Restrict to specific trading windows. Morning-only gives the highest mined precision."
        accent="blue"
      >
        <ConfigToggleRow
          label="RTH Only (09:30–16:00 ET)"
          help="Block signals outside regular trading hours. Adds ~+4pp WR vs after-hours noise."
          checked={gates.gate_rth_only}
          onChange={v => update('gate_rth_only', v)}
        />
        <ConfigToggleRow
          label="Morning Only (09:30–11:00 ET)"
          help="Best 2-hour window — highest premium + strongest directional moves. Overrides RTH gate."
          checked={gates.gate_morning_only}
          onChange={v => update('gate_morning_only', v)}
          disabled={gates.gate_rth_only && !gates.gate_morning_only}
        />
      </ConfigPanelCard>

      {/* ── Frame Strength Gates ──────────────────────────────── */}
      <ConfigPanelCard
        title="Frame Strength Gates"
        subtitle="Require multi-timeframe alignment before firing. More gates = higher precision, fewer signals."
        accent="purple"
      >
        <ConfigToggleRow
          label="3m Frame Strong"
          help="Require 3-minute net magnitude ≥ 3 in the trade direction."
          checked={gates.gate_require_3m_strong}
          onChange={v => update('gate_require_3m_strong', v)}
        />
        <ConfigToggleRow
          label="5m Frame Strong"
          help="Require 5-minute net magnitude ≥ 3 in the trade direction."
          checked={gates.gate_require_5m_strong}
          onChange={v => update('gate_require_5m_strong', v)}
        />
        <ConfigToggleRow
          label="All Frames Strong (Elite)"
          help="Require ALL 4 frames (1m, 2m, 3m, 5m) net ≥ 4. 86.9% WR in backtest — but may block every signal in choppy market."
          checked={gates.gate_require_all_frames_strong}
          onChange={v => update('gate_require_all_frames_strong', v)}
        />
        <ConfigRangeRow
          label="2m Net Threshold"
          help="Require 2m net score to exceed this value (0 = disabled). 6 = elite, aligns with all-frames gate."
          min={0}
          max={12}
          step={1}
          value={gates.gate_2m_strong_threshold}
          onChange={v => update('gate_2m_strong_threshold', v)}
          display={gates.gate_2m_strong_threshold === 0 ? 'OFF' : `≥ ${gates.gate_2m_strong_threshold}`}
        />
      </ConfigPanelCard>

      {/* ── Warning for Elite Mode ────────────────────────────── */}
      {(gates.gate_require_all_frames_strong || gates.gate_2m_strong_threshold >= 6) && (
        <div style={{
          background: '#2d1b00',
          border: '1px solid #f59e0b60',
          borderRadius: 8,
          padding: '12px 16px',
          fontSize: 12,
          color: '#fcd34d',
          lineHeight: 1.6,
        }}>
          ⚠️ <strong>Elite gate is active.</strong> This requires all 4 timeframes to align simultaneously.
          In a choppy or sideways market it will block every signal and produce 0 trades/day.
          Monitor the main.log for <code style={{ background: '#1a1a00', padding: '1px 4px', borderRadius: 3 }}>frame_strength_gate_failed</code> to confirm signals are getting through.
        </div>
      )}

      <LegacySaveArea
        isDirty={isDirty}
        onSave={save}
        pending={saveMutation.isPending}
        saveLabel="Save Gates (live in 5s)"
      />
    </div>
  )
}
