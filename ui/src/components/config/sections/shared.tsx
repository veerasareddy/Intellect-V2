/**
 * Shared utilities and components for config sections
 */

import type { ReactNode, CSSProperties } from 'react'
import type { ToastTone } from './types'

// ═══════════════════════════════════════════════════════════════════
// HELPER FUNCTIONS
// ═══════════════════════════════════════════════════════════════════

export function deepClone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value))
}

export function getByPath(source: unknown, path: string): unknown {
  return path.split('.').reduce<unknown>((current, part) => {
    if (current == null || typeof current !== 'object') return undefined
    return (current as Record<string, unknown>)[part]
  }, source)
}

export function setByPath(target: Record<string, unknown>, path: string, value: unknown) {
  const parts = path.split('.')
  let cursor: Record<string, unknown> = target

  parts.forEach((part, index) => {
    const isLeaf = index === parts.length - 1
    if (isLeaf) {
      cursor[part] = value
      return
    }

    const next = cursor[part]
    if (!next || typeof next !== 'object' || Array.isArray(next)) {
      cursor[part] = {}
    }
    cursor = cursor[part] as Record<string, unknown>
  })
}

export function mergePathDrafts<T extends Record<string, unknown>>(base: T, drafts: Record<string, unknown>): T {
  const merged = deepClone(base)
  Object.entries(drafts).forEach(([path, value]) => {
    setByPath(merged, path, value)
  })
  return merged
}

export function asBoolean(value: unknown, fallback = false): boolean {
  if (typeof value === 'boolean') return value
  if (typeof value === 'number') return value !== 0
  if (typeof value === 'string') {
    const normalized = value.trim().toLowerCase()
    if (['true', '1', 'yes', 'on'].includes(normalized)) return true
    if (['false', '0', 'no', 'off'].includes(normalized)) return false
  }
  return fallback
}

export function asNumber(value: unknown, fallback = 0): number {
  if (typeof value === 'number' && Number.isFinite(value)) return value
  if (typeof value === 'string') {
    const parsed = Number(value)
    if (Number.isFinite(parsed)) return parsed
  }
  return fallback
}

export function asString(value: unknown, fallback = ''): string {
  if (value == null) return fallback
  return String(value)
}

export function formatPercent(value: number, digits = 0): string {
  return `${(value * 100).toFixed(digits)}%`
}

export function formatCurrency(value: number): string {
  return new Intl.NumberFormat('en-US', {
    style: 'currency',
    currency: 'USD',
    maximumFractionDigits: value % 1 === 0 ? 0 : 2,
  }).format(value)
}

export function formatTimestamp(value?: string | null): string {
  if (!value) return '--'
  const date = new Date(value)
  return Number.isNaN(date.getTime()) ? value : date.toLocaleString()
}

export function formatCountdown(until: string): string {
  const diff = new Date(until).getTime() - Date.now()
  if (diff <= 0) return 'Expired'
  const mins = Math.floor(diff / 60000)
  const secs = Math.floor((diff % 60000) / 1000)
  return `${mins}m ${secs}s`
}

export function formatWindowSummary(windows: Array<{ start?: string; end?: string }>): string {
  if (!windows.length) return 'No windows'
  return windows
    .map(window => `${window.start || '--:--'} → ${window.end || '--:--'}`)
    .join(', ')
}

// ═══════════════════════════════════════════════════════════════════
// SHARED COMPONENTS
// ═══════════════════════════════════════════════════════════════════

export function LegacySaveArea({
  isDirty,
  onSave,
  disabled,
  pending,
  saveLabel = 'Save Section',
}: {
  isDirty: boolean
  onSave: () => void
  disabled?: boolean
  pending?: boolean
  saveLabel?: string
}) {
  return (
    <div className="config-save-area">
      <div className="config-save-copy">
        <span className={`config-save-mode ${isDirty ? 'dirty' : 'clean'}`}>
          {isDirty ? 'Unsaved changes' : 'Manual save only'}
        </span>
        <span className="config-save-hint">
          {isDirty ? 'Review this section and save when ready.' : 'Edits stay local until you use the save button.'}
        </span>
      </div>
      <button className="config-save-btn" onClick={onSave} disabled={!isDirty || disabled}>
        {pending ? 'Saving...' : saveLabel}
      </button>
    </div>
  )
}

export function ConfigPanelCard({
  title,
  subtitle,
  accent = 'gold',
  right,
  children,
  className = '',
}: {
  title: string
  subtitle?: string
  accent?: 'gold' | 'green' | 'blue' | 'amber' | 'red' | 'slate' | 'purple'
  right?: ReactNode
  children: ReactNode
  className?: string
}) {
  return (
    <div className={`config-panel-card accent-${accent} ${className}`.trim()}>
      <div className="config-panel-header">
        <div>
          <div className="config-panel-title">{title}</div>
          {subtitle && <div className="config-panel-subtitle">{subtitle}</div>}
        </div>
        {right ? <div className="config-panel-right">{right}</div> : null}
      </div>
      <div className="config-panel-body">{children}</div>
    </div>
  )
}

