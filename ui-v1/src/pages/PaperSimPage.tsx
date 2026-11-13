/**
 * PaperSimPage — Paper Simulation Engine
 *
 * Runs real strategy code against historical bars with a fake broker.
 * Lives under the Tests module (tab inside IntegrationTestsPage).
 *
 * Shows: config panel, progress, headline stats, wealth ladder goal,
 * by-strategy table, by-session table, equity curve, pitfalls, trade log.
 */

import { useCallback, useEffect, useRef, useState } from 'react'
import { AppPageHeader, PageHeaderChip } from '../components/layout/AppPageHeader'

// ─── Design tokens (matches IntegrationTestsPage) ────────────────────────────
const T = {
  bgPage:  '#0f172a',
  bgDeep:  '#0b1120',
  bgPanel: '#131a2b',
  bgAlt:   '#0d1220',
  border:  '#1e293b',
  borderSoft: '#1e293b88',
  gold:    '#c9a84c',
  goldDim: '#c9a84c33',
  green:   '#4ade80',
  cyan:    '#22d3ee',
  red:     '#f87171',
  amber:   '#f59e0b',
  purple:  '#a78bfa',
  muted:   '#94a3b8',
  dim:     '#64748b',
  txt:     '#e2e8f0',
  font:    "'SF Mono','Fira Code','Consolas',monospace",
}

// ─── Types ────────────────────────────────────────────────────────────────────
interface SimConfig {
  start_date: string
  end_date: string
  capital: number
  wealth_model: string
  strategies: string[]
  session_filter: string
  cooldown_minutes: number
  apply_veera: boolean
  min_win_rate_pct: number
  instrument: string
  sim_mode: string
  strategies_count?: number
}

interface StrategyDef {
  id: string
  label: string
  scanner_ids: string[]
  target_pct: number
  delta: number
  engine: string
  mined_wr: number
  group: string
  stop_pct: number
}

interface Headline {
  total_trades: number
  wins: number
  losses: number
  win_rate_pct: number
  net_pnl: number
  profit_factor: number
  avg_win_dollar: number
  avg_loss_dollar: number
  gross_wins: number
  gross_losses: number
}

interface StrategyRow {
  strategy_id: string
  label: string
  engine: string
  target_pct: number
  delta: number
  stop_pct: number
  trades: number
  wins: number
  losses?: number
  win_rate_pct: number
  avg_pnl_dollar: number
  total_pnl: number
  mined_wr_pct: number
  gap_pp: number
  // Deep stats
  profit_factor?: number
  best_trade?: number
  worst_trade?: number
  avg_win_dollar?: number
  avg_loss_dollar?: number
  expectancy?: number
  rth_pct?: number
  big_win_pct?: number
  big_wins?: number
  big_losses?: number
  score?: number
  grade?: string
}

interface SessionRow {
  session: string
  trades: number
  win_rate_pct: number
  total_pnl: number
  verdict: string
}

interface WealthRung {
  week: number
  start: number
  t1: number
  t2: number
  t3: number
  reached_t3: boolean
  capital_at_end: number
  trades_taken: number
  calendar_week: string
}

interface WealthLadder {
  model: string
  starting_capital: number
  goal_capital: number
  goal_reached: boolean
  flow: string
  weeks_to_goal: number
  total_trades_to_goal: number
  final_capital: number
  rungs: WealthRung[]
  total_withdrawn?: number
  final_week?: number
  final_phase?: string
}

interface EquityPoint { date: string; capital: number }

interface Pitfall {
  severity: string
  area: string
  message: string
  suggestion: string | null
}

interface TradeLogRow {
  date: string
  strategy: string
  direction: string
  entry_price: number
  exit_price: number
  pnl_pct: number
  pnl_dollar: number
  close_reason: string
  session: string
}

interface SimResult {
  status: string
  ran_at: string
  config: SimConfig
  headline: Headline
  by_strategy: StrategyRow[]
  by_session: SessionRow[]
  wealth_ladder: WealthLadder
  equity_curve: EquityPoint[]
  rich_stats?: RichStats
  pitfalls: Pitfall[]
  trade_log: TradeLogRow[]
}

interface RichStats {
  peak_capital: number
  peak_when: string | null
  trough_capital: number
  trough_when: string | null
  max_drawdown_dollar: number
  max_drawdown_pct: number
  neg_episodes: number
  days_traded: number
  days_positive: number
  days_negative: number
  best_day: string | null
  best_day_pnl: number
  worst_day: string | null
  worst_day_pnl: number
  max_win_streak_days: number
  max_loss_streak_days: number
  expectancy: number
  wins: number
  losses: number
}

type RunStatus = 'idle' | 'running' | 'done' | 'error'

// ─── Helpers ──────────────────────────────────────────────────────────────────
function fmt$(v: number) {
  // Signed-dollar formatter for P/L values. Always shows + for positives so
  // the user can spot direction at a glance.
  const abs = Math.abs(v)
  const s = abs >= 1000 ? `$${(abs / 1000).toFixed(1)}K` : `$${abs.toFixed(0)}`
  return v < 0 ? `-${s}` : `+${s}`
}
function fmtMoney(v: number) {
  // Unsigned formatter for absolute amounts (wallet balance, capital, etc.)
  // where the +/- prefix would be misleading.
  const abs = Math.abs(v)
  const s = abs >= 1000 ? `$${(abs / 1000).toFixed(1)}K` : `$${abs.toFixed(0)}`
  return v < 0 ? `-${s}` : s
}
function fmtPct(v: number) { return `${v >= 0 ? '+' : ''}${v.toFixed(1)}%` }
function pnlColor(v: number) { return v >= 0 ? T.green : T.red }
function wrColor(v: number) { return v >= 75 ? T.green : v >= 60 ? T.amber : T.red }

const ALL_STRATEGIES: StrategyDef[] = [] // loaded from API on mount