export function ConfigToggleRow({
  label,
  help,
  checked,
  onChange,
  disabled,
}: {
  label: string
  help: string
  checked: boolean
  onChange: (next: boolean) => void
  disabled?: boolean
}) {
  return (
    <div className="config-domain-row" style={disabled ? { opacity: 0.45, pointerEvents: 'none' } : undefined}>
      <div className="config-domain-copy">
        <div className="config-domain-title">{label}</div>
        <div className="config-domain-help">{help}</div>
      </div>
      <div className="config-domain-control">
        <label className="toggle">
          <input type="checkbox" checked={checked} onChange={e => onChange(e.target.checked)} />
          <span className="slider" />
        </label>
      </div>
    </div>
  )
}

export function ConfigInputRow({
  label,
  help,
  value,
  onChange,
  type = 'text',
  step,
  min,
  max,
  suffix,
  disabled,
  monospace,
  placeholder,
}: {
  label: string
  help: string
  value: string | number
  onChange: (next: string) => void
  type?: 'text' | 'number' | 'time' | 'password' | 'email'
  step?: number | string
  min?: number
  max?: number
  suffix?: ReactNode
  disabled?: boolean
  monospace?: boolean
  placeholder?: string
}) {
  return (
    <div className="config-domain-row" style={disabled ? { opacity: 0.45, pointerEvents: 'none' } : undefined}>
      <div className="config-domain-copy">
        <div className="config-domain-title">{label}</div>
        <div className="config-domain-help">{help}</div>
      </div>
      <div className="config-inline-control">
        <input
          type={type}
          className={`config-domain-input ${monospace ? 'mono' : ''}`}
          value={value}
          step={step}
          min={min}
          max={max}
          placeholder={placeholder}
          onChange={e => onChange(e.target.value)}
        />
        {suffix ? <div className="config-inline-suffix">{suffix}</div> : null}
      </div>
    </div>
  )
}

export function ConfigRangeRow({
  label,
  help,
  value,
  onChange,
  min,
  max,
  step,
  display,
  disabled,
}: {
  label: string
  help: string
  value: number
  onChange: (next: number) => void
  min: number
  max: number
  step?: number
  display: string
  disabled?: boolean
}) {
  return (
    <div className="config-domain-row" style={disabled ? { opacity: 0.45, pointerEvents: 'none' } : undefined}>
      <div className="config-domain-copy">
        <div className="config-domain-title">{label}</div>
        <div className="config-domain-help">{help}</div>
      </div>
      <div className="config-range-control">
        <input
          type="range"
          className="config-range-input"
          min={min}
          max={max}
          step={step}
          value={value}
          onChange={e => onChange(Number(e.target.value))}
        />
        <span className="config-range-value">{display}</span>
      </div>
    </div>
  )
}

export function ConfigSelectRow({
  label,
  help,
  value,
  onChange,
  options,
  disabled,
}: {
  label: string
  help: string
  value: string
  onChange: (next: string) => void
  options: Array<{ value: string; label: string }>
  disabled?: boolean
}) {
  return (
    <div className="config-domain-row" style={disabled ? { opacity: 0.45, pointerEvents: 'none' } : undefined}>
      <div className="config-domain-copy">
        <div className="config-domain-title">{label}</div>
        <div className="config-domain-help">{help}</div>
      </div>
      <div className="config-domain-control">
        <select className="config-domain-input" value={value} onChange={e => onChange(e.target.value)}>
          {options.map(option => (
            <option key={option.value} value={option.value}>
              {option.label}
            </option>
          ))}
        </select>
      </div>
    </div>
  )
}

// ═══════════════════════════════════════════════════════════════════
// STRATEGY INFO TOOLTIP — hover ℹ to see data-driven documentation
// Non-obstructing: absolutely positioned, z-index above content,
// auto-flips side when near viewport edge.
// ═══════════════════════════════════════════════════════════════════

import { useState, useRef, useEffect } from 'react'

export interface StrategyDoc {
  name: string
  tagline: string
  rank: number          // 1 = highest conviction
  wr: string            // "82-92% WR"
  ev: string            // "+2.1-3.7%/trade"
  tradeFreq: string     // "8-15 trades/day"
  dataProof: string     // "2yr ES data, 2013 signals"
  entryRules: string[]
  stopRules: string[]
  profitRules: string[]
  bestCondition: string
  worstCondition: string
  color: string         // accent color
}