// ─── Config Panel ─────────────────────────────────────────────────────────────
function ConfigPanel({
  cfg, onChange, onRun, isRunning, onCancel, availableStrategies,
  onReset, resetState,
}: {
  cfg: SimConfig
  onChange: (k: keyof SimConfig, v: any) => void
  onRun: () => void
  isRunning: boolean
  onCancel: () => void
  availableStrategies: StrategyDef[]
  onReset: () => void
  resetState: 'idle' | 'resetting' | 'done'
}) {
  const inputStyle = {
    background: T.bgDeep, border: `1px solid ${T.border}`, borderRadius: 6,
    color: T.txt, fontSize: 11, padding: '7px 10px', fontFamily: T.font,
    width: '100%', outline: 'none',
    transition: 'border-color 0.15s ease, box-shadow 0.15s ease',
  }
  const labelStyle = {
    fontSize: 8, color: T.dim, letterSpacing: '0.8px',
    marginBottom: 5, display: 'block' as const,
    fontWeight: 700, textTransform: 'uppercase' as const,
  }

  // Group strategies by type for display
  const groups: Record<string, StrategyDef[]> = {}
  for (const s of availableStrategies) {
    const g = s.group || 'other'
    groups[g] = groups[g] || []
    groups[g].push(s)
  }

  // Suppress unused-var lint (groups computed but currently displayed flat)
  void groups

  return (
    <div style={{
      background: `linear-gradient(135deg, ${T.bgPanel} 0%, ${T.bgDeep} 100%)`,
      border: `1px solid ${T.border}`, borderRadius: 14,
      padding: '18px 22px', marginBottom: 18,
      boxShadow: '0 4px 24px rgba(0,0,0,0.25)',
    }}>
      {/* Header row — title + run button on one line for elite vibe */}
      <div style={{
        display: 'flex', alignItems: 'center', justifyContent: 'space-between',
        marginBottom: 16, paddingBottom: 12,
        borderBottom: `1px solid ${T.borderSoft}`,
      }}>
        <div>
          <div style={{
            fontSize: 11, fontWeight: 800, color: T.gold, letterSpacing: '1.2px',
            display: 'flex', alignItems: 'center', gap: 8,
          }}>
            <span style={{
              width: 4, height: 14, background: T.gold, borderRadius: 2,
              boxShadow: `0 0 6px ${T.gold}66`,
            }} />
            SIMULATION CONFIG
          </div>
          <div style={{ fontSize: 9, color: T.dim, marginTop: 4, letterSpacing: '0.3px' }}>
            Real production pipeline · Real historical bars · Mock broker only
          </div>
        </div>
        <div style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
          <button type="button"
            onClick={onReset}
            disabled={isRunning || resetState === 'resetting'}
            title="Wipe all paper trades + reset WM235K wealth state."
            style={{
              padding: '9px 14px', borderRadius: 8, fontSize: 10, fontWeight: 700,
              fontFamily: T.font, letterSpacing: '0.4px',
              cursor: (isRunning || resetState === 'resetting') ? 'not-allowed' : 'pointer',
              border: `1px solid ${resetState === 'done' ? T.green : T.amber}44`,
              background: resetState === 'done' ? T.green + '14' : T.amber + '0c',
              color: resetState === 'done' ? T.green : T.amber,
              opacity: (isRunning || resetState === 'resetting') ? 0.5 : 1,
            }}>
            {resetState === 'resetting' ? '⟳ Cleaning…'
              : resetState === 'done'   ? '✓ Cleaned'
                                        : '🧹 Clean Data'}
          </button>
          {isRunning && (
            <button type="button" onClick={onCancel}
              style={{
                padding: '9px 16px', borderRadius: 8, fontSize: 10, fontWeight: 700,
                fontFamily: T.font, cursor: 'pointer',
                border: `1px solid ${T.red}55`, background: T.red + '14', color: T.red,
              }}>
              ✕ CANCEL
            </button>
          )}
          <button type="button" onClick={onRun} disabled={isRunning || (cfg.strategies.length === 1 && cfg.strategies[0] === '__none__')}
            title={cfg.strategies.length === 1 && cfg.strategies[0] === '__none__' ? 'Select at least one strategy to run' : ''}
            style={{
              padding: '10px 24px', borderRadius: 8, fontSize: 11, fontWeight: 800,
              fontFamily: T.font, letterSpacing: '0.6px',
              cursor: (isRunning || (cfg.strategies.length === 1 && cfg.strategies[0] === '__none__')) ? 'not-allowed' : 'pointer',
              border: `1px solid ${isRunning ? T.border : T.gold + '88'}`,
              background: isRunning
                ? T.bgDeep
                : `linear-gradient(135deg, ${T.gold}44 0%, ${T.gold}18 100%)`,
              color: isRunning ? T.dim : T.gold,
              boxShadow: isRunning ? 'none' : `0 0 16px ${T.gold}22`,
              opacity: (cfg.strategies.length === 1 && cfg.strategies[0] === '__none__') ? 0.5 : 1,
            }}>
            {isRunning ? '⟳ RUNNING…' : '▶ RUN SIMULATION'}
          </button>
        </div>
      </div>

      {/* Section 1 — Date range + Capital */}
      <div style={{ marginBottom: 14 }}>
        <div style={{ ...labelStyle, fontSize: 8, color: T.gold, marginBottom: 8 }}>
          ◇ DATE RANGE & CAPITAL
        </div>
        <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr 1fr 1.2fr', gap: 12 }}>
          <div>
            <label style={labelStyle}>START DATE</label>
            <input style={inputStyle} type="date" value={cfg.start_date}
              onChange={e => onChange('start_date', e.target.value)} />
          </div>
          <div>
            <label style={labelStyle}>END DATE</label>
            <input style={inputStyle} type="date" value={cfg.end_date}
              onChange={e => onChange('end_date', e.target.value)} />
          </div>
          <div>
            <label style={labelStyle}>CAPITAL ($)</label>
            <input style={inputStyle} type="number" value={cfg.capital}
              onChange={e => onChange('capital', +e.target.value)} />
          </div>
          <div>
            <label style={labelStyle}>QUICK PRESETS</label>
            <div style={{ display: 'flex', gap: 4, flexWrap: 'wrap' }}>
              {([
                { label: '1M', start: '2025-06-01', end: '2025-06-30' },
                { label: '3M', start: '2025-04-01', end: '2025-06-30' },
                { label: '6M', start: '2025-01-01', end: '2025-06-30' },
                { label: 'YTD', start: '2025-01-01', end: new Date().toISOString().slice(0, 10) },
              ]).map(p => (
                <button key={p.label} type="button"
                  onClick={() => { onChange('start_date', p.start); onChange('end_date', p.end) }}
                  style={{
                    padding: '5px 8px', borderRadius: 4, fontSize: 9, fontFamily: T.font,
                    border: `1px solid ${T.border}`, background: T.bgDeep,
                    color: T.muted, cursor: 'pointer', fontWeight: 600,
                    transition: 'all 0.12s ease',
                  }}>
                  {p.label}
                </button>
              ))}
            </div>
          </div>
        </div>
      </div>

      {/* Section 2 — Instrument + Mode */}
      <div style={{ marginBottom: 14 }}>
        <div style={{ ...labelStyle, fontSize: 8, color: T.gold, marginBottom: 8 }}>
          ◇ INSTRUMENT & SIMULATION MODE
        </div>
        <div style={{ display: 'grid', gridTemplateColumns: '1.2fr 1.5fr', gap: 14 }}>
          <div>
            <label style={labelStyle}>INSTRUMENT</label>
            <div style={{ display: 'flex', flexWrap: 'wrap', gap: 5 }}>
              {(['ALL', 'ES', 'SPX', 'NQ', 'QQQ', 'SPY'] as const).map(inst => (
                <button key={inst} type="button"
                  onClick={() => onChange('instrument', inst)}
                  style={{
                    padding: '6px 12px', borderRadius: 6, fontSize: 10, fontFamily: T.font,
                    border: `1px solid ${cfg.instrument === inst ? T.cyan + '88' : T.border}`,
                    background: cfg.instrument === inst
                      ? `linear-gradient(135deg, ${T.cyan}22, ${T.cyan}0c)`
                      : T.bgDeep,
                    color: cfg.instrument === inst ? T.cyan : T.dim, cursor: 'pointer',
                    fontWeight: cfg.instrument === inst ? 800 : 500,
                    boxShadow: cfg.instrument === inst ? `0 0 8px ${T.cyan}22` : 'none',
                    transition: 'all 0.15s ease',
                  }}>
                  {inst}
                </button>
              ))}
            </div>
          </div>

          <div>
            <label style={labelStyle}>SIM MODE (HUNTER LOOP)</label>
            <div style={{ display: 'flex', gap: 5 }}>
              {([
                { key: 'normal', label: '⚡ Bypass',  desc: 'Instant entry on signal. No hunter loop. Fastest run (~3 min for 6mo).' },
                { key: 'fast',   label: '🚀 Fast',    desc: 'Hunter bypass with signal scoring. Slightly more realistic than Bypass.' },
                { key: 'turbo',  label: '🎯 Real HL', desc: 'Real veera_hl hunter loop. Closest to live production. SLOW (~30+ min).' },
              ] as const).map(m => (
                <button key={m.key} type="button"
                  onClick={() => onChange('sim_mode', m.key)}
                  title={m.desc}
                  style={{
                    flex: 1, padding: '7px 10px', borderRadius: 6, fontSize: 10, fontFamily: T.font,
                    border: `1px solid ${cfg.sim_mode === m.key ? T.gold + '88' : T.border}`,
                    background: cfg.sim_mode === m.key
                      ? `linear-gradient(135deg, ${T.gold}22, ${T.gold}0c)`
                      : T.bgDeep,
                    color: cfg.sim_mode === m.key ? T.gold : T.dim, cursor: 'pointer',
                    fontWeight: cfg.sim_mode === m.key ? 800 : 500,
                    boxShadow: cfg.sim_mode === m.key ? `0 0 8px ${T.gold}22` : 'none',
                    transition: 'all 0.15s ease',
                    display: 'flex', flexDirection: 'column', alignItems: 'center', gap: 2,
                  }}>
                  <span>{m.label}</span>
                  <span style={{ fontSize: 7, color: T.dim, fontWeight: 400 }}>
                    {m.key === 'normal' ? '~3 min' : m.key === 'fast' ? '~5 min' : '~30+ min'}
                  </span>
                </button>
              ))}
            </div>
          </div>
        </div>
      </div>

      {/* Section 3 — Session + Wealth + Cooldown + Veera */}
      <div style={{ marginBottom: 14 }}>
        <div style={{ ...labelStyle, fontSize: 8, color: T.gold, marginBottom: 8 }}>
          ◇ SESSION · WEALTH · TIMING
        </div>
        <div style={{ display: 'grid', gridTemplateColumns: '1.4fr 1.2fr 0.8fr 1fr', gap: 12, alignItems: 'end' }}>
          <div>
            <label style={labelStyle}>SESSION FILTER</label>
            <select style={inputStyle} value={cfg.session_filter}
              onChange={e => onChange('session_filter', e.target.value)}>
              <option value="rth_afternoon">RTH Afternoon (12-15:30) ✅</option>
              <option value="rth_morning">RTH Morning (09:45-11)</option>
              <option value="after_hours">After Hours (16-23)</option>
              <option value="all">All Sessions</option>
            </select>
          </div>
          <div>
            <label style={labelStyle}>WEALTH MODEL</label>
            <select style={inputStyle} value={cfg.wealth_model}
              onChange={e => onChange('wealth_model', e.target.value)}>
              <option value="WM231K">WM231K ($1K → $104K)</option>
              <option value="WM232K">WM232K ($2K → $209K)</option>
              <option value="WM235K">WM235K ($5K → $764K)</option>
              <option value="WM2310K">WM2310K ($10K → $1M)</option>
              <option value="WM2320K">WM2320K ($20K → $1.07M)</option>
            </select>
          </div>
          <div>
            <label style={labelStyle}>COOLDOWN (min)</label>
            <input style={inputStyle} type="number" min={1} max={30} value={cfg.cooldown_minutes}
              onChange={e => onChange('cooldown_minutes', +e.target.value)} />
          </div>
          <label style={{
            display: 'flex', alignItems: 'center', gap: 8, cursor: 'pointer',
            padding: '7px 10px', borderRadius: 6, fontSize: 10,
            border: `1px solid ${cfg.apply_veera ? T.green + '44' : T.border}`,
            background: cfg.apply_veera ? T.green + '0c' : T.bgDeep,
            color: cfg.apply_veera ? T.green : T.dim,
            fontFamily: T.font, fontWeight: 600,
          }}>
            <input type="checkbox" checked={cfg.apply_veera}
              onChange={e => onChange('apply_veera', e.target.checked)}
              style={{ accentColor: T.green }} />
            <span>Apply Veera Rules</span>
          </label>
        </div>
      </div>

      {/* Section 4 — Strategy selector */}
      <div style={{
        background: `linear-gradient(135deg, ${T.bgDeep} 0%, ${T.bgAlt} 100%)`,
        border: `1px solid ${T.border}`, borderRadius: 10, padding: '12px 14px',
      }}>
        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 10 }}>
          <div style={{ ...labelStyle, fontSize: 8, color: T.gold, marginBottom: 0 }}>
            ◇ ACTIVE STRATEGIES — {(() => {
              const noneSelected = cfg.strategies.length === 1 && cfg.strategies[0] === '__none__'
              const allSelected = cfg.strategies.length === 0
              if (noneSelected) return <span style={{ color: T.red }}>⚠ NONE SELECTED — select at least one to run</span>
              if (allSelected) return `ALL ${availableStrategies.length} ENABLED (from config.db)`
              return `${cfg.strategies.filter(x => x !== '__none__').length} OF ${availableStrategies.length} SELECTED`
            })()}
          </div>
          <div style={{ display: 'flex', gap: 6 }}>
            <button type="button"
              onClick={() => onChange('strategies', [])}
              style={{
                fontSize: 9, color: T.green, background: T.green + '14', border: `1px solid ${T.green}44`,
                borderRadius: 5, padding: '4px 12px', cursor: 'pointer', fontWeight: 700,
                letterSpacing: '0.5px', fontFamily: T.font,
                opacity: cfg.strategies.length === 0 ? 0.4 : 1,
              }}>
              ✓ ALL
            </button>
            <button type="button"
              onClick={() => onChange('strategies', ['__none__'])}
              style={{
                fontSize: 9, color: T.red, background: T.red + '14', border: `1px solid ${T.red}44`,
                borderRadius: 5, padding: '4px 12px', cursor: 'pointer', fontWeight: 700,
                letterSpacing: '0.5px', fontFamily: T.font,
                opacity: (cfg.strategies.length === 1 && cfg.strategies[0] === '__none__') ? 0.4 : 1,
              }}>
              ✕ NONE
            </button>
          </div>
        </div>

        {availableStrategies.length === 0 ? (
          <div style={{ fontSize: 10, color: T.dim, padding: '10px 0', textAlign: 'center' }}>
            ⟳ Loading strategies from config.db…
          </div>
        ) : (
          <>
            {/* Group: Elite Snipers */}
            {availableStrategies.filter(s => s.group === 'sniper').length > 0 && (
              <div style={{ marginBottom: 8 }}>
                <div style={{ fontSize: 8, color: T.cyan, fontWeight: 700, letterSpacing: '1px', marginBottom: 5 }}>
                  🎯 ELITE SNIPERS
                </div>
                <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fill, minmax(240px, 1fr))', gap: 6 }}>
                  {availableStrategies.filter(s => s.group === 'sniper').map(s => {
                    const noneMode = cfg.strategies.length === 1 && cfg.strategies[0] === '__none__'
                    const selected = !noneMode && (cfg.strategies.length === 0 || cfg.strategies.includes(s.id))
                    return (
                      <button key={s.id} type="button"
                        onClick={() => {
                          const noneMode2 = cfg.strategies.length === 1 && cfg.strategies[0] === '__none__'
                          if (noneMode2) {
                            // From none → select just this one
                            onChange('strategies', [s.id])
                            return
                          }
                          const current = cfg.strategies.length === 0
                            ? availableStrategies.map(x => x.id)
                            : [...cfg.strategies]
                          const next = current.includes(s.id)
                            ? current.filter(x => x !== s.id)
                            : [...current, s.id]
                          if (next.length === 0) onChange('strategies', ['__none__'])
                          else if (next.length === availableStrategies.length) onChange('strategies', [])
                          else onChange('strategies', next)
                        }}
                        style={{
                          padding: '9px 12px', borderRadius: 8, fontSize: 9, fontFamily: T.font,
                          border: `1px solid ${selected ? T.cyan + '77' : T.border}`,
                          background: selected
                            ? `linear-gradient(135deg, ${T.cyan}18 0%, ${T.bgDeep} 100%)`
                            : T.bgDeep,
                          color: selected ? T.cyan : T.dim + '88', cursor: 'pointer',
                          display: 'flex', alignItems: 'center', gap: 8,
                          textAlign: 'left' as const,
                          boxShadow: selected ? `0 2px 8px ${T.cyan}14` : 'none',
                          transition: 'all 0.15s ease',
                          opacity: selected ? 1 : 0.6,
                        }}>
                        <span style={{
                          width: 14, height: 14, borderRadius: 3,
                          border: `2px solid ${selected ? T.cyan : T.dim}`,
                          background: selected ? T.cyan + '33' : 'transparent',
                          display: 'flex', alignItems: 'center', justifyContent: 'center',
                          fontSize: 9, color: T.cyan, flexShrink: 0,
                        }}>
                          {selected ? '✓' : ''}
                        </span>
                        <div style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
                          <span style={{ fontWeight: 800, fontSize: 10, letterSpacing: '0.2px' }}>{s.label}</span>
                          <span style={{ fontSize: 8, color: T.dim, fontWeight: 500 }}>
                            T:{s.target_pct}% · S:{s.stop_pct}% · {s.engine}
                            {s.mined_wr > 0 ? ` · ${s.mined_wr}% WR` : ''}
                          </span>
                        </div>
                      </button>
                    )
                  })}
                </div>
              </div>
            )}

            {/* Group: HTF Scalper / Rapid */}
            {availableStrategies.filter(s => s.group === 'rapid').length > 0 && (
              <div style={{ marginBottom: 8 }}>
                <div style={{ fontSize: 8, color: T.amber, fontWeight: 700, letterSpacing: '1px', marginBottom: 5 }}>
                  ⚡ HTF SCALPER LANE
                </div>
                <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fill, minmax(240px, 1fr))', gap: 6 }}>
                  {availableStrategies.filter(s => s.group === 'rapid').map(s => {
                    const noneMode = cfg.strategies.length === 1 && cfg.strategies[0] === '__none__'
                    const selected = !noneMode && (cfg.strategies.length === 0 || cfg.strategies.includes(s.id))
                    return (
                      <button key={s.id} type="button"
                        onClick={() => {
                          const noneMode2 = cfg.strategies.length === 1 && cfg.strategies[0] === '__none__'
                          if (noneMode2) {
                            onChange('strategies', [s.id])
                            return
                          }
                          const current = cfg.strategies.length === 0
                            ? availableStrategies.map(x => x.id)
                            : [...cfg.strategies]
                          const next = current.includes(s.id)
                            ? current.filter(x => x !== s.id)
                            : [...current, s.id]
                          if (next.length === 0) onChange('strategies', ['__none__'])
                          else if (next.length === availableStrategies.length) onChange('strategies', [])
                          else onChange('strategies', next)
                        }}
                        style={{
                          padding: '9px 12px', borderRadius: 8, fontSize: 9, fontFamily: T.font,
                          border: `1px solid ${selected ? T.amber + '77' : T.border}`,
                          background: selected
                            ? `linear-gradient(135deg, ${T.amber}18 0%, ${T.bgDeep} 100%)`
                            : T.bgDeep,
                          color: selected ? T.amber : T.dim + '88', cursor: 'pointer',
                          display: 'flex', alignItems: 'center', gap: 8,
                          textAlign: 'left' as const,
                          boxShadow: selected ? `0 2px 8px ${T.amber}14` : 'none',
                          transition: 'all 0.15s ease',
                          opacity: selected ? 1 : 0.6,
                        }}>
                        <span style={{
                          width: 14, height: 14, borderRadius: 3,
                          border: `2px solid ${selected ? T.amber : T.dim}`,
                          background: selected ? T.amber + '33' : 'transparent',
                          display: 'flex', alignItems: 'center', justifyContent: 'center',
                          fontSize: 9, color: T.amber, flexShrink: 0,
                        }}>
                          {selected ? '✓' : ''}
                        </span>
                        <div style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
                          <span style={{ fontWeight: 800, fontSize: 10, letterSpacing: '0.2px' }}>{s.label}</span>
                          <span style={{ fontSize: 8, color: T.dim, fontWeight: 500 }}>
                            T:{s.target_pct}% · S:{s.stop_pct}% · {s.engine}
                            {s.mined_wr > 0 ? ` · ${s.mined_wr}% WR` : ''}
                          </span>
                        </div>
                      </button>
                    )
                  })}
                </div>
              </div>
            )}

            {/* Group: Other (curl, veera, etc.) — disabled strategies shown dimmed */}
            {availableStrategies.filter(s => s.group !== 'sniper' && s.group !== 'rapid').length > 0 && (
              <div>
                <div style={{ fontSize: 8, color: T.purple, fontWeight: 700, letterSpacing: '1px', marginBottom: 5 }}>
                  📐 OTHER
                </div>
                <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fill, minmax(240px, 1fr))', gap: 6 }}>
                  {availableStrategies.filter(s => s.group !== 'sniper' && s.group !== 'rapid').map(s => {
                    const noneMode = cfg.strategies.length === 1 && cfg.strategies[0] === '__none__'
                    const selected = !noneMode && (cfg.strategies.length === 0 || cfg.strategies.includes(s.id))
                    return (
                      <button key={s.id} type="button"
                        onClick={() => {
                          const noneMode2 = cfg.strategies.length === 1 && cfg.strategies[0] === '__none__'
                          if (noneMode2) {
                            onChange('strategies', [s.id])
                            return
                          }
                          const current = cfg.strategies.length === 0
                            ? availableStrategies.map(x => x.id)
                            : [...cfg.strategies]
                          const next = current.includes(s.id)
                            ? current.filter(x => x !== s.id)
                            : [...current, s.id]
                          if (next.length === 0) onChange('strategies', ['__none__'])
                          else if (next.length === availableStrategies.length) onChange('strategies', [])
                          else onChange('strategies', next)
                        }}
                        style={{
                          padding: '9px 12px', borderRadius: 8, fontSize: 9, fontFamily: T.font,
                          border: `1px solid ${selected ? T.purple + '77' : T.border}`,
                          background: selected
                            ? `linear-gradient(135deg, ${T.purple}18 0%, ${T.bgDeep} 100%)`
                            : T.bgDeep,
                          color: selected ? T.purple : T.dim + '88', cursor: 'pointer',
                          display: 'flex', alignItems: 'center', gap: 8,
                          textAlign: 'left' as const,
                          boxShadow: selected ? `0 2px 8px ${T.purple}14` : 'none',
                          transition: 'all 0.15s ease',
                          opacity: selected ? 1 : 0.6,
                        }}>
                        <span style={{
                          width: 14, height: 14, borderRadius: 3,
                          border: `2px solid ${selected ? T.purple : T.dim}`,
                          background: selected ? T.purple + '33' : 'transparent',
                          display: 'flex', alignItems: 'center', justifyContent: 'center',
                          fontSize: 9, color: T.purple, flexShrink: 0,
                        }}>
                          {selected ? '✓' : ''}
                        </span>
                        <div style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
                          <span style={{ fontWeight: 800, fontSize: 10, letterSpacing: '0.2px' }}>{s.label}</span>
                          <span style={{ fontSize: 8, color: T.dim, fontWeight: 500 }}>
                            T:{s.target_pct}% · S:{s.stop_pct}% · {s.engine}
                            {s.mined_wr > 0 ? ` · ${s.mined_wr}% WR` : ''}
                          </span>
                        </div>
                      </button>
                    )
                  })}
                </div>
              </div>
            )}
          </>
        )}
      </div>

      {/* Footer hint */}
      <div style={{
        marginTop: 12, padding: '8px 12px', borderRadius: 6,
        background: T.gold + '08', border: `1px solid ${T.gold}22`,
        fontSize: 9, color: T.muted, fontFamily: T.font, letterSpacing: '0.2px',
        lineHeight: 1.6,
      }}>
        <span style={{ color: T.gold, fontWeight: 700 }}>💡 How to use:</span>
        {' '}Select instrument → pick strategies (default: ALL enabled from config.db) → click <b style={{ color: T.gold }}>▶ RUN</b>.
        {' '}Each strategy uses its own target%, stop%, and shield from config.db. Results appear in Portfolio + Wealth pages.
        {' '}Use <b style={{ color: T.green }}>✓ ALL</b> to select all, <b style={{ color: T.red }}>✕ NONE</b> to clear, or click individual checkboxes.
      </div>
    </div>
  )
}

// ─── Progress Bar ─────────────────────────────────────────────────────────────
function ProgressBar({ phase, pct, signals, trades, message, startedAt, liveStats, lastPollAt }: {
  phase: string; pct: number; signals: number; trades: number; message: string
  startedAt: number | null
  liveStats: {
    wins: number; losses: number; net_pnl: number; current_capital: number
    closed?: number; open_trades?: number
  } | null
  lastPollAt?: number | null
}) {
  const phaseLabel: Record<string, string> = {
    loading: '📦 Loading historical bars…',
    scanning: '🔍 Scanning conditions…',
    wealth_replay: '💰 Replaying wealth ladder…',
    heartbeat: '⟳ Processing…',
    finalizing: '🛑 Closing open positions…',
  }
  // Live elapsed/ETA timer — updates every second so the user sees motion
  const [now, setNow] = useState(Date.now())
  useEffect(() => {
    const id = setInterval(() => setNow(Date.now()), 1000)
    return () => clearInterval(id)
  }, [])
  const elapsedMs = startedAt ? now - startedAt : 0
  const etaMs = (startedAt && pct > 5 && pct < 100)
    ? Math.max(0, (elapsedMs / pct) * (100 - pct))
    : 0
  const fmtTime = (ms: number) => {
    const s = Math.floor(ms / 1000)
    const m = Math.floor(s / 60)
    const r = s % 60
    return m > 0 ? `${m}m ${r}s` : `${r}s`
  }
  const wr = liveStats && (liveStats.wins + liveStats.losses) > 0
    ? (liveStats.wins / (liveStats.wins + liveStats.losses) * 100)
    : null
  return (
    <div style={{
      background: `linear-gradient(135deg, ${T.bgPanel} 0%, ${T.bgDeep} 100%)`,
      border: `1px solid ${T.gold}55`, borderRadius: 14,
      padding: '16px 22px', marginBottom: 18,
      boxShadow: `0 0 24px ${T.gold}22, inset 0 1px 0 ${T.gold}14`,
      animation: 'glowPulse 2.4s ease-in-out infinite',
      position: 'relative', overflow: 'hidden',
    }}>
      {/* Subtle scanlines top accent */}
      <div style={{
        position: 'absolute', top: 0, left: 0, right: 0, height: 2,
        background: `linear-gradient(90deg, transparent, ${T.gold}, transparent)`,
        opacity: 0.6,
      }} />
      <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 10 }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
          <span style={{
            width: 8, height: 8, borderRadius: '50%', background: T.gold,
            boxShadow: `0 0 8px ${T.gold}`,
            animation: 'pulse 1.4s ease-in-out infinite',
          }} />
          <span style={{
            fontSize: 11, color: T.gold, fontWeight: 800, letterSpacing: '0.6px',
            textTransform: 'uppercase' as const,
          }}>
            {phaseLabel[phase] || message || '⟳ Running…'}
          </span>
        </div>
        <span style={{
          fontSize: 16, color: T.gold, fontWeight: 800, fontFamily: T.font,
          textShadow: `0 0 8px ${T.gold}66`,
        }}>{pct}%</span>
      </div>
      <div style={{
        background: T.bgDeep, borderRadius: 4, height: 6, overflow: 'hidden',
        border: `1px solid ${T.border}`,
      }}>
        <div style={{
          height: '100%', borderRadius: 4, transition: 'width 0.4s ease',
          width: `${pct}%`,
          background: `linear-gradient(90deg, ${T.gold}, ${T.amber}, ${T.gold})`,
          backgroundSize: '200% 100%',
          animation: 'shimmer 2s linear infinite',
          boxShadow: `0 0 10px ${T.gold}66`,
        }} />
      </div>
      {/* Time row */}
      <div style={{
        display: 'flex', justifyContent: 'space-between', alignItems: 'center',
        marginTop: 10, paddingBottom: (signals > 0 || trades > 0 || liveStats) ? 10 : 0,
        borderBottom: (signals > 0 || trades > 0 || liveStats) ? `1px solid ${T.borderSoft}` : 'none',
        fontSize: 9, color: T.dim, fontFamily: T.font,
      }}>
        <span style={{ letterSpacing: '0.4px' }}>
          <span style={{ color: T.dim, fontWeight: 700 }}>⏱ ELAPSED</span>
          {' '}<span style={{ color: T.cyan, fontWeight: 700, fontSize: 10 }}>
            {startedAt ? fmtTime(elapsedMs) : '—'}
          </span>
        </span>
        {/* Heartbeat — shows that data is flowing. If stale (>10s) it goes
            amber so the user can see if the SSE/poll has stalled. */}
        {lastPollAt && (() => {
          const ageSec = Math.floor((Date.now() - lastPollAt) / 1000)
          const stale = ageSec > 10
          return (
            <span style={{
              display: 'flex', alignItems: 'center', gap: 6,
              fontSize: 9, color: stale ? T.amber : T.green,
              letterSpacing: '0.3px', fontWeight: 700,
            }}>
              <span style={{
                width: 6, height: 6, borderRadius: '50%',
                background: stale ? T.amber : T.green,
                boxShadow: `0 0 6px ${stale ? T.amber : T.green}`,
                animation: stale ? 'none' : 'pulse 1.4s ease-in-out infinite',
              }} />
              {stale ? `STALE ${ageSec}s` : `LIVE · ${ageSec}s`}
            </span>
          )
        })()}
        <span style={{ letterSpacing: '0.4px' }}>
          {etaMs > 0
            ? (<><span style={{ color: T.dim, fontWeight: 700 }}>⌛ ETA</span>
               {' '}<span style={{ color: T.amber, fontWeight: 700, fontSize: 10 }}>{fmtTime(etaMs)}</span></>)
            : (<span style={{ opacity: 0.5 }}>⌛ ETA —</span>)
          }
        </span>
      </div>
      {/* Live stats row */}
      {(signals > 0 || trades > 0 || liveStats) && (
        <div style={{
          display: 'grid', gridTemplateColumns: 'repeat(6, 1fr)', gap: 10, marginTop: 10,
        }}>
          {[
            { label: 'SIGNALS',  value: signals.toLocaleString(), color: T.cyan,
              hint: 'Scanner setups detected' },
            { label: 'OPENED',   value: trades.toLocaleString(),  color: T.amber,
              hint: 'BUY orders submitted' },
            { label: 'CLOSED',   value: (liveStats?.closed ?? 0).toLocaleString(), color: T.green,
              hint: 'Trades fully exited' },
            { label: 'WR',       value: wr != null ? wr.toFixed(1) + '%' : '—',
              color: wr != null ? wrColor(wr) : T.dim, hint: 'Of closed trades' },
            { label: 'NET P/L',  value: liveStats ? fmt$(liveStats.net_pnl) : '—',
              color: liveStats ? pnlColor(liveStats.net_pnl) : T.dim, hint: 'Realized only' },
            { label: 'WALLET',   value: liveStats ? fmtMoney(liveStats.current_capital) : '—',
              color: T.gold, hint: 'Current capital' },
          ].map(s => (
            <div key={s.label} title={s.hint} style={{
              padding: '6px 8px', borderRadius: 6,
              background: T.bgDeep, border: `1px solid ${T.border}`,
              textAlign: 'center',
            }}>
              <div style={{
                fontSize: 7, color: T.dim, letterSpacing: '0.8px',
                fontWeight: 700, marginBottom: 2,
              }}>{s.label}</div>
              <div style={{
                fontSize: 11, color: s.color, fontWeight: 800, fontFamily: T.font,
              }}>{s.value}</div>
            </div>
          ))}
        </div>
      )}
    </div>
  )
}