// ── Data-driven strategy documentation ────────────────────────────
export const STRATEGY_DOCS: Record<string, StrategyDoc> = {

  // ── Rapid Scalper Lane (HTF Scalper rebuild — Issue #14) ───────
  'rapid_scalper': {
    name: '⚡ HTF Scalper',
    tagline: 'Wealth-ladder pusher · RTH-only · VIX≥18 · EOD<15:00 ET · Rapid Shield · 79-97% WR.',
    rank: 1,
    wr: '79–97% (regime-dependent)',
    ev: '+5–8% / trade (15% target after frictions)',
    tradeFreq: '~5-13 days/month (VIX≥18 dependent)',
    dataProof: 'Live sim 6mo · Issue #14 data-mined VIX/time gates · Issue #9-11 protections wired',
    entryRules: [
      'Scanner: RAPID_SCALPER_CALL/PUT (DirectionEngine multi-timeframe confluence)',
      '⛔ VIX min entry: 18.0 (lane gate — VIX <18 = 28% WR disaster zone)',
      '⛔ EOD cutoff: 15:00 ET (last hour: 23% WR / -$200K disaster historically)',
      '⛔ RTH only — extended_hours_trading_enabled=false',
      'Both directions enabled: scanner_patterns_call + scanner_patterns_put',
      '✅ Veera Rule NQ 5>12 EMA(10m) for CALL, NQ 5<12 EMA for PUT',
      'Issues #9 (VIX), #10 (whipsaw), #11 (daily bias) all wired into rapid_test fast path',
      'Cooldown: 60s after WIN, 300s after LOSS',
    ],
    stopRules: [
      '⚡ Rapid Shield (Scalper Shield was retired 2026-10-31)',
      'Hard stop: -50% premium (catastrophic backstop only)',
      'Max hold: 10 min → market sell',
      'soft_stop disabled — relies on max_hold + hard_stop',
    ],
    profitRules: [
      'Target: 15% option profit (operator spec: 8-15% range)',
      'Δ0.35 strike, BID entry, 30s order timeout',
      'Wealth model: WM235K — independent slot from snipers (rapid_test_max_positions=1)',
    ],
    bestCondition: 'VIX ≥ 22 + RTH 11:00-15:00 ET + DirectionEngine net score ≥6 (sweet spot of 97% WR)',
    worstCondition: 'VIX < 18 (gate blocks), 15:00-16:00 ET (gate blocks), calm regime months',
    color: '#22d3ee',
  },

  // ── ES Direction 24HR (DISABLED — historical reference only) ─
  'es_direction_24hr': {
    name: '📡 ES Direction 24HR (DISABLED)',
    tagline: 'Currently disabled. The DirectionEngine logic now powers the HTF Scalper lane (rapid_scalper).',
    rank: 99,
    wr: 'n/a (disabled)',
    ev: 'n/a',
    tradeFreq: 'disabled',
    dataProof: 'Historical reference',
    entryRules: ['Strategy is disabled. See HTF Scalper for active DirectionEngine config.'],
    stopRules: ['n/a'],
    profitRules: ['n/a'],
    bestCondition: 'n/a',
    worstCondition: 'n/a',
    color: '#475569',
  },

  // ── ES 5pt Sniper ──────────────────────────────────────────────
  'es_5pt_sniper_call': {
    name: '🎯 ES 5PT Sniper CALL',
    tagline: 'Bullish 5pt sniper with MACD + VIX 21<200 + Overextension Guard filters. 92-96% WR after Issues #1+#12.',
    rank: 3,
    wr: '92-96% (post Issue #1+#12 elite-grade)',
    ev: '+15-20% per win',
    tradeFreq: '2-5 trades/day',
    dataProof: 'Live sim 6mo (Jan-Jun 2025) · Issues #1, #10, #12 applied',
    entryRules: [
      'Scanner: ES_5PT_MOVE_CALL (multi-timeframe ES 5pt bullish move)',
      '✅ Veera Rule MACD Fast/Slow (10m) — bullish histogram',
      '✅ Veera Rule VIX 21<200 EMA (5m) — fear declining trend',
      '✅ Veera Rule 🛡️ Overextension Guard — block when VIX<22 + ES 5-bar range >1.7×ATR (Issue #12)',
      'Issue #10 intraday whipsaw: blocked rest-of-day after first loss on this scanner+direction',
      'Cooldown re-armed at trade CLOSE (Issue #8): 5min after WIN, 10min after LOSS',
    ],
    stopRules: [
      'Rapid shield: hard stop at -50% premium (catastrophic backstop)',
      'Max hold 12 min → market sell if not at target',
      'soft_stop disabled per strategy_custom (uses hard_stop only)',
    ],
    profitRules: [
      'Target: 20% option profit (strategy_custom override)',
      'Δ0.35 strike (delta_override)',
      'Wealth model: WM235K · capital deploy via wealth ladder',
    ],
    bestCondition: 'VIX ≥ 22, daily SPX bias bearish (this strategy is a fade play — works best contradicting trend), morning session',
    worstCondition: 'VIX < 22 + recent overextension (Overextension Guard blocks)',
    color: '#c9a84c',
  },

  'es_5pt_sniper_put': {
    name: '🎯 ES 5PT Sniper PUT',
    tagline: 'Bearish 5pt sniper with Daily 4/8 EMA bias + Overextension Guard. 96% WR (best PUT performer).',
    rank: 3,
    wr: '96% (post Issue #11+#12 elite-grade)',
    ev: '+18-25% per win',
    tradeFreq: '2-5 trades/day',
    dataProof: 'Live sim 6mo · Issues #11 (daily bias) + #12 (overextension) applied',
    entryRules: [
      'Scanner: ES_5PT_MOVE_PUT',
      '✅ Veera Rule SPX Daily 4 vs 8 EMA Bias — must be aligned (PUT needs bias=bearish)',
      '✅ Veera Rule 🛡️ Overextension Guard — block when VIX<22 + range >1.7×ATR',
      'Issue #10 intraday whipsaw: blocked rest-of-day after first loss',
      'Issue #8 cooldown re-armed at trade close',
    ],
    stopRules: [
      'Rapid shield: hard stop at -50% premium',
      'Max hold 12 min → market sell',
    ],
    profitRules: [
      'Target: 25% option profit (strategy_custom)',
      'Δ0.35 strike',
      'Wealth model: WM235K',
    ],
    bestCondition: 'Daily SPX bias bearish (4 EMA < 8 EMA), VIX ≥ 22, distribution day',
    worstCondition: 'Daily bias bullish (rule blocks), VIX < 18 (Overextension Guard fires)',
    color: '#f87171',
  },

  'es_8pt_sniper_call': {
    name: '🎯⚡ ES 8PT Sniper CALL',
    tagline: 'Wider 8pt move version of 5pt CALL with same Veera Rules. Rare entries, 100% WR historically.',
    rank: 5,
    wr: '100% (3 trades / 6mo — extreme selectivity)',
    ev: '+30-35% per win',
    tradeFreq: '< 1 trade/day (very rare)',
    dataProof: 'Live sim 6mo',
    entryRules: [
      'Scanner: ES_8PT_MOVE_CALL (8pt ES bullish move — much rarer than 5pt)',
      '✅ All 5pt CALL Veera Rules apply (MACD + VIX 21<200 + Overextension Guard)',
      'Issue #10 + #8 protections active',
    ],
    stopRules: [
      'Day shield: max hold 15 min',
      'Hard stop -50%',
    ],
    profitRules: [
      'Target: 35% option profit (bigger move = bigger target)',
      'Δ0.35 strike, WM235K wealth model',
    ],
    bestCondition: 'Strong directional day with sustained 8pt+ ES move, momentum-trending',
    worstCondition: 'Range-bound or choppy days (8pt moves rare without trend)',
    color: '#c9a84c',
  },

  'es_8pt_sniper_put': {
    name: '🎯⚡ ES 8PT Sniper PUT',
    tagline: 'Wider 8pt PUT with Daily 4/8 EMA bias + Overextension Guard. 98% WR — strongest single contributor.',
    rank: 5,
    wr: '98% (post Issue #11+#12 elite-grade)',
    ev: '+30-35% per win',
    tradeFreq: '~1 trade/day',
    dataProof: 'Live sim 6mo · Issues #11 + #12 applied',
    entryRules: [
      'Scanner: ES_8PT_MOVE_PUT',
      '✅ Veera Rule SPX Daily 4/8 EMA Bias — aligned bearish',
      '✅ Veera Rule 🛡️ Overextension Guard',
      'Issue #10 + #8 protections active',
    ],
    stopRules: [
      'Day shield: max hold 15 min',
      'Hard stop -50%',
    ],
    profitRules: [
      'Target: 35% option profit',
      'Δ0.35 strike, WM235K',
    ],
    bestCondition: 'Distribution day with daily bias bearish, VIX ≥ 22',
    worstCondition: 'V-bottom reversals, daily bullish bias',
    color: '#f87171',
  },

  // ── SPY 5PT Snipers (DISABLED) ─────────────────────────────────
  'spy_5pt_sniper_call': {
    name: '🎯 SPY 5PT Sniper CALL',
    tagline: 'SPY-specific 5pt bullish sniper · Δ0.35 · 25% target · Rapid shield · Max hold 15min · Currently DISABLED.',
    rank: 10,
    wr: 'TBD (disabled — pending live validation)',
    ev: '+20-25% per win (target)',
    tradeFreq: 'Disabled',
    dataProof: 'Backtested on SPY 5pt moves — awaiting live sim validation',
    entryRules: [
      'Scanner: SPY_5PT_MOVE_CALL',
      'Trade preference: SPY options (not ES/SPX)',
      'No Veera Rules enabled (raw scanner signal)',
      'EOD cutoff: 15:30 ET',
      'Scan quiet: 11:00-12:00 ET',
      'RTH only',
    ],
    stopRules: [
      'Rapid shield: hard stop -50%',
      'Max hold 15 min → market sell',
    ],
    profitRules: [
      'Target: 25% option profit',
      'Δ0.35 strike, BID entry',
    ],
    bestCondition: 'Strong SPY bullish momentum day with clear 5pt move',
    worstCondition: 'Choppy/range-bound SPY days',
    color: '#475569',
  },

  'spy_5pt_sniper_put': {
    name: '🎯 SPY 5PT Sniper PUT',
    tagline: 'SPY-specific 5pt bearish sniper · Δ0.35 · 25% target · Rapid shield · Max hold 12min · Currently DISABLED.',
    rank: 10,
    wr: 'TBD (disabled — pending live validation)',
    ev: '+20-25% per win (target)',
    tradeFreq: 'Disabled',
    dataProof: 'Backtested on SPY 5pt moves — awaiting live sim validation',
    entryRules: [
      'Scanner: SPY_5PT_MOVE_PUT',
      'Trade preference: SPY options (not ES/SPX)',
      'No Veera Rules enabled (raw scanner signal)',
      'EOD cutoff: 11:00 ET (aggressive — morning only)',
      'Scan quiet: 11:00-12:00 ET',
      'RTH only',
    ],
    stopRules: [
      'Rapid shield: hard stop -50%',
      'Max hold 12 min → market sell',
    ],
    profitRules: [
      'Target: 25% option profit',
      'Δ0.35 strike, BID entry',
    ],
    bestCondition: 'Morning SPY selloff with clear 5pt drop',
    worstCondition: 'Afternoon reversals (EOD cutoff at 11:00 prevents this)',
    color: '#475569',
  },

  // ── ES 5/12 EMA Curl (DISABLED) ────────────────────────────────
  'es_512_curl': {
    name: '📈 ES 5/12 EMA Curl',
    tagline: 'EMA crossover curl strategy · MACD + Daily Bias + Stoch/VIX alignment · 25% target · Day shield · Currently DISABLED.',
    rank: 8,
    wr: 'TBD (disabled — pending live validation)',
    ev: '+20-25% per win (target)',
    tradeFreq: 'Disabled',
    dataProof: 'Issue #15 — designed to capture low-VIX days current strategies miss',
    entryRules: [
      'Scanner: ES_512_CURL_CALL / ES_512_CURL_PUT',
      '✅ Veera Rule MACD Fast/Slow (10m)',
      '✅ Veera Rule SPX Daily 4/8 EMA Bias',
      '✅ Stoch 10m alignment (alignment-only mode — confirms direction)',
      '✅ VIX 12/5 EMA alignment (alignment-only mode)',
      'EOD cutoff: 15:30 ET',
      'Scan quiet: 11:00-12:00 ET',
      'RTH only',
      'HunterLoop: Retired — instant strategy confirmation (no 2m chart wait)',
    ],
    stopRules: [
      'Day shield: hard stop -50%',
      'Max hold 30 min → market sell',
    ],
    profitRules: [
      'Target: 25% option profit',
      'Δ0.35 strike, BID entry',
      'Wealth model: WM235K',
    ],
    bestCondition: 'Low-VIX trending days with clear EMA curl crossover + MACD confirmation',
    worstCondition: 'High-VIX choppy days (curl signals whipsaw)',
    color: '#475569',
  },

  // ── Low VIX HOD Break (DISABLED) ───────────────────────────────
  'low_vix_hod_break_call': {
    name: '🔼 Low VIX HOD Break CALL',
    tagline: 'High-of-day breakout in low-VIX regime · MACD + Daily Bias · 20% target · Day shield · Currently DISABLED.',
    rank: 12,
    wr: 'TBD (disabled — pending live validation)',
    ev: '+15-20% per win (target)',
    tradeFreq: 'Disabled',
    dataProof: 'Designed for low-VIX breakout captures',
    entryRules: [
      'Scanner: LOW_VIX_HOD_BREAK (CALL direction)',
      '✅ Veera Rule MACD Fast/Slow (10m)',
      '✅ Veera Rule SPX Daily 4/8 EMA Bias',
      'EOD cutoff: 15:30 ET',
      'RTH only',
    ],
    stopRules: [
      'Day shield: hard stop -50%',
      'Max hold 30 min → market sell',
    ],
    profitRules: [
      'Target: 20% option profit',
      'Δ0.35 strike, BID entry',
    ],
    bestCondition: 'Low-VIX trending day with clear HOD breakout + MACD bullish',
    worstCondition: 'False breakouts in choppy markets',
    color: '#475569',
  },

  'low_vix_hod_break_put': {
    name: '🔽 Low VIX HOD Break PUT',
    tagline: 'Low-of-day breakdown in low-VIX regime · No Veera Rules · 20% target · Day shield · Currently DISABLED.',
    rank: 12,
    wr: 'TBD (disabled — pending live validation)',
    ev: '+15-20% per win (target)',
    tradeFreq: 'Disabled',
    dataProof: 'Designed for low-VIX breakdown captures',
    entryRules: [
      'Scanner: LOW_VIX_HOD_BREAK (PUT direction)',
      'No Veera Rules enabled (raw scanner signal)',
      'EOD cutoff: 15:30 ET',
      'RTH only',
    ],
    stopRules: [
      'Day shield: hard stop -50%',
      'Max hold 30 min → market sell',
    ],
    profitRules: [
      'Target: 20% option profit',
      'Δ0.35 strike, BID entry',
    ],
    bestCondition: 'Low-VIX distribution day with clear LOD breakdown',
    worstCondition: 'V-bottom reversals after breakdown',
    color: '#475569',
  },

  // ── Low VIX Engulfing Reversal (DISABLED) ──────────────────────
  'low_vix_engulf_rev_call': {
    name: '🔄 Low VIX Engulf Reversal CALL',
    tagline: 'Engulfing candle reversal in low-VIX regime · Daily Bias · 20% target · Day shield · Currently DISABLED.',
    rank: 12,
    wr: 'TBD (disabled — pending live validation)',
    ev: '+15-20% per win (target)',
    tradeFreq: 'Disabled',
    dataProof: 'Designed for low-VIX reversal captures',
    entryRules: [
      'Scanner: LOW_VIX_ENGULF_REV (CALL direction)',
      '✅ Veera Rule SPX Daily 4/8 EMA Bias',
      'EOD cutoff: 15:30 ET',
      'RTH only',
    ],
    stopRules: [
      'Day shield: hard stop -50%',
      'Max hold 30 min → market sell',
    ],
    profitRules: [
      'Target: 20% option profit',
      'Δ0.35 strike, BID entry',
    ],
    bestCondition: 'Low-VIX day with clear bullish engulfing reversal + daily bias aligned',
    worstCondition: 'Continuation selloffs after false reversal signal',
    color: '#475569',
  },
}

// Lane-level docs (keyed by lane_id)
export const LANE_DOCS: Record<string, Partial<StrategyDoc>> = {
  'rapid_scalper': {
    name: '⚡ HTF Scalper Lane',
    tagline: 'Wealth-ladder pusher · RTH-only · VIX≥18 · EOD<15:00 ET · Rapid Shield.',
    rank: 1,
    wr: '79–97% (regime-dependent)',
    ev: '+5-8% / trade',
    entryRules: [
      'VIX min entry: 18 (data-mined: VIX <18 = 28% WR disaster zone)',
      'EOD cutoff: 15:00 ET (last hour was -$200K disaster zone)',
      'RTH only — extended_hours_trading_enabled=false',
      'Both directions enabled (CALL + PUT)',
      'Veera Rule: NQ 5/12 EMA(10m)',
      'All Issue #9-11 protections wired into rapid_test fast path',
    ],
    stopRules: [
      'Rapid Shield',
      'Hard stop -50% premium · max_hold 10 min',
    ],
    profitRules: [
      'Target 15% (operator spec: 8-15% range)',
      'Independent slot: rapid_test_max_positions=1 alongside 1 sniper position',
    ],
    color: '#22d3ee',
    dataProof: 'Live sim 6mo · Issue #14 elite-grade rebuild',
    bestCondition: 'VIX ≥ 22 + RTH 11:00-15:00 ET',
    worstCondition: 'VIX < 18 or after 15:00 ET (gates fire)',
  },

  'rapid_tester': {
    name: '🧪 Rapid Tester Lane',
    tagline: 'Unconditional flow tester · ALWAYS fires on RAPID_SCALPER · No gates · Only cooldown · Paper testing only.',
    rank: 99,
    wr: 'N/A (flow testing — not optimized for WR)',
    ev: 'N/A (testing lane)',
    entryRules: [
      'Scanner: RAPID_SCALPER_CALL / RAPID_SCALPER_PUT',
      '⚡ ALWAYS takes the trade — zero conditions when enabled',
      '❌ No VIX min entry gate',
      '❌ No EOD cutoff',
      '❌ No Veera Strategy Rules',
      '❌ No intraday whipsaw block',
      '❌ No daily bias filter',
      '✅ Standard cooldown only: 120s after WIN, 300s after LOSS',
      'Strategy confirmation: instant (HunterLoop retired)',
      'Independent slot from HTF Scalper (own strategy budget)',
    ],
    stopRules: [
      'Rapid Shield (same as HTF Scalper)',
      'Hard stop -50% premium',
      'Max hold 10 min → market sell',
    ],
    profitRules: [
      'Target 8% option profit',
      'Δ0.35 strike, BID entry, 30s order timeout',
    ],
    color: '#a78bfa',
    dataProof: 'End-to-end pipeline validation — tests full trade flow without market condition gates',
    bestCondition: 'Any market condition (unconditional)',
    worstCondition: 'N/A — designed to always fire for testing purposes',
  },
}