// ─── Completion Banner ───────────────────────────────────────────────────────
// Big, obvious banner so the user immediately sees the run finished.
// Includes elapsed runtime and quick actions (jump to summary, export HTML).
// When `cached=true`, the banner is rendered for a result that was loaded
// from `/api/paper-sim/result` on page mount (i.e. the user navigated back
// to a previous run) — so we soften the "JUST FINISHED!" framing into a
// "📊 Last Run" review, and show ran_at as a relative time.
function CompletionBanner({ result, elapsedMs, cached }: {
  result: SimResult; elapsedMs: number; cached: boolean
}) {
  const h = result.headline
  const cfg = result.config
  const fmtElapsed = (ms: number) => {
    const s = Math.floor(ms / 1000)
    const m = Math.floor(s / 60)
    const r = s % 60
    return m > 0 ? `${m}m ${r}s` : `${r}s`
  }
  const fmtAgo = (iso: string | undefined) => {
    if (!iso) return ''
    try {
      const ms = Date.now() - new Date(iso).getTime()
      if (!isFinite(ms) || ms < 0) return ''
      const s = Math.floor(ms / 1000)
      if (s < 60)         return `${s}s ago`
      const m = Math.floor(s / 60)
      if (m < 60)         return `${m}m ago`
      const hr = Math.floor(m / 60)
      if (hr < 24)        return `${hr}h ago`
      const d = Math.floor(hr / 24)
      return `${d}d ago`
    } catch { return '' }
  }
  const profitable = h.net_pnl >= 0
  const headlineColor = profitable ? T.green : T.red
  const title = cached
    ? '📊 LAST SIMULATION RESULT'
    : (profitable ? '🎉 SIMULATION COMPLETE' : '⚠ SIMULATION COMPLETE')
  const subTitle = cached
    ? (result.ran_at ? fmtAgo(result.ran_at) : '')
    : `⏱ ${fmtElapsed(elapsedMs)}`
  return (
    <div data-section="completion-banner" style={{
      padding: '18px 24px', marginBottom: 16, borderRadius: 12,
      background: `linear-gradient(135deg, ${headlineColor}14 0%, ${T.bgPanel} 100%)`,
      border: `2px solid ${headlineColor}77`,
      boxShadow: `0 0 24px ${headlineColor}33`,
      display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 16,
    }}>
      <div style={{ flex: 1 }}>
        <div style={{
          fontSize: 16, fontWeight: 800, color: headlineColor, letterSpacing: '0.5px',
          marginBottom: 6, display: 'flex', alignItems: 'center', gap: 10,
        }}>
          {title}
          {subTitle && (
            <span style={{ fontSize: 11, fontWeight: 600, color: T.dim, marginLeft: 6 }}>
              {subTitle}
            </span>
          )}
          {cached && (
            <span style={{
              fontSize: 9, padding: '2px 8px', borderRadius: 4,
              background: T.gold + '22', border: `1px solid ${T.gold}44`,
              color: T.gold, fontWeight: 700, letterSpacing: '0.5px',
            }}>CACHED</span>
          )}
        </div>
        <div style={{ fontSize: 11, color: T.muted, lineHeight: 1.6 }}>
          <span style={{ color: T.cyan, fontWeight: 700 }}>{cfg.instrument}</span>
          {' · '}{cfg.start_date} → {cfg.end_date}
          {' · '}{cfg.strategies_count} strategies
          {' · '}<span style={{ color: T.gold }}>{cfg.sim_mode}</span> mode
          {' · '}{cfg.session_filter.replace('_', ' ')}
        </div>
        <div style={{ display: 'flex', gap: 16, marginTop: 8, fontSize: 11 }}>
          <span><b style={{ color: T.txt }}>{h.total_trades}</b> <span style={{ color: T.dim }}>trades</span></span>
          <span><b style={{ color: wrColor(h.win_rate_pct) }}>{h.win_rate_pct.toFixed(1)}%</b> <span style={{ color: T.dim }}>WR</span></span>
          <span><b style={{ color: pnlColor(h.net_pnl) }}>{fmt$(h.net_pnl)}</b> <span style={{ color: T.dim }}>net</span></span>
          <span><b style={{ color: h.profit_factor >= 2 ? T.green : T.amber }}>{h.profit_factor.toFixed(2)}x</b> <span style={{ color: T.dim }}>PF</span></span>
        </div>
        {/* Wealth ladder progress — show what the user actually achieved */}
        {result.wealth_ladder && result.wealth_ladder.final_capital > 0 && (
          <div style={{
            marginTop: 10, padding: '8px 12px', borderRadius: 6,
            background: T.bgDeep, border: `1px solid ${T.border}`,
            fontSize: 10, color: T.muted,
          }}>
            <span style={{ color: T.dim }}>Started </span>
            <b style={{ color: T.txt }}>${cfg.capital.toLocaleString()}</b>
            <span style={{ color: T.dim }}> → ended </span>
            <b style={{ color: pnlColor(h.net_pnl), fontSize: 13 }}>
              ${(cfg.capital + (h.net_pnl || 0)).toLocaleString(undefined, { maximumFractionDigits: 0 })}
            </b>
            <span style={{ color: T.dim }}> ({h.net_pnl >= 0 ? '+' : ''}{(((h.net_pnl || 0) / cfg.capital) * 100).toFixed(1)}% in {Math.round((new Date(cfg.end_date).getTime() - new Date(cfg.start_date).getTime()) / (1000 * 60 * 60 * 24 * 30))} mo)</span>
            {(result.wealth_ladder as any).final_week && (
              <>
                <span style={{ color: T.dim }}> · Wealth: </span>
                <b style={{ color: T.gold }}>W{(result.wealth_ladder as any).final_week} {(result.wealth_ladder as any).final_phase || ''}</b>
              </>
            )}
          </div>
        )}
      </div>
      <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
        <button type="button"
          onClick={() => window.open('/api/paper-sim/export.html', '_blank')}
          style={{
            padding: '10px 16px', borderRadius: 8, fontSize: 11, fontWeight: 700,
            cursor: 'pointer', fontFamily: T.font,
            border: `1px solid ${T.cyan}77`, background: T.cyan + '22', color: T.cyan,
          }}>
          📤 Export HTML Report
        </button>
        <button type="button"
          onClick={() => {
            const el = document.querySelector('[data-section="run-summary"]') as HTMLElement
            if (el) el.scrollIntoView({ behavior: 'smooth', block: 'start' })
          }}
          style={{
            padding: '8px 16px', borderRadius: 8, fontSize: 11, fontWeight: 700,
            cursor: 'pointer', fontFamily: T.font,
            border: `1px solid ${T.gold}55`, background: T.gold + '14', color: T.gold,
          }}>
          📊 Jump to Summary
        </button>
      </div>
    </div>
  )
}

// ─── Headline Stats ───────────────────────────────────────────────────────────
function HeadlineStats({ h }: { h: Headline }) {
  const cards = [
    { label: 'TOTAL TRADES', value: h.total_trades.toLocaleString(), color: T.txt },
    { label: 'WIN RATE', value: `${h.win_rate_pct.toFixed(1)}%`, color: wrColor(h.win_rate_pct) },
    { label: 'NET P/L', value: fmt$(h.net_pnl), color: pnlColor(h.net_pnl) },
    { label: 'PROFIT FACTOR', value: h.profit_factor.toFixed(2) + 'x', color: h.profit_factor >= 2 ? T.green : T.amber },
    { label: 'AVG WIN', value: fmt$(h.avg_win_dollar), color: T.green },
    { label: 'AVG LOSS', value: fmt$(h.avg_loss_dollar), color: T.red },
  ]
  return (
    <div style={{ display: 'grid', gridTemplateColumns: 'repeat(6, 1fr)', gap: 10, marginBottom: 16 }}>
      {cards.map(c => (
        <div key={c.label} style={{
          background: `linear-gradient(135deg, ${c.color}10 0%, ${T.bgDeep} 100%)`,
          border: `1px solid ${c.color}33`, borderRadius: 10,
          padding: '14px 12px', textAlign: 'center',
          position: 'relative', overflow: 'hidden',
          transition: 'transform 0.15s ease, box-shadow 0.15s ease',
        }}>
          {/* Top accent bar */}
          <div style={{
            position: 'absolute', top: 0, left: 0, right: 0, height: 2,
            background: c.color, opacity: 0.6,
          }} />
          <div style={{
            fontSize: 20, fontWeight: 800, color: c.color, marginBottom: 6,
            fontFamily: T.font, letterSpacing: '-0.3px',
          }}>{c.value}</div>
          <div style={{
            fontSize: 8, color: T.dim, letterSpacing: '1px',
            fontWeight: 700, textTransform: 'uppercase' as const,
          }}>{c.label}</div>
        </div>
      ))}
    </div>
  )
}

// ─── Survival Audit ───────────────────────────────────────────────────────────
function SurvivalAudit({ rs, startCapital }: { rs: RichStats; startCapital: number }) {
  const survived = rs.neg_episodes === 0
  const cards = [
    { label: 'PEAK CAPITAL', value: fmt$(rs.peak_capital), color: T.green, hint: rs.peak_when || '' },
    { label: 'TROUGH', value: fmt$(rs.trough_capital), color: pnlColor(rs.trough_capital), hint: rs.trough_when || '' },
    { label: 'MAX DRAWDOWN', value: fmt$(-rs.max_drawdown_dollar), color: T.red, hint: `${rs.max_drawdown_pct.toFixed(1)}% of peak` },
    { label: 'WIN/LOSS DAYS', value: `${rs.days_positive}/${rs.days_negative}`, color: T.muted, hint: `${rs.days_traded} trading days` },
    { label: 'MAX RED STREAK', value: `${rs.max_loss_streak_days}d`, color: rs.max_loss_streak_days > 3 ? T.red : T.muted, hint: `Longest run of losing days` },
    { label: 'EXPECTANCY', value: fmt$(rs.expectancy), color: pnlColor(rs.expectancy), hint: 'Avg P/L per trade' },
  ]
  return (
    <div style={{ marginBottom: 16 }}>
      <div style={{
        padding: '10px 16px', borderRadius: 10, marginBottom: 10,
        background: survived ? T.green + '0c' : T.red + '0c',
        border: `1px solid ${survived ? T.green + '44' : T.red + '44'}`,
        color: survived ? T.green : T.red,
        fontSize: 11, fontWeight: 700, letterSpacing: '0.3px',
      }}>
        {survived
          ? `🛡 SURVIVED — Account never went negative. Started at $${startCapital.toLocaleString()}, troughed at ${fmt$(rs.trough_capital)} (${rs.trough_when || 'n/a'}).`
          : `⚠ BLOWUP RISK — Account went negative ${rs.neg_episodes} time(s). Trough: ${fmt$(rs.trough_capital)} on ${rs.trough_when}. Increase starting capital or tighten stops.`}
      </div>
      <div style={{ display: 'grid', gridTemplateColumns: 'repeat(6, 1fr)', gap: 10 }}>
        {cards.map(c => (
          <div key={c.label} title={c.hint}
            style={{
              background: T.bgPanel, border: `1px solid ${T.border}`, borderRadius: 10,
              padding: '12px 14px', textAlign: 'center',
            }}>
            <div style={{ fontSize: 16, fontWeight: 800, color: c.color, marginBottom: 4 }}>{c.value}</div>
            <div style={{ fontSize: 8, color: T.dim, letterSpacing: '0.8px' }}>{c.label}</div>
            {c.hint && <div style={{ fontSize: 7, color: T.dim + '99', marginTop: 3 }}>{c.hint}</div>}
          </div>
        ))}
      </div>
    </div>
  )
}

// ─── Run Summary Panel (Status + Goals + Export) ──────────────────────────────
function RunSummaryPanel({ result }: { result: SimResult }) {
  const h = result.headline
  const wl = result.wealth_ladder
  const cfg = result.config
  const goalReached = wl.goal_reached
  const finalCap = wl.final_capital || cfg.capital
  const totalValue = finalCap + (wl.total_withdrawn || 0)
  const growthMult = totalValue / cfg.capital
  const goalPct = wl.goal_capital > 0 ? Math.min(100, (totalValue / wl.goal_capital) * 100) : 0

  const exportHtml = () => {
    window.open('/api/paper-sim/export.html', '_blank')
  }

  // Headline summary line — what the user sees first
  let verdict: { icon: string; text: string; color: string }
  if (h.total_trades === 0) {
    verdict = { icon: '⚠', text: 'No trades fired', color: T.amber }
  } else if (h.win_rate_pct >= 75 && h.net_pnl > 0) {
    verdict = { icon: '🏆', text: 'Elite performance', color: T.green }
  } else if (h.win_rate_pct >= 60 && h.net_pnl > 0) {
    verdict = { icon: '✅', text: 'Solid performance', color: T.green }
  } else if (h.net_pnl > 0) {
    verdict = { icon: '🟡', text: 'Profitable but inconsistent', color: T.amber }
  } else {
    verdict = { icon: '⚠', text: 'Net loss — review filters / regime', color: T.red }
  }

  return (
    <div data-section="run-summary" style={{
      background: `linear-gradient(135deg, ${T.bgPanel}, ${T.bgDeep})`,
      border: `1px solid ${goalReached ? T.green + '44' : T.border}`,
      borderRadius: 12, padding: '16px 22px', marginBottom: 16,
    }}>
      <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 12 }}>
        <div>
          <div style={{ fontSize: 13, fontWeight: 800, color: T.gold, letterSpacing: '0.5px' }}>
            📊 RUN SUMMARY · {result.config.instrument} · {cfg.start_date} → {cfg.end_date}
          </div>
          <div style={{ fontSize: 10, color: T.dim, marginTop: 4 }}>
            Started ${cfg.capital.toLocaleString()} · Wealth Model {cfg.wealth_model} ·{' '}
            {cfg.strategies_count} strategies · Mode: {cfg.sim_mode}
          </div>
        </div>
        <button type="button" onClick={exportHtml}
          style={{
            padding: '8px 18px', borderRadius: 8, fontSize: 11, fontWeight: 700,
            fontFamily: T.font, cursor: 'pointer', letterSpacing: '0.3px',
            border: `1px solid ${T.cyan}55`, background: T.cyan + '14', color: T.cyan,
          }}>
          📤 Export HTML Report
        </button>
      </div>

      {/* Verdict */}
      <div style={{
        padding: '12px 16px', borderRadius: 8, marginBottom: 12,
        background: verdict.color + '14', border: `1px solid ${verdict.color}33`,
        fontSize: 12, fontWeight: 700, color: verdict.color,
        display: 'flex', alignItems: 'center', gap: 10,
      }}>
        <span style={{ fontSize: 20 }}>{verdict.icon}</span>
        <span>{verdict.text}</span>
        <span style={{ marginLeft: 'auto', fontSize: 11, color: T.dim, fontWeight: 400 }}>
          {h.total_trades} trades · {h.win_rate_pct.toFixed(1)}% WR · {fmt$(h.net_pnl)} net
        </span>
      </div>

      {/* Wealth progression cards */}
      <div style={{ display: 'grid', gridTemplateColumns: 'repeat(4, 1fr)', gap: 10 }}>
        <div style={{ background: T.bgDeep, border: `1px solid ${T.border}`, borderRadius: 8, padding: '10px 14px' }}>
          <div style={{ fontSize: 8, color: T.dim, letterSpacing: '0.5px' }}>FINAL TRADING CAPITAL</div>
          <div style={{ fontSize: 16, fontWeight: 800, color: T.txt, marginTop: 4 }}>
            ${finalCap.toLocaleString(undefined, { maximumFractionDigits: 0 })}
          </div>
          {(wl as any).final_week && (wl as any).final_phase && (
            <div style={{ fontSize: 8, color: T.dim, marginTop: 3 }}>
              W{(wl as any).final_week} · {(wl as any).final_phase}
            </div>
          )}
        </div>
        <div style={{ background: T.bgDeep, border: `1px solid ${T.border}`, borderRadius: 8, padding: '10px 14px' }}>
          <div style={{ fontSize: 8, color: T.dim, letterSpacing: '0.5px' }}>CASH WITHDRAWN</div>
          <div style={{ fontSize: 16, fontWeight: 800, color: T.cyan, marginTop: 4 }}>
            ${(wl.total_withdrawn || 0).toLocaleString(undefined, { maximumFractionDigits: 0 })}
          </div>
          <div style={{ fontSize: 8, color: T.dim, marginTop: 3 }}>per the wealth plan</div>
        </div>
        <div style={{ background: T.bgDeep, border: `1px solid ${T.border}`, borderRadius: 8, padding: '10px 14px' }}>
          <div style={{ fontSize: 8, color: T.dim, letterSpacing: '0.5px' }}>TOTAL WEALTH VALUE</div>
          <div style={{ fontSize: 16, fontWeight: 800, color: pnlColor(totalValue - cfg.capital), marginTop: 4 }}>
            ${totalValue.toLocaleString(undefined, { maximumFractionDigits: 0 })}
          </div>
          <div style={{ fontSize: 8, color: T.dim, marginTop: 3 }}>{growthMult.toFixed(1)}× growth</div>
        </div>
        <div style={{ background: T.bgDeep, border: `1px solid ${T.border}`, borderRadius: 8, padding: '10px 14px' }}>
          <div style={{ fontSize: 8, color: T.dim, letterSpacing: '0.5px' }}>GOAL PROGRESS</div>
          <div style={{ fontSize: 16, fontWeight: 800, color: goalReached ? T.green : T.amber, marginTop: 4 }}>
            {goalPct.toFixed(1)}%
          </div>
          <div style={{ fontSize: 8, color: T.dim, marginTop: 3 }}>
            of ${wl.goal_capital.toLocaleString(undefined, { maximumFractionDigits: 0 })}
          </div>
        </div>
      </div>
    </div>
  )
}