// ── The strategy doc card — inline expanding, no flicker ─────────
// Renders as: [ℹ️ docs] button in the header row
// When clicked: expands a full-width card BELOW the header row
// Usage in parent: wrap header + doc-card in a div with position:relative
// The card uses marginTop so it pushes content down naturally (no z-index fights)

export function StrategyInfoTrigger({
  strategyId,
  doc,
  open,
  onToggle,
}: {
  strategyId?: string
  doc?: Partial<StrategyDoc>
  open: boolean
  onToggle: () => void
}) {
  const resolvedDoc =
    doc
    || (strategyId ? (STRATEGY_DOCS[strategyId] || LANE_DOCS[strategyId]) : undefined)
    || (strategyId ? { name: strategyId, tagline: 'No documentation yet.', color: '#475569' } : undefined)

  if (!resolvedDoc) return null
  const accentColor = resolvedDoc.color || '#22d3ee'

  return (
    <button
      onClick={e => { e.stopPropagation(); onToggle() }}
      title={resolvedDoc.tagline}
      style={{
        background: open ? `${accentColor}28` : 'rgba(15,23,42,0.9)',
        border: `1px solid ${open ? accentColor + 'aa' : '#1e293b'}`,
        borderRadius: 5,
        color: open ? accentColor : '#64748b',
        cursor: 'pointer',
        fontSize: 10,
        fontWeight: 700,
        padding: '3px 8px',
        transition: 'background 0.15s, color 0.15s, border-color 0.15s',
        fontFamily: "'SF Mono','Fira Code',Consolas,monospace",
        flexShrink: 0,
        letterSpacing: '0.3px',
        userSelect: 'none',
      }}
    >
      {open ? '▲ docs' : 'ℹ️ docs'}
    </button>
  )
}