// ─── Wealth Ladder Goal ───────────────────────────────────────────────────────
function WealthLadderGoal({ ladder }: { ladder: WealthLadder }) {
  const goalColor = ladder.goal_reached ? T.green : T.red
  const goalIcon  = ladder.goal_reached ? '🏆' : '⚠'

  return (
    <div style={{
      background: `linear-gradient(135deg, ${T.bgPanel}, ${T.bgDeep})`,
      border: `1px solid ${ladder.goal_reached ? T.green + '44' : T.border}`,
      borderRadius: 12, padding: '16px 20px', marginBottom: 16,
      boxShadow: ladder.goal_reached ? `0 0 20px ${T.green}12` : 'none',
    }}>
      {/* Header */}
      <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 14 }}>
        <div>
          <div style={{ fontSize: 12, fontWeight: 800, color: T.gold, letterSpacing: '0.5px' }}>
            💰 WEALTH LADDER GOAL — {ladder.model}
          </div>
          <div style={{ fontSize: 10, color: T.dim, marginTop: 2 }}>
            ${ladder.starting_capital.toLocaleString()} → ${ladder.goal_capital.toLocaleString()}
          </div>
        </div>
        <div style={{
          padding: '8px 16px', borderRadius: 10,
          background: goalColor + '18', border: `1px solid ${goalColor}44`,
          textAlign: 'center',
        }}>
          <div style={{ fontSize: 20 }}>{goalIcon}</div>
          <div style={{ fontSize: 10, fontWeight: 800, color: goalColor }}>
            {ladder.goal_reached
              ? `REACHED in ${ladder.weeks_to_goal} weeks`
              : `NOT REACHED — $${ladder.final_capital.toLocaleString()}`}
          </div>
          {ladder.goal_reached && (
            <div style={{ fontSize: 9, color: T.dim }}>
              {ladder.total_trades_to_goal} trades total
            </div>
          )}
        </div>
      </div>

      {/* Ladder rungs */}
      {ladder.rungs.length > 0 ? (
        <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
          {ladder.rungs.map(rung => {
            const pct = rung.t3 > rung.start
              ? Math.min(100, ((rung.capital_at_end - rung.start) / (rung.t3 - rung.start)) * 100)
              : 0
            const done = rung.reached_t3
            const color = done ? T.green : pct > 0 ? T.gold : T.dim
            return (
              <div key={rung.week} style={{ display: 'grid', gridTemplateColumns: '40px 1fr 80px 60px', gap: 8, alignItems: 'center' }}>
                <span style={{ fontSize: 9, color: T.dim, textAlign: 'right' }}>W{rung.week}</span>
                <div style={{ background: T.bgDeep, borderRadius: 4, height: 10, overflow: 'hidden' }}>
                  <div style={{
                    height: '100%', borderRadius: 4,
                    width: `${done ? 100 : pct}%`,
                    background: done
                      ? `linear-gradient(90deg, ${T.green}88, ${T.green})`
                      : pct > 0
                        ? `linear-gradient(90deg, ${T.gold}88, ${T.gold})`
                        : T.border,
                    transition: 'width 0.5s ease',
                  }} />
                </div>
                <span style={{ fontSize: 9, color, textAlign: 'right' }}>
                  {done ? `✅ $${rung.t3.toLocaleString()}` : `$${rung.capital_at_end.toLocaleString()}`}
                </span>
                <span style={{ fontSize: 8, color: T.dim }}>
                  {rung.trades_taken > 0 ? `${rung.trades_taken}t` : ''}
                </span>
              </div>
            )
          })}
        </div>
      ) : (
        <div style={{ fontSize: 10, color: T.dim, textAlign: 'center', padding: '20px 0' }}>
          {ladder.flow === 'incomplete'
            ? '⚠ Simulation did not complete the wealth ladder — check pitfalls below'
            : 'No ladder data available'}
        </div>
      )}
    </div>
  )
}

// ─── Strategy Breakdown Table ─────────────────────────────────────────────────
function StrategyBreakdown({ rows }: { rows: StrategyRow[] }) {
  if (!rows.length) return null
  return (
    <div style={{
      background: T.bgPanel, border: `1px solid ${T.border}`,
      borderRadius: 12, padding: '14px 20px', marginBottom: 16,
    }}>
      <div style={{ fontSize: 11, fontWeight: 800, color: T.gold, marginBottom: 12, letterSpacing: '0.5px' }}>
        📊 BY STRATEGY — sorted by Score
      </div>
      <div style={{ overflowX: 'auto' }}>
        <table style={{ width: '100%', borderCollapse: 'collapse', fontFamily: T.font }}>
          <thead>
            <tr style={{ borderBottom: `1px solid ${T.border}` }}>
              {['Strategy', 'Engine', 'Trades', 'WR%', 'PF', 'Expectancy', 'Best/Worst', 'BigW%', 'RTH%', 'Total P&L', 'Score', 'Grade'].map(h => (
                <th key={h} style={{ padding: '6px 8px', fontSize: 8, color: T.dim, textAlign: h === 'Strategy' ? 'left' : 'right', letterSpacing: '0.5px', fontWeight: 600 }}>{h}</th>
              ))}
            </tr>
          </thead>
          <tbody>
            {rows.map(r => {
              const grade = r.grade || '—'
              const score = r.score ?? 0
              const gradeColor = score >= 70 ? T.green : score >= 50 ? T.amber : T.red
              return (
              <tr key={r.strategy_id} style={{ borderBottom: `1px solid ${T.border}22` }}>
                <td style={{ padding: '7px 8px', fontSize: 11, color: T.txt, fontWeight: 700 }}>{r.label}</td>
                <td style={{ padding: '7px 8px', fontSize: 9, color: r.engine === 'bypass' ? T.amber : T.cyan, textAlign: 'right' }}>{r.engine}</td>
                <td style={{ padding: '7px 8px', fontSize: 11, color: T.muted, textAlign: 'right' }}>
                  {r.trades}
                  <div style={{ fontSize: 8, color: T.dim }}>{r.wins}w / {r.losses ?? r.trades - r.wins}l</div>
                </td>
                <td style={{ padding: '7px 8px', fontSize: 12, fontWeight: 800, color: wrColor(r.win_rate_pct), textAlign: 'right' }}>
                  {r.win_rate_pct.toFixed(1)}%
                  <div style={{ fontSize: 8, color: T.dim, fontWeight: 400 }}>mined {r.mined_wr_pct.toFixed(0)}%</div>
                </td>
                <td style={{ padding: '7px 8px', fontSize: 11, textAlign: 'right',
                  color: (r.profit_factor ?? 0) >= 2 ? T.green : (r.profit_factor ?? 0) >= 1 ? T.amber : T.red, fontWeight: 700 }}>
                  {(r.profit_factor ?? 0).toFixed(2)}x
                </td>
                <td style={{ padding: '7px 8px', fontSize: 11, textAlign: 'right', color: pnlColor(r.expectancy ?? 0), fontWeight: 700 }}>
                  {fmt$(r.expectancy ?? 0)}
                </td>
                <td style={{ padding: '7px 8px', fontSize: 9, textAlign: 'right' }}>
                  <span style={{ color: T.green }}>{fmt$(r.best_trade ?? 0)}</span>
                  <div><span style={{ color: T.red }}>{fmt$(r.worst_trade ?? 0)}</span></div>
                </td>
                <td style={{ padding: '7px 8px', fontSize: 10, textAlign: 'right', color: T.cyan }}>
                  {(r.big_win_pct ?? 0).toFixed(0)}%
                  <div style={{ fontSize: 8, color: T.dim }}>{r.big_wins ?? 0}/{r.big_losses ?? 0}</div>
                </td>
                <td style={{ padding: '7px 8px', fontSize: 10, color: T.muted, textAlign: 'right' }}>
                  {(r.rth_pct ?? 0).toFixed(0)}%
                </td>
                <td style={{ padding: '7px 8px', fontSize: 12, fontWeight: 800, textAlign: 'right', color: pnlColor(r.total_pnl) }}>{fmt$(r.total_pnl)}</td>
                <td style={{ padding: '7px 8px', fontSize: 11, textAlign: 'right', color: gradeColor, fontWeight: 700 }}>
                  {score.toFixed(0)}
                </td>
                <td style={{ padding: '7px 8px', fontSize: 14, textAlign: 'center', fontWeight: 800, color: gradeColor }}>{grade}</td>
              </tr>
            )})}
          </tbody>
        </table>
        {/* Footer hint */}
        <div style={{ fontSize: 8, color: T.dim, marginTop: 8, lineHeight: 1.5 }}>
          PF = profit factor (gross wins / gross losses). Expectancy = avg P/L per trade.
          BigW% = % of wins ≥ 2× avg winner. BigW/BigL count = big-winner / big-loser counts.
          RTH% = trades closed during 09:30-16:00 ET. Score (0-100) weights WR (40%), PF (30%), expectancy (30%).
          Grades: A+ ≥ 80, A ≥ 70, B ≥ 60, C ≥ 50, D ≥ 40, F &lt; 40.
        </div>
      </div>
    </div>
  )
}

// ─── Session Breakdown ────────────────────────────────────────────────────────
function SessionBreakdown({ rows }: { rows: SessionRow[] }) {
  if (!rows.length) return null
  return (
    <div style={{
      background: T.bgPanel, border: `1px solid ${T.border}`,
      borderRadius: 12, padding: '14px 20px', marginBottom: 16,
    }}>
      <div style={{ fontSize: 11, fontWeight: 800, color: T.gold, marginBottom: 12, letterSpacing: '0.5px' }}>
        🕐 BY SESSION
      </div>
      <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
        {rows.map(r => {
          const verdictColor = r.verdict === 'strong' ? T.green : r.verdict === 'weak' ? T.red : T.amber
          const verdictIcon  = r.verdict === 'strong' ? '✅' : r.verdict === 'weak' ? '⚠️' : '🟡'
          return (
            <div key={r.session} style={{
              display: 'grid', gridTemplateColumns: '1fr 80px 80px 100px 60px',
              alignItems: 'center', gap: 12,
              padding: '10px 14px', borderRadius: 8,
              background: T.bgDeep, border: `1px solid ${T.border}`,
            }}>
              <span style={{ fontSize: 11, color: T.txt, fontWeight: 700 }}>{r.session}</span>
              <span style={{ fontSize: 11, color: T.muted, textAlign: 'right' }}>{r.trades} trades</span>
              <span style={{ fontSize: 13, fontWeight: 800, color: wrColor(r.win_rate_pct), textAlign: 'right' }}>
                {r.win_rate_pct.toFixed(1)}%
              </span>
              <span style={{ fontSize: 12, fontWeight: 700, color: pnlColor(r.total_pnl), textAlign: 'right' }}>
                {fmt$(r.total_pnl)}
              </span>
              <span style={{ fontSize: 11, color: verdictColor, textAlign: 'right' }}>
                {verdictIcon} {r.verdict.toUpperCase()}
              </span>
            </div>
          )
        })}
      </div>
    </div>
  )
}