export function StrategyDocCard({
  strategyId,
  doc,
  onClose,
}: {
  strategyId?: string
  doc?: Partial<StrategyDoc>
  onClose: () => void
}) {
  const resolvedDoc =
    doc
    || (strategyId ? (STRATEGY_DOCS[strategyId] || LANE_DOCS[strategyId]) : undefined)
    || (strategyId ? { name: strategyId, tagline: 'No documentation yet.', color: '#475569' } : undefined)

  if (!resolvedDoc) return null

  const T = {
    bg: '#070d1a', border: '#1e293b',
    txt: '#e2e8f0', muted: '#94a3b8', dim: '#475569',
    green: '#4ade80', cyan: '#22d3ee', amber: '#f59e0b', red: '#f87171',
    font: "'SF Mono','Fira Code',Consolas,monospace",
  }
  const ac = resolvedDoc.color || T.cyan

  return (
    <div
      style={{
        marginTop: 10,
        background: T.bg,
        border: `1px solid ${ac}55`,
        borderRadius: 10,
        fontFamily: T.font,
        fontSize: 12,
        overflow: 'hidden',
        boxShadow: `0 4px 24px rgba(0,0,0,0.5), inset 0 1px 0 ${ac}22`,
      }}
      onClick={e => e.stopPropagation()}
    >
      {/* ── Header band ── */}
      <div style={{
        background: `linear-gradient(135deg, ${ac}20 0%, ${ac}08 100%)`,
        borderBottom: `1px solid ${ac}33`,
        padding: '14px 16px 12px',
      }}>
        <div style={{ display: 'flex', alignItems: 'flex-start', justifyContent: 'space-between', gap: 8 }}>
          <div style={{ flex: 1 }}>
            <div style={{ fontSize: 14, fontWeight: 800, color: T.txt, marginBottom: 5, letterSpacing: '-0.3px' }}>
              {resolvedDoc.name}
            </div>
            <div style={{ fontSize: 12, color: T.muted, lineHeight: 1.55 }}>
              {resolvedDoc.tagline}
            </div>
          </div>
          <button
            onClick={onClose}
            style={{
              background: 'rgba(30,41,59,0.8)', border: '1px solid #334155',
              borderRadius: 5, color: T.dim, cursor: 'pointer',
              fontSize: 11, padding: '3px 8px', flexShrink: 0,
              fontFamily: T.font, transition: 'all 0.15s',
            }}
            onMouseEnter={e => { (e.currentTarget as HTMLButtonElement).style.color = T.txt }}
            onMouseLeave={e => { (e.currentTarget as HTMLButtonElement).style.color = T.dim }}
          >
            ✕ close
          </button>
        </div>

        {/* Stat pills row */}
        <div style={{ display: 'flex', gap: 6, marginTop: 10, flexWrap: 'wrap', alignItems: 'center' }}>
          {resolvedDoc.rank && (
            <span style={{ background: `${ac}28`, color: ac, borderRadius: 5, padding: '3px 8px', fontSize: 10, fontWeight: 800, letterSpacing: '0.5px' }}>
              #{resolvedDoc.rank} RANKED
            </span>
          )}
          {resolvedDoc.wr && (
            <span style={{ background: '#4ade8020', color: T.green, borderRadius: 5, padding: '3px 8px', fontSize: 11, fontWeight: 700 }}>
              {resolvedDoc.wr}
            </span>
          )}
          {resolvedDoc.ev && (
            <span style={{ background: '#22d3ee18', color: T.cyan, borderRadius: 5, padding: '3px 8px', fontSize: 11 }}>
              {resolvedDoc.ev}
            </span>
          )}
          {resolvedDoc.tradeFreq && (
            <span style={{ background: 'rgba(30,41,59,0.9)', color: '#64748b', borderRadius: 5, padding: '3px 8px', fontSize: 10 }}>
              {resolvedDoc.tradeFreq}
            </span>
          )}
          {resolvedDoc.dataProof && (
            <span style={{ background: 'rgba(30,41,59,0.6)', color: '#334155', borderRadius: 5, padding: '3px 8px', fontSize: 10 }}>
              📊 {resolvedDoc.dataProof}
            </span>
          )}
        </div>
      </div>

      {/* ── Body: 2-col grid on wide, single col on narrow ── */}
      <div style={{
        display: 'grid',
        gridTemplateColumns: 'repeat(auto-fit, minmax(240px, 1fr))',
        gap: 0,
      }}>
        {/* Entry Rules */}
        {resolvedDoc.entryRules && resolvedDoc.entryRules.length > 0 && (
          <DocSection title="🎯 Entry Rules" color={T.cyan} border>
            {resolvedDoc.entryRules.map((r, i) => <DocRule key={i} text={r} />)}
          </DocSection>
        )}
        {/* Stop Rules */}
        {resolvedDoc.stopRules && resolvedDoc.stopRules.length > 0 && (
          <DocSection title="🛡️ Stop / Loss" color={T.amber} border>
            {resolvedDoc.stopRules.map((r, i) => <DocRule key={i} text={r} />)}
          </DocSection>
        )}
        {/* Profit Rules */}
        {resolvedDoc.profitRules && resolvedDoc.profitRules.length > 0 && (
          <DocSection title="💰 Profit Lock" color={T.green} border>
            {resolvedDoc.profitRules.map((r, i) => <DocRule key={i} text={r} />)}
          </DocSection>
        )}
        {/* Conditions */}
        {(resolvedDoc.bestCondition || resolvedDoc.worstCondition) && (
          <DocSection title="📈 Conditions" color={ac}>
            {resolvedDoc.bestCondition && (
              <div style={{ display: 'flex', gap: 8, marginBottom: 7, lineHeight: 1.5 }}>
                <span style={{ color: T.green, fontSize: 12, flexShrink: 0 }}>✅</span>
                <span style={{ color: T.muted, fontSize: 12 }}>{resolvedDoc.bestCondition}</span>
              </div>
            )}
            {resolvedDoc.worstCondition && (
              <div style={{ display: 'flex', gap: 8, lineHeight: 1.5 }}>
                <span style={{ color: T.amber, fontSize: 12, flexShrink: 0 }}>⚠️</span>
                <span style={{ color: T.muted, fontSize: 12 }}>{resolvedDoc.worstCondition}</span>
              </div>
            )}
          </DocSection>
        )}
      </div>
    </div>
  )
}

// Keep the old combined component for backward compat —
// but now uses local state and renders inline (no fixed positioning)
export function StrategyInfoTooltip({
  strategyId,
  doc,
  compact: _compact = false,
}: {
  strategyId?: string
  doc?: Partial<StrategyDoc>
  compact?: boolean
}) {
  // Self-contained version: button + card rendered together.
  // The button stays in the header row; the card renders right below
  // the parent container via a React Portal into the card's wrapper.
  // Simplest approach: render both in a wrapping div with flex-col,
  // but the parent (lane-card-body) must have column layout.
  // BEST approach: use a single useState and export two pieces:
  //   <StrategyInfoTrigger> → in the title row
  //   <StrategyDocCard>     → after the title row, conditional on open state
  // For the self-contained convenience version, we use a local wrapper:
  const [open, setOpen] = useState(false)
  const resolvedDoc =
    doc
    || (strategyId ? (STRATEGY_DOCS[strategyId] || LANE_DOCS[strategyId]) : undefined)
    || (strategyId ? { name: strategyId, tagline: 'No documentation yet.', color: '#475569' } : undefined)

  if (!resolvedDoc) return null

  // Render the button only here. The card is rendered by StrategyDocInline
  // which must be called separately by the parent component.
  // For the inline self-contained version, we wrap in a fragment so
  // the card renders as a full-width block after the containing row.
  return (
    <>
      <StrategyInfoTrigger
        strategyId={strategyId}
        doc={doc}
        open={open}
        onToggle={() => setOpen(v => !v)}
      />
      {open && (
        // This renders inline as a sibling. Works when parent is a flex-col container.
        // For flex-row headers, parent must handle StrategyDocCard separately.
        <div style={{ position: 'absolute', left: 0, right: 0, top: '100%', zIndex: 100 }}>
          <StrategyDocCard
            strategyId={strategyId}
            doc={doc}
            onClose={() => setOpen(false)}
          />
        </div>
      )}
    </>
  )
}