// ─── Equity Curve ─────────────────────────────────────────────────────────────
function EquityCurve({ points, startCapital, goalCapital }: {
  points: EquityPoint[]; startCapital: number; goalCapital: number
}) {
  if (!points.length) return null
  const W = 800, H = 160, PAD = 30
  const vals = points.map(p => p.capital)
  const minV = Math.min(startCapital * 0.9, ...vals)
  const maxV = Math.max(goalCapital * 1.05, ...vals)
  const scaleX = (i: number) => PAD + (i / (points.length - 1)) * (W - PAD * 2)
  const scaleY = (v: number) => H - PAD - ((v - minV) / (maxV - minV)) * (H - PAD * 2)

  const pathD = points.map((p, i) => `${i === 0 ? 'M' : 'L'} ${scaleX(i).toFixed(1)} ${scaleY(p.capital).toFixed(1)}`).join(' ')
  const areaD = `${pathD} L ${scaleX(points.length - 1).toFixed(1)} ${H - PAD} L ${PAD} ${H - PAD} Z`

  const goalY = scaleY(goalCapital)
  const startY = scaleY(startCapital)
  const lastCapital = vals[vals.length - 1]
  const reachedGoal = lastCapital >= goalCapital

  return (
    <div style={{
      background: T.bgPanel, border: `1px solid ${T.border}`,
      borderRadius: 12, padding: '14px 20px', marginBottom: 16,
    }}>
      <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 10 }}>
        <div style={{ fontSize: 11, fontWeight: 800, color: T.gold, letterSpacing: '0.5px' }}>📈 EQUITY CURVE</div>
        <div style={{ display: 'flex', gap: 16, fontSize: 9, color: T.dim }}>
          <span>Start: <span style={{ color: T.muted }}>${startCapital.toLocaleString()}</span></span>
          <span>End: <span style={{ color: pnlColor(lastCapital - startCapital) }}>${lastCapital.toLocaleString()}</span></span>
          <span>Goal: <span style={{ color: reachedGoal ? T.green : T.dim }}>${goalCapital.toLocaleString()}</span></span>
        </div>
      </div>
      <svg width="100%" viewBox={`0 0 ${W} ${H}`} style={{ display: 'block' }}>
        {/* Goal line */}
        <line x1={PAD} y1={goalY} x2={W - PAD} y2={goalY}
          stroke={T.green} strokeWidth={1} strokeDasharray="4 3" opacity={0.5} />
        <text x={W - PAD + 4} y={goalY + 4} fontSize={8} fill={T.green} opacity={0.7}>GOAL</text>
        {/* Start line */}
        <line x1={PAD} y1={startY} x2={W - PAD} y2={startY}
          stroke={T.dim} strokeWidth={1} strokeDasharray="2 3" opacity={0.4} />
        {/* Area fill */}
        <path d={areaD} fill={T.gold} opacity={0.06} />
        {/* Equity line */}
        <path d={pathD} fill="none" stroke={T.gold} strokeWidth={2}
          style={{ filter: `drop-shadow(0 0 4px ${T.gold}44)` }} />
        {/* End dot */}
        {points.length > 0 && (
          <circle cx={scaleX(points.length - 1)} cy={scaleY(lastCapital)} r={4}
            fill={reachedGoal ? T.green : T.gold}
            style={{ filter: `drop-shadow(0 0 6px ${reachedGoal ? T.green : T.gold})` }} />
        )}
      </svg>
    </div>
  )
}

// ─── Pitfalls Panel ───────────────────────────────────────────────────────────
function PitfallsPanel({ pitfalls }: { pitfalls: Pitfall[] }) {
  if (!pitfalls.length) return null
  const sevColor: Record<string, string> = {
    critical: T.red, warning: T.amber, info: T.cyan, success: T.green,
  }
  const sevIcon: Record<string, string> = {
    critical: '❌', warning: '⚠️', info: 'ℹ️', success: '✅',
  }
  return (
    <div style={{
      background: T.bgPanel, border: `1px solid ${T.border}`,
      borderRadius: 12, padding: '14px 20px', marginBottom: 16,
    }}>
      <div style={{ fontSize: 11, fontWeight: 800, color: T.gold, marginBottom: 12, letterSpacing: '0.5px' }}>
        🔍 PITFALLS & INSIGHTS
      </div>
      <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
        {pitfalls.map((p, i) => {
          const c = sevColor[p.severity] || T.muted
          return (
            <div key={i} style={{
              padding: '10px 14px', borderRadius: 8,
              background: c + '0c', border: `1px solid ${c}33`,
            }}>
              <div style={{ display: 'flex', gap: 8, alignItems: 'flex-start' }}>
                <span style={{ fontSize: 14, flexShrink: 0 }}>{sevIcon[p.severity] || '•'}</span>
                <div>
                  <div style={{ fontSize: 10, fontWeight: 700, color: c, marginBottom: 2 }}>
                    {p.area}
                  </div>
                  <div style={{ fontSize: 10, color: T.txt }}>{p.message}</div>
                  {p.suggestion && (
                    <div style={{ fontSize: 9, color: T.dim, marginTop: 4 }}>
                      → {p.suggestion}
                    </div>
                  )}
                </div>
              </div>
            </div>
          )
        })}
      </div>
    </div>
  )
}