function DocSection({ title, color, border = false, children }: {
  title: string; color: string; border?: boolean; children: ReactNode
}) {
  return (
    <div style={{
      padding: '14px 16px',
      borderRight: border ? '1px solid #0f172a' : 'none',
      borderBottom: '1px solid #0f172a',
    }}>
      <div style={{
        fontSize: 10, fontWeight: 800, color, letterSpacing: '0.8px',
        textTransform: 'uppercase', marginBottom: 9,
        display: 'flex', alignItems: 'center', gap: 6,
      }}>
        <span style={{ width: 2, height: 10, background: color, borderRadius: 1, display: 'inline-block', flexShrink: 0 }} />
        {title}
      </div>
      {children}
    </div>
  )
}

function DocRule({ text }: { text: string }) {
  return (
    <div style={{ display: 'flex', gap: 7, marginBottom: 6, lineHeight: 1.55 }}>
      <span style={{ color: '#334155', flexShrink: 0, fontSize: 11, marginTop: 1 }}>›</span>
      <span style={{ color: '#94a3b8', fontSize: 12 }}>{text}</span>
    </div>
  )
}

function Section({ title, color, children }: { title: string; color: string; children: ReactNode }) {
  return (
    <div style={{ marginBottom: 12 }}>
      <div style={{
        fontSize: 10, fontWeight: 700, color, letterSpacing: '0.5px',
        textTransform: 'uppercase', marginBottom: 5,
        borderLeft: `2px solid ${color}`, paddingLeft: 6,
      }}>
        {title}
      </div>
      {children}
    </div>
  )
}

function Rule({ text }: { text: string }) {
  return (
    <div style={{ display: 'flex', gap: 5, marginBottom: 4, lineHeight: 1.4 }}>
      <span style={{ color: '#334155', flexShrink: 0, marginTop: 1 }}>›</span>
      <span style={{ color: '#94a3b8' }}>{text}</span>
    </div>
  )
}