// ─── Trade Log ────────────────────────────────────────────────────────────────
function TradeLog({ trades }: { trades: TradeLogRow[] }) {
  const [show, setShow] = useState(false)
  if (!trades.length) return null
  return (
    <div style={{
      background: T.bgPanel, border: `1px solid ${T.border}`,
      borderRadius: 12, padding: '14px 20px', marginBottom: 16,
    }}>
      <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: show ? 12 : 0 }}>
        <div style={{ fontSize: 11, fontWeight: 800, color: T.gold, letterSpacing: '0.5px' }}>
          📋 TRADE LOG ({trades.length} trades)
        </div>
        <button type="button" onClick={() => setShow(s => !s)}
          style={{ fontSize: 9, color: T.dim, background: 'transparent', border: `1px solid ${T.border}`, borderRadius: 4, padding: '3px 8px', cursor: 'pointer' }}>
          {show ? '▲ Hide' : '▼ Show'}
        </button>
      </div>
      {show && (
        <div style={{ overflowX: 'auto', maxHeight: 320, overflowY: 'auto' }}>
          <table style={{ width: '100%', borderCollapse: 'collapse', fontFamily: T.font }}>
            <thead>
              <tr style={{ borderBottom: `1px solid ${T.border}` }}>
                {['Date', 'Strategy', 'Dir', 'Entry', 'Exit', 'P&L%', 'P&L$', 'Reason', 'Session'].map(h => (
                  <th key={h} style={{ padding: '5px 8px', fontSize: 8, color: T.dim, textAlign: h === 'Date' || h === 'Strategy' || h === 'Session' ? 'left' : 'right', letterSpacing: '0.5px', fontWeight: 600, position: 'sticky', top: 0, background: T.bgPanel }}>{h}</th>
                ))}
              </tr>
            </thead>
            <tbody>
              {trades.map((t, i) => (
                <tr key={i} style={{ borderBottom: `1px solid ${T.border}18` }}>
                  <td style={{ padding: '5px 8px', fontSize: 10, color: T.dim }}>{t.date}</td>
                  <td style={{ padding: '5px 8px', fontSize: 10, color: T.muted }}>{t.strategy.replace('_MOVE_', ' ').replace('_CURL', ' CURL')}</td>
                  <td style={{ padding: '5px 8px', fontSize: 10, color: t.direction === 'CALL' ? T.green : T.red, textAlign: 'right' }}>{t.direction}</td>
                  <td style={{ padding: '5px 8px', fontSize: 10, color: T.muted, textAlign: 'right' }}>${t.entry_price.toFixed(2)}</td>
                  <td style={{ padding: '5px 8px', fontSize: 10, color: T.muted, textAlign: 'right' }}>${t.exit_price.toFixed(2)}</td>
                  <td style={{ padding: '5px 8px', fontSize: 10, fontWeight: 700, textAlign: 'right', color: pnlColor(t.pnl_pct) }}>{fmtPct(t.pnl_pct)}</td>
                  <td style={{ padding: '5px 8px', fontSize: 10, fontWeight: 700, textAlign: 'right', color: pnlColor(t.pnl_dollar) }}>{fmt$(t.pnl_dollar)}</td>
                  <td style={{ padding: '5px 8px', fontSize: 9, color: T.dim }}>{t.close_reason.replace('_', ' ')}</td>
                  <td style={{ padding: '5px 8px', fontSize: 9, color: T.dim }}>{t.session}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </div>
  )
}

// ─── Main Page ────────────────────────────────────────────────────────────────
export function PaperSimPage() {
  // ── Persist config in localStorage so it survives tab switches ───────────
  const _STORAGE_KEY = 'intellect_sim_config'
  const _loadSaved = (): Partial<SimConfig> => {
    try {
      const raw = localStorage.getItem(_STORAGE_KEY)
      const parsed = raw ? JSON.parse(raw) : {}
      // Strip out the legacy `auto_run` key — auto-run was removed in favour of
      // explicit ▶ RUN. Without this, browsers that already had auto_run=true
      // saved would still surface stale UI states even though the runtime
      // logic ignores it.
      if (parsed && 'auto_run' in parsed) {
        delete parsed.auto_run
        try { localStorage.setItem(_STORAGE_KEY, JSON.stringify(parsed)) } catch {}
      }
      // Migrate: if strategies contains '__none__' sentinel from a previous
      // deselect-all, reset to [] (all selected) for clean UX on reload.
      if (parsed && Array.isArray(parsed.strategies) && parsed.strategies.includes('__none__')) {
        parsed.strategies = []
        try { localStorage.setItem(_STORAGE_KEY, JSON.stringify(parsed)) } catch {}
      }
      // Migrate: if end_date is the old 1-month default, upgrade to 6-month
      if (parsed && parsed.end_date === '2025-01-31') {
        parsed.end_date = '2025-06-30'
        try { localStorage.setItem(_STORAGE_KEY, JSON.stringify(parsed)) } catch {}
      }
      return parsed
    } catch { return {} }
  }
  const saved = _loadSaved()

  const [cfg, setCfg] = useState<SimConfig>({
    start_date:       saved.start_date       ?? '2025-01-01',
    end_date:         saved.end_date         ?? '2025-06-30',
    capital:          saved.capital          ?? 5000,
    wealth_model:     saved.wealth_model     ?? 'WM235K',
    strategies:       saved.strategies       ?? [],
    session_filter:   saved.session_filter   ?? 'rth_afternoon',
    cooldown_minutes: saved.cooldown_minutes ?? 5,
    apply_veera:      saved.apply_veera      ?? true,
    min_win_rate_pct: saved.min_win_rate_pct ?? 55,
    instrument:       saved.instrument       ?? 'SPX',
    sim_mode:         saved.sim_mode         ?? 'normal',
  })

  // ── No auto-run ─────────────────────────────────────────────────────────
  // Auto-run was removed entirely after multiple instances of unexpected
  // sims kicking off (browser tab duplication inheriting localStorage,
  // post-reset re-trigger, etc.). The user wants explicit control: the
  // sim only ever starts when ▶ RUN SIMULATION is clicked. No surprises.

  const [availableStrategies, setAvailableStrategies] = useState<StrategyDef[]>([])
  const [runStatus, setRunStatus] = useState<RunStatus>('idle')
  const [progress, setProgress] = useState({ phase: 'idle', pct: 0, signals: 0, trades: 0, message: '' })
  const [result, setResult] = useState<SimResult | null>(null)
  // True when `result` was loaded from the cache on mount rather than from
  // a fresh run in this session. Drives the banner's "LAST RESULT" framing
  // and suppresses the chime / scroll-to / title-flash side-effects below.
  const [resultCached, setResultCached] = useState<boolean>(false)
  // Tracks whether the on-mount result fetch has completed. Auto-run waits
  // for this to flip to true before deciding to fire — otherwise a cached
  // result could be silently overwritten by a fresh run on tab re-entry.
  const [resultProbeDone, setResultProbeDone] = useState<boolean>(false)
  const [error, setError] = useState<string | null>(null)
  const sseRef = useRef<EventSource | null>(null)
  // Track when the run started — used by ProgressBar for elapsed/ETA display
  const [startedAt, setStartedAt] = useState<number | null>(null)
  // Live in-flight stats (polled from lifecycle DB during the run)
  const [liveStats, setLiveStats] = useState<{
    wins: number; losses: number; net_pnl: number; current_capital: number
    closed?: number; open_trades?: number
  } | null>(null)
  // Track last successful poll for a heartbeat indicator on the progress bar
  const [lastPollAt, setLastPollAt] = useState<number | null>(null)

  // Load active strategies from config.db on mount
  useEffect(() => {
    fetch('/api/paper-sim/strategies', { cache: 'no-store' })
      .then(r => r.json())
      .then(d => {
        if (d.strategies) setAvailableStrategies(d.strategies)
      })
      .catch(() => {
        // Fallback: use known strategies
        setAvailableStrategies([
          { id: 'es_5pt_sniper_put',  label: 'ES 5PT Sniper PUT',  scanner_ids: ['ES_5PT_MOVE_PUT'],  target_pct: 25, delta: 0.35, engine: 'veera_hl', mined_wr: 89.3, group: 'sniper', stop_pct: 15 },
          { id: 'es_5pt_sniper_call', label: 'ES 5PT Sniper CALL', scanner_ids: ['ES_5PT_MOVE_CALL'], target_pct: 20, delta: 0.35, engine: 'veera_hl', mined_wr: 91.2, group: 'sniper', stop_pct: 15 },
          { id: 'es_8pt_sniper_put',  label: 'ES 8PT Sniper PUT',  scanner_ids: ['ES_8PT_MOVE_PUT'],  target_pct: 35, delta: 0.35, engine: 'bypass',   mined_wr: 93.5, group: 'sniper', stop_pct: 15 },
          { id: 'es_8pt_sniper_call', label: 'ES 8PT Sniper CALL', scanner_ids: ['ES_8PT_MOVE_CALL'], target_pct: 35, delta: 0.35, engine: 'bypass',   mined_wr: 96.5, group: 'sniper', stop_pct: 15 },
          { id: 'es_512_curl',        label: 'ES 5/12 Curl',       scanner_ids: ['ES_512_CURL_CALL', 'ES_512_CURL_PUT'], target_pct: 20, delta: 0.35, engine: 'veera_hl', mined_wr: 79.2, group: 'curl', stop_pct: 15 },
          { id: 'spy_5pt_sniper_put', label: 'SPY 5PT Sniper PUT', scanner_ids: ['SPY_5PT_MOVE_PUT'], target_pct: 25, delta: 0.35, engine: 'veera_hl', mined_wr: 92.0, group: 'sniper', stop_pct: 15 },
          { id: 'spy_5pt_sniper_call','label': 'SPY 5PT Sniper CALL', scanner_ids: ['SPY_5PT_MOVE_CALL'], target_pct: 25, delta: 0.35, engine: 'veera_hl', mined_wr: 90.2, group: 'sniper', stop_pct: 15 },
          { id: 'rapid_scalper',      label: '⚡ HTF Scalper',   scanner_ids: ['RAPID_SCALPER_CALL', 'RAPID_SCALPER_PUT', 'QUICKTEST_CALL', 'QUICKTEST_PUT'], target_pct: 8, delta: 0.35, engine: 'veera_hl', mined_wr: 68.2, group: 'rapid', stop_pct: 15 },
        ])
      })

    // ── Load the LAST sim result on page mount ─────────────────────
    // One-shot fetch on first mount so navigating back to the page restores
    // the last run automatically. The user has explicit control via the
    // ↻ Reload Status button if they want to force-refresh later.
    // (Removed the auto-poll loops the user complained about — this is
    // a single fetch, not a recurring one.)
    fetch('/api/paper-sim/result', { cache: 'no-store' })
      .then(r => r.json())
      .then(d => {
        if (d && d.status === 'completed' && d.headline) {
          setResult(d as SimResult)
          setResultCached(true)
        }
      })
      .catch(() => {})
      .finally(() => { setResultProbeDone(true) })

    // Also pull live ledger snapshot once on mount so the user immediately
    // sees the current wallet/PNL without having to click ↻ RELOAD STATUS.
    // Single-shot — not a recurring poll.
    fetch('/api/paper-sim/live-stats', { cache: 'no-store' })
      .then(r => r.ok ? r.json() : null)
      .then(d => {
        if (d) {
          setLiveStats({
            wins: d.wins || 0,
            losses: d.losses || 0,
            net_pnl: d.net_pnl || 0,
            current_capital: d.current_capital || 0,
            closed: d.closed || 0,
            open_trades: d.open_trades || 0,
          })
        }
      })
      .catch(() => {})
  }, [])

  const handleChange = useCallback((k: keyof SimConfig, v: any) => {
    setCfg(prev => {
      const next = { ...prev, [k]: v }
      try { localStorage.setItem(_STORAGE_KEY, JSON.stringify(next)) } catch {}
      return next
    })
  }, [])

  const handleRun = useCallback(() => {
    if (sseRef.current) sseRef.current.close()
    setRunStatus('running')
    setError(null)
    setResult(null)
    setResultCached(false)
    setStartedAt(Date.now())
    setLiveStats(null)
    setProgress({ phase: 'loading', pct: 0, signals: 0, trades: 0, message: 'Starting simulation…' })

    // POST to get SSE stream
    fetch('/api/paper-sim/run/stream', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(cfg),
    }).then(res => {
      if (!res.ok) throw new Error(`HTTP ${res.status}`)
      const reader = res.body?.getReader()
      if (!reader) throw new Error('No response body')

      const decoder = new TextDecoder()
      let buffer = ''

      // Track whether we received a real {phase:'done'} event with payload.
      // When the SSE pipe closes without ever delivering one (server crash,
      // network drop, proxy timeout) we still need to surface the result —
      // so on stream close we fall back to fetching `/api/paper-sim/result`.
      let sawDoneEvent = false

      const pump = (): Promise<void> => reader.read().then(({ done, value }) => {
        if (done) {
          // Stream closed. If we never saw a `done` event, recover by
          // pulling the persisted result from the server.
          if (!sawDoneEvent) {
            fetch('/api/paper-sim/result', { cache: 'no-store' })
              .then(r => r.ok ? r.json() : null)
              .then(rr => {
                if (rr && rr.status === 'completed' && rr.headline) {
                  setResult(rr as SimResult)
                  setResultCached(false)
                  setProgress(p => ({ ...p, pct: 100, phase: 'done' }))
                }
                setRunStatus('done')
              })
              .catch(() => setRunStatus('done'))
          } else {
            setRunStatus('done')
          }
          return
        }
        buffer += decoder.decode(value, { stream: true })
        const lines = buffer.split('\n')
        buffer = lines.pop() ?? ''
        for (const line of lines) {
          if (!line.startsWith('data: ')) continue
          try {
            const msg = JSON.parse(line.slice(6))
            if (msg.phase === 'done') {
              sawDoneEvent = true
              setResult(msg.result)
              setResultCached(false)
              setRunStatus('done')
              setProgress(p => ({ ...p, pct: 100, phase: 'done' }))
            } else if (msg.phase === 'error') {
              setError(msg.message)
              setRunStatus('error')
            } else {
              setProgress({
                phase: msg.phase || 'scanning',
                pct: msg.pct || 0,
                signals: msg.signals || 0,
                trades: msg.trades || 0,
                message: msg.message || '',
              })
            }
          } catch (_) {}
        }
        return pump()
      })
      return pump()
    }).catch(e => {
      setError(e?.message ?? 'Simulation failed')
      setRunStatus('error')
    })
  }, [cfg])

  const handleCancel = useCallback(() => {
    fetch('/api/paper-sim/cancel', { method: 'POST' }).catch(() => {})
    setRunStatus('idle')
    setStartedAt(null)
    setLiveStats(null)
    setProgress({ phase: 'idle', pct: 0, signals: 0, trades: 0, message: '' })
  }, [])

  // ── Manual status reload ──────────────────────────────────────────────
  // Fetches the cached last result + live stats on demand. Replaces the
  // auto-poll loop the user complained about ("something is auto-refreshing
  // that should not be"). Runs only when the user clicks the button.
  const [reloadState, setReloadState] = useState<'idle' | 'loading' | 'done'>('idle')
  const handleReloadStatus = useCallback(async () => {
    setReloadState('loading')
    try {
      // Fetch last result (full report)
      const rRes = await fetch('/api/paper-sim/result', { cache: 'no-store' })
      const rData = await rRes.json()
      if (rData && rData.status === 'completed' && rData.headline) {
        setResult(rData as SimResult)
        setResultCached(true)
      } else {
        setResult(null)
        setResultCached(false)
      }
      // Fetch live stats (one-shot, even if not running)
      try {
        const sRes = await fetch('/api/paper-sim/live-stats', { cache: 'no-store' })
        if (sRes.ok) {
          const sData = await sRes.json()
          if (sData) {
            setLiveStats({
              wins: sData.wins || 0,
              losses: sData.losses || 0,
              net_pnl: sData.net_pnl || 0,
              current_capital: sData.current_capital || 0,
              closed: sData.closed || 0,
              open_trades: sData.open_trades || 0,
            })
          }
        }
      } catch {}
      setReloadState('done')
      setTimeout(() => setReloadState('idle'), 1500)
    } catch {
      setReloadState('idle')
    }
  }, [])

  // ── Live stats polling during run ─────────────────────────────────────
  // Polls the live-stats endpoint every 3s while running so the user sees
  // wins/losses/net P&L building up bar by bar instead of a silent bar.
  // Also doubles as an SSE-failure safety net: if the SSE stream drops the
  // user keeps seeing fresh ledger numbers, and we detect run-end via the
  // server's running flag flipping back to false.
  useEffect(() => {
    if (runStatus !== 'running') return
    let cancelled = false
    const poll = () => {
      if (cancelled) return
      fetch('/api/paper-sim/live-stats', { cache: 'no-store' })
        .then(r => r.ok ? r.json() : null)
        .then(d => {
          if (cancelled || !d) return
          setLiveStats({
            wins: d.wins || 0,
            losses: d.losses || 0,
            net_pnl: d.net_pnl || 0,
            current_capital: d.current_capital || 0,
            closed: d.closed || 0,
            open_trades: d.open_trades || 0,
          })
          setLastPollAt(Date.now())
          // If server says no run is in progress but our UI still thinks it
          // is, pull the latest result and flip back to idle. This is the
          // SSE-disconnect safety net.
          if (d.running === false && runStatus === 'running') {
            fetch('/api/paper-sim/result', { cache: 'no-store' })
              .then(r2 => r2.ok ? r2.json() : null)
              .then(rr => {
                if (cancelled) return
                if (rr && rr.status === 'completed' && rr.headline) {
                  setResult(rr as SimResult)
                  setResultCached(false)
                }
                setRunStatus('done')
                setProgress(p => ({ ...p, pct: 100, phase: 'done' }))
              })
              .catch(() => { if (!cancelled) setRunStatus('done') })
          }
        })
        .catch(() => {})
    }
    poll()
    const id = setInterval(poll, 3000)
    return () => { cancelled = true; clearInterval(id) }
  }, [runStatus])

  // ── Completion feedback ───────────────────────────────────────────────
  // Tab title flash + browser notification + chime so the user knows
  // the run is done even if they switched tabs / scrolled away.
  const prevStatusRef = useRef<RunStatus>('idle')
  useEffect(() => {
    const prev = prevStatusRef.current
    prevStatusRef.current = runStatus
    if (prev === 'running' && runStatus === 'done') {
      // ── Elite completion experience ──
      // Auto-scroll to the results so the user sees the headline / banner
      // immediately even if they scrolled to mid-page during the run.
      setTimeout(() => {
        try {
          const el = document.querySelector('[data-section="completion-banner"]') as HTMLElement
          if (el) el.scrollIntoView({ behavior: 'smooth', block: 'start' })
        } catch {}
      }, 200)
      // Title flash for 8s
      const orig = document.title
      let on = true
      const id = setInterval(() => {
        document.title = on ? '✅ Sim Complete · Intellect FinLab' : orig
        on = !on
      }, 700)
      setTimeout(() => { clearInterval(id); document.title = orig }, 8000)
      // Browser notification (best-effort, requires permission)
      try {
        if ('Notification' in window) {
          if (Notification.permission === 'granted') {
            new Notification('Simulation complete', {
              body: result
                ? `${result.headline.total_trades} trades · WR ${result.headline.win_rate_pct.toFixed(1)}% · Net ${fmt$(result.headline.net_pnl)}`
                : 'Live simulation finished.',
            })
          } else if (Notification.permission !== 'denied') {
            Notification.requestPermission().catch(() => {})
          }
        }
      } catch {}
      // Soft chime (Web Audio — no asset needed)
      try {
        const Ctx = (window as any).AudioContext || (window as any).webkitAudioContext
        if (Ctx) {
          const ctx = new Ctx()
          const tones = [659.25, 783.99, 1046.5]  // E5, G5, C6
          tones.forEach((freq, i) => {
            const osc = ctx.createOscillator()
            const gain = ctx.createGain()
            osc.type = 'sine'; osc.frequency.value = freq
            gain.gain.setValueAtTime(0.0001, ctx.currentTime + i * 0.18)
            gain.gain.exponentialRampToValueAtTime(0.18, ctx.currentTime + i * 0.18 + 0.02)
            gain.gain.exponentialRampToValueAtTime(0.0001, ctx.currentTime + i * 0.18 + 0.25)
            osc.connect(gain); gain.connect(ctx.destination)
            osc.start(ctx.currentTime + i * 0.18)
            osc.stop(ctx.currentTime + i * 0.18 + 0.3)
          })
          setTimeout(() => ctx.close().catch(() => {}), 1200)
        }
      } catch {}
    }
  }, [runStatus, result])

  // ── Result safety-net ─────────────────────────────────────────────────
  // If the run reached `done` but `result` is still null (SSE pipe closed
  // without sending the payload, or some other gap), fetch it from the
  // server. The backend persists _SIM_LAST_RESULT to disk so this is safe.
  useEffect(() => {
    if (runStatus === 'done' && !result) {
      let cancelled = false
      fetch('/api/paper-sim/result', { cache: 'no-store' })
        .then(r => r.ok ? r.json() : null)
        .then(rr => {
          if (cancelled) return
          if (rr && rr.status === 'completed' && rr.headline) {
            setResult(rr as SimResult)
            setResultCached(false)
          }
        })
        .catch(() => {})
      return () => { cancelled = true }
    }
  }, [runStatus, result])

  // ── Clean Paper Data ──────────────────────────────────────────────────
  // Wipes all paper trades from the canonical lifecycle DB and resets the
  // WM235K wealth state. Gives the user a clean slate for the next run so
  // Portfolio / Analytics / Wealth pages show only this run's data.
  const [resetState, setResetState] = useState<'idle' | 'resetting' | 'done'>('idle')
  const handleReset = useCallback(async () => {
    if (!window.confirm(
      'Clean Paper Data?\n\n' +
      'This will:\n' +
      '  • Delete ALL paper trades from the lifecycle DB\n' +
      '  • Reset WM235K wealth state to its starting capital\n' +
      '  • Clear the cached last result\n\n' +
      'Live trades are NOT affected. Continue?'
    )) return
    setResetState('resetting')
    try {
      const res = await fetch('/api/paper-sim/reset', { method: 'POST' })
      const data = await res.json()
      if (data.status === 'ok') {
        setResetState('done')
        setResult(null)
        setResultCached(false)
        setProgress({ phase: 'idle', pct: 0, signals: 0, trades: 0,
                      message: data.message || 'Paper data cleaned.' })
        setTimeout(() => setResetState('idle'), 2500)
      } else {
        alert(`Reset failed: ${data.message || 'unknown error'}`)
        setResetState('idle')
      }
    } catch (e: any) {
      alert(`Reset failed: ${e?.message ?? 'network error'}`)
      setResetState('idle')
    }
  }, [])

  // ── Auto-run effect REMOVED ─────────────────────────────────────────────
  // Previously this useEffect would auto-fire a sim 800ms after page mount
  // if conditions were right. Removed entirely — see "No auto-run" note above.

  const isRunning = runStatus === 'running'

  // Header chips reflect current state at a glance
  const headerEnv = 'paper'
  const cfgChipParts = [
    cfg.instrument,
    cfg.sim_mode === 'turbo' ? '🎯 Real HL' : cfg.sim_mode === 'fast' ? '🚀 Fast' : '⚡ Bypass',
    `${cfg.start_date} → ${cfg.end_date}`,
  ]

  return (
    <div style={{ padding: '8px 14px 40px', color: T.txt, fontFamily: T.font, fontSize: 13 }}>
      <style>{`
        @keyframes pulse{0%,100%{opacity:1}50%{opacity:0.4}}
        @keyframes shimmer{
          0%{background-position:-200% 0}
          100%{background-position:200% 0}
        }
        @keyframes glowPulse{
          0%,100%{box-shadow:0 0 16px ${T.gold}22}
          50%{box-shadow:0 0 22px ${T.gold}44}
        }
      `}</style>

      {/* ── Page header — matches the rest of the system ── */}
      <AppPageHeader
        title="🎯 Real Live Simulation"
        subtitle={`Full production pipeline · Real historical bars · Mock broker only · ${cfg.wealth_model}`}
        environment={headerEnv}
      >
        <PageHeaderChip tone="neutral">{cfgChipParts[0]}</PageHeaderChip>
        <PageHeaderChip tone="neutral">{cfgChipParts[1]}</PageHeaderChip>
        <PageHeaderChip tone="neutral">{cfgChipParts[2]}</PageHeaderChip>
        {result && result.headline && (
          <PageHeaderChip tone={result.headline.net_pnl >= 0 ? 'live' : 'warn'}>
            Last run: {result.headline.total_trades} trades · {result.headline.win_rate_pct.toFixed(1)}% WR · {fmt$(result.headline.net_pnl)}
          </PageHeaderChip>
        )}
        {isRunning && (
          <PageHeaderChip tone="live">⟳ RUNNING · {progress.pct}%</PageHeaderChip>
        )}
      </AppPageHeader>

      <div style={{ maxWidth: 1180, margin: '12px auto 0' }}>

      {/* Config */}
      <ConfigPanel cfg={cfg} onChange={handleChange} onRun={handleRun}
        isRunning={isRunning} onCancel={handleCancel}
        availableStrategies={availableStrategies}
        onReset={handleReset}
        resetState={resetState}
      />

      {/* Error */}
      {error && (
        <div style={{
          padding: '14px 18px', marginBottom: 16, borderRadius: 12,
          background: `linear-gradient(135deg, ${T.red}18 0%, ${T.bgPanel} 100%)`,
          border: `1px solid ${T.red}55`, color: T.red, fontSize: 11,
          display: 'flex', alignItems: 'center', gap: 10,
          boxShadow: `0 0 12px ${T.red}22`,
        }}>
          <span style={{ fontSize: 16 }}>⚠</span>
          <span style={{ fontWeight: 700, letterSpacing: '0.3px' }}>{error}</span>
        </div>
      )}

      {/* Progress */}
      {isRunning && (
        <ProgressBar phase={progress.phase} pct={progress.pct}
          signals={progress.signals} trades={progress.trades} message={progress.message}
          startedAt={startedAt} liveStats={liveStats} lastPollAt={lastPollAt} />
      )}

      {/* Manual status reload — explicit, no auto-polling. */}
      {!isRunning && (
        <div style={{
          display: 'flex', alignItems: 'center', gap: 14, marginBottom: 16,
          padding: '12px 16px', borderRadius: 12,
          background: `linear-gradient(135deg, ${T.bgPanel} 0%, ${T.bgDeep} 100%)`,
          border: `1px solid ${
            (liveStats?.closed ?? 0) > 0 && !result ? T.amber + '88' : T.border
          }`,
          boxShadow: (liveStats?.closed ?? 0) > 0 && !result
            ? `0 0 16px ${T.amber}33`
            : 'none',
        }}>
          <button
            type="button"
            onClick={handleReloadStatus}
            disabled={reloadState === 'loading'}
            style={{
              padding: '8px 16px', borderRadius: 8, fontSize: 10, fontWeight: 700,
              fontFamily: T.font, letterSpacing: '0.4px',
              cursor: reloadState === 'loading' ? 'wait' : 'pointer',
              border: `1px solid ${
                (liveStats?.closed ?? 0) > 0 && !result ? T.amber : T.cyan
              }66`,
              background: (liveStats?.closed ?? 0) > 0 && !result
                ? `linear-gradient(135deg, ${T.amber}22 0%, ${T.amber}0c 100%)`
                : `linear-gradient(135deg, ${T.cyan}22 0%, ${T.cyan}0c 100%)`,
              color: (liveStats?.closed ?? 0) > 0 && !result ? T.amber : T.cyan,
              boxShadow: (liveStats?.closed ?? 0) > 0 && !result
                ? `0 0 10px ${T.amber}44`
                : `0 0 8px ${T.cyan}14`,
              transition: 'all 0.15s ease',
            }}
          >
            {reloadState === 'loading' ? '⟳ LOADING…'
              : reloadState === 'done'   ? '✓ RELOADED'
                                          : '↻ RELOAD STATUS'}
          </button>
          <div style={{ display: 'flex', flexDirection: 'column', gap: 1 }}>
            {(liveStats?.closed ?? 0) > 0 && !result ? (
              <>
                <span style={{ fontSize: 11, color: T.amber, fontFamily: T.font, fontWeight: 800, letterSpacing: '0.3px' }}>
                  ⚠ Result available · click ↻ RELOAD STATUS to view
                </span>
                <span style={{ fontSize: 9, color: T.dim, fontFamily: T.font }}>
                  {liveStats?.closed} closed trades on the ledger but report not loaded
                </span>
              </>
            ) : (
              <>
                <span style={{ fontSize: 10, color: T.muted, fontFamily: T.font, fontWeight: 600 }}>
                  Manual refresh · No background polling
                </span>
                <span style={{ fontSize: 8, color: T.dim, fontFamily: T.font }}>
                  Pulls latest run report + live wallet snapshot
                </span>
              </>
            )}
          </div>
          {liveStats && (
            <div style={{
              marginLeft: 'auto', display: 'flex', gap: 14,
              padding: '6px 12px', borderRadius: 8,
              background: T.bgDeep, border: `1px solid ${T.border}`,
            }}>
              <span style={{ fontSize: 10, fontFamily: T.font, color: T.muted }}>
                <span style={{ fontSize: 8, color: T.dim, letterSpacing: '0.5px', fontWeight: 700 }}>WALLET</span>
                {' '}<b style={{ color: T.gold }}>{fmtMoney(liveStats.current_capital)}</b>
              </span>
              <span style={{ fontSize: 10, fontFamily: T.font, color: T.muted }}>
                <span style={{ fontSize: 8, color: T.dim, letterSpacing: '0.5px', fontWeight: 700 }}>NET P/L</span>
                {' '}<b style={{ color: pnlColor(liveStats.net_pnl) }}>{fmt$(liveStats.net_pnl)}</b>
              </span>
              <span style={{ fontSize: 10, fontFamily: T.font, color: T.muted }}>
                <span style={{ fontSize: 8, color: T.dim, letterSpacing: '0.5px', fontWeight: 700 }}>CLOSED</span>
                {' '}<b style={{ color: T.green }}>{liveStats.wins}W</b>
                {' / '}
                <b style={{ color: T.red }}>{liveStats.losses}L</b>
                {liveStats.open_trades ? (
                  <span style={{ color: T.dim }}>{' · '}<b style={{ color: T.amber }}>{liveStats.open_trades} open</b></span>
                ) : null}
              </span>
            </div>
          )}
        </div>
      )}

      {/* Results */}
      {result && (
        <>
          <CompletionBanner result={result} elapsedMs={startedAt ? Date.now() - startedAt : 0} cached={resultCached} />

          <HeadlineStats h={result.headline} />
          {result.rich_stats && <SurvivalAudit rs={result.rich_stats} startCapital={result.config.capital} />}
          <RunSummaryPanel result={result} />
          <WealthLadderGoal ladder={result.wealth_ladder} />
          <StrategyBreakdown rows={result.by_strategy} />
          <SessionBreakdown rows={result.by_session} />
          <EquityCurve
            points={result.equity_curve}
            startCapital={result.config.capital}
            goalCapital={result.wealth_ladder.goal_capital}
          />
          <PitfallsPanel pitfalls={result.pitfalls} />
          <TradeLog trades={result.trade_log} />
        </>
      )}

      {/* Idle state — empty & elegant */}
      {runStatus === 'idle' && !result && !error && (
        <div style={{
          padding: '48px 32px', textAlign: 'center',
          background: `linear-gradient(135deg, ${T.bgPanel} 0%, ${T.bgDeep} 100%)`,
          border: `1px solid ${T.border}`, borderRadius: 14,
          position: 'relative', overflow: 'hidden',
        }}>
          {/* Subtle gold corner accents */}
          <div style={{
            position: 'absolute', top: 0, left: 0, width: 60, height: 60,
            borderTop: `2px solid ${T.gold}66`, borderLeft: `2px solid ${T.gold}66`,
            borderTopLeftRadius: 14,
          }} />
          <div style={{
            position: 'absolute', top: 0, right: 0, width: 60, height: 60,
            borderTop: `2px solid ${T.gold}66`, borderRight: `2px solid ${T.gold}66`,
            borderTopRightRadius: 14,
          }} />
          <div style={{
            position: 'absolute', bottom: 0, left: 0, width: 60, height: 60,
            borderBottom: `2px solid ${T.gold}66`, borderLeft: `2px solid ${T.gold}66`,
            borderBottomLeftRadius: 14,
          }} />
          <div style={{
            position: 'absolute', bottom: 0, right: 0, width: 60, height: 60,
            borderBottom: `2px solid ${T.gold}66`, borderRight: `2px solid ${T.gold}66`,
            borderBottomRightRadius: 14,
          }} />

          <div style={{
            fontSize: 44, marginBottom: 16,
            filter: `drop-shadow(0 0 12px ${T.gold}66)`,
          }}>🎯</div>
          <div style={{
            fontSize: 18, fontWeight: 800, color: T.txt, marginBottom: 6,
            letterSpacing: '0.5px',
          }}>
            Real Live Simulation Engine
          </div>
          <div style={{
            fontSize: 10, color: T.gold, fontWeight: 700, letterSpacing: '1.5px',
            marginBottom: 18, textTransform: 'uppercase' as const,
          }}>
            Production-Grade · Zero Risk to Live Engine
          </div>

          {/* Three pillars row */}
          <div style={{
            display: 'grid', gridTemplateColumns: 'repeat(3, 1fr)', gap: 12,
            maxWidth: 760, margin: '0 auto 24px',
          }}>
            {[
              { icon: '🔍', title: 'Real Scanners', desc: 'Same conditions as live' },
              { icon: '🧠', title: 'Real Strategy Code', desc: 'Hunter, cooldown, sizing' },
              { icon: '📊', title: 'Real Lifecycle DB', desc: 'Visible in Portfolio + Wealth' },
            ].map(p => (
              <div key={p.title} style={{
                padding: '12px 10px', borderRadius: 10,
                background: T.bgDeep, border: `1px solid ${T.border}`,
                textAlign: 'center',
              }}>
                <div style={{ fontSize: 22, marginBottom: 6 }}>{p.icon}</div>
                <div style={{ fontSize: 10, fontWeight: 700, color: T.cyan, letterSpacing: '0.4px' }}>
                  {p.title}
                </div>
                <div style={{ fontSize: 9, color: T.dim, marginTop: 3 }}>{p.desc}</div>
              </div>
            ))}
          </div>

          <div style={{
            fontSize: 11, color: T.muted, lineHeight: 1.7, maxWidth: 540, margin: '0 auto',
          }}>
            <div style={{
              padding: '10px 14px', borderRadius: 8,
              background: T.gold + '0c', border: `1px solid ${T.gold}33`,
              color: T.gold, fontWeight: 700, letterSpacing: '0.3px',
            }}>
              Configure above and click <b>▶ RUN SIMULATION</b> to begin.
            </div>
          </div>

          <div style={{
            marginTop: 20, fontSize: 9, color: T.dim, letterSpacing: '0.5px',
          }}>
            Historical bars: ES · SPX · SPY · QQQ · NQ · VIX
          </div>
        </div>
      )}

      </div>
    </div>
  )
}
