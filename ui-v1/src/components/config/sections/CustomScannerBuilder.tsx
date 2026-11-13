/**
 * CustomScannerBuilder — Elite-grade visual rule builder for custom scanners.
 *
 * Features:
 *   - Create scanners from indicator combinations (EMA, MACD, RSI, Stoch, ADX, VWAP, etc.)
 *   - Visual rule cards with drag-to-reorder
 *   - Live test against current market data
 *   - Auto-generates scanner name for strategy wiring
 *   - Full CRUD (create, edit, delete, enable/disable)
 *
 * @author  Veera Sareddy
 * @product Intellect Fin Lab
 */

import { useEffect, useState, useCallback } from 'react'
import { useQueryClient } from '@tanstack/react-query'

const MONO = "'SF Mono', 'Fira Code', Consolas, monospace"
const SANS = "'Inter', -apple-system, BlinkMacSystemFont, sans-serif"

// ── Types ────────────────────────────────────────────────────────────────────

interface RuleType {
  type: string
  label: string
  description: string
  params: string[]
  /** Dropdown choices per param, exactly what the rule engine accepts. */
  options?: Record<string, string[]>
}

interface Rule {
  type: string
  name?: string
  params: Record<string, unknown>
}

interface CustomScanner {
  scanner_id: string
  name: string
  direction: string
  symbol: string
  timeframe: string
  enabled: boolean
  rules: Rule[]
  cooldown_seconds: number
  hold_minutes?: number
  description: string
  scanner_name: string
  session?: string
  session_start?: string
  session_end?: string
  created_at: string
  updated_at: string
}

interface TestSeries {
  symbol: string
  timeframe: string
  bars: number
  last_closed: string | null
  source: string
  error?: string
}

interface TosCheckTable {
  symbol: string
  timeframe: string
  columns: Array<{ key: string; label: string }>
  rows: Array<Record<string, string | number | null>>
  error?: string
}

interface TestResult {
  status: string
  passed: boolean
  price: number
  message?: string
  rules: Array<{ name: string; type: string; passed: boolean; value: string; error: string }>
  data?: TestSeries[]
  notes?: string[]
  tos_check?: TosCheckTable[]
}

// ── Constants ────────────────────────────────────────────────────────────────

// Fallback — scanner builder uses scannable symbols (includes VIX for regime rules).
// Server-side validation via InstrumentRegistry is the real gate.
const SYMBOLS = ['ES', 'SPX', 'SPY', 'NQ', 'QQQ', 'VIX', 'IWM', 'TQQQ', 'GLD']
const TIMEFRAMES = ['1 min', '2 mins', '5 mins', '10 mins', '15 mins', '30 mins', '1 hour']
const DIRECTIONS = ['CALL', 'PUT']

const SYMBOL_COLORS: Record<string, string> = {
  ES: '#22c55e', SPX: '#3b82f6', SPY: '#eab308', NQ: '#8b5cf6', QQQ: '#a855f7', VIX: '#ef4444',
}

const RULE_CATEGORIES: Record<string, string[]> = {
  'Trend': ['hma', 'price_vs_hma', 'ma_cross_pullback', 'price_vs_ma', 'ma_relation', 'ema_cross', 'ema_relation', 'ema_slope', 'ema_slope_pct', 'price_vs_ema', 'ema_pullback', 'ema_retest_200', 'fib_level'],
  'Momentum': ['veera_moxy', 'macd_cross', 'macd_relation', 'macd_histogram', 'macd_slope', 'rsi_threshold', 'stoch_cross', 'stoch_relation', 'stoch_macd', 'smi_cross', 'price_move'],
  'Volatility': ['adx_threshold', 'adx_rising', 'atr_expansion', 'vwap_relation'],
  'Pattern': ['ha_consecutive_candles', 'ha_candle_pattern', 'consecutive_candles', 'candle_pattern', 'price_vs_orb'],
  'Session': ['session_window'],
  'Multi-TF': ['multi_timeframe_entry'],
  'Cross-Market': ['cross_market_sync', 'vix_ema_relation'],
  'Veera Rules': ['veera_spy_ema', 'veera_vix_ema', 'veera_macd', 'veera_ema_slope', 'veera_adx', 'veera_es_align', 'veera_nq_align', 'veera_qqq_align', 'veera_stoch'],
}

// Friendlier names for rule params (the param key stays in the tooltip).
const PARAM_LABELS: Record<string, string> = {
  bars: 'held candles',
  min_slope: 'min slope (pts/candle)',
  offset: 'candles back',
  lookback_bars: 'cross within (candles)',
  count: 'candles',
  first_only: 'first only',
}

// The real strategy scanner name: SCANNER_ID + _DIRECTION (engine CustomScannerDef.scanner_name).
function strategyScannerName(scannerId: string, direction: string): string {
  const sid = scannerId.toUpperCase()
  const d = direction.toUpperCase()
  return sid.endsWith(`_${d}`) ? sid : `${sid}_${d}`
}

// Default params for each rule type
const DEFAULT_PARAMS: Record<string, Record<string, unknown>> = {
  hma: { symbol: 'SPX', timeframe: '15 mins', period: 13, direction: 'blue', bars: 1, min_slope: 0, offset: 0 },
  price_vs_hma: { symbol: 'SPX', timeframe: '15 mins', period: 13, operator: 'below', price: 'ha_close', offset: 0 },
  ma_cross_pullback: { symbol: 'SPX', timeframe: '10 mins', fast: 3, slow: 9, ma_type: 'sma', direction: 'bull', price: 'ha_close', first_only: true },
  price_vs_ma: { symbol: 'SPX', timeframe: '10 mins', period: 9, ma_type: 'sma', operator: 'below', price: 'ha_close', offset: 0 },
  ma_relation: { symbol: 'SPX', timeframe: '10 mins', fast: 3, fast_type: 'sma', slow: 9, slow_type: 'ema', operator: 'above', offset: 0 },
  veera_moxy: { symbol: 'SPX', timeframe: '15 mins', operator: 'above_zero', lookback_bars: 1, fast: 12, slow: 26, signal: 9, atr: 14, offset: 0 },
  ha_consecutive_candles: { symbol: 'SPX', timeframe: '15 mins', count: 1, direction: 'green', offset: 0 },
  ha_candle_pattern: { symbol: 'SPX', timeframe: '5 mins', pattern: 'strong_body', min_wick_ratio: 1.8, min_body_ratio: 0.40 },
  ema_cross: { symbol: 'ES', timeframe: '5 mins', period_a: 5, period_b: 12, operator: 'crosses_above' },
  ema_relation: { symbol: 'ES', timeframe: '5 mins', period_a: 21, period_b: 200, operator: 'above' },
  ema_slope: { symbol: 'ES', timeframe: '5 mins', period: 21, direction: 'positive', lookback: 3 },
  ema_slope_pct: { symbol: 'ES', timeframe: '30 mins', period: 21, lookback: 5, threshold: 0.032, operator: 'above' },
  ema_pullback: { symbol: 'SPX', timeframe: '2 mins', period: 21, lookback: 4 },
  ema_retest_200: { symbol: 'SPY', timeframe: '5 mins', stack_bars: 3, touch_window: 4, min_body: 0.05, direction: 'CALL' },
  fib_level: { symbol: 'ES', timeframe: '10 mins', lookback: 50, fib_pct: 0.618, operator: 'above' },
  macd_cross: { symbol: 'SPX', timeframe: '10 mins', fast: 12, slow: 26, signal: 9, operator: 'crosses_above' },
  macd_relation: { symbol: 'SPX', timeframe: '10 mins', fast: 12, slow: 26, signal: 9, operator: 'above_zero' },
  macd_histogram: { symbol: 'ES', timeframe: '10 mins', fast: 12, slow: 26, signal: 9, operator: 'rising', value: 0 },
  macd_slope: { symbol: 'ES', timeframe: '5 mins', fast: 12, slow: 26, signal: 9, bars_back: 2, threshold: 0.5, operator: 'above' },
  rsi_threshold: { symbol: 'ES', timeframe: '5 mins', period: 14, operator: 'below', value: 30 },
  stoch_cross: { symbol: 'SPX', timeframe: '10 mins', k_period: 14, d_period: 3, operator: 'crosses_above' },
  stoch_relation: { symbol: 'SPX', timeframe: '10 mins', k_period: 14, d_period: 3, operator: 'above' },
  stoch_macd: { symbol: 'SPX', timeframe: '10 mins', macd_fast: 12, macd_slow: 26, stoch_length: 45, smooth_k: 9, smooth_signal: 10, operator: 'above_signal' },
  smi_cross: { symbol: 'SPX', timeframe: '10 mins', period: 13, smooth_k: 3, smooth_d: 3, operator: 'crosses_above' },
  adx_threshold: { symbol: 'ES', timeframe: '5 mins', period: 14, operator: 'above', value: 20 },
  adx_rising: { symbol: 'ES', timeframe: '5 mins', period: 14, threshold: 20, lookback: 3 },
  vwap_relation: { symbol: 'ES', timeframe: '5 mins', operator: 'above' },
  atr_expansion: { symbol: 'ES', timeframe: '5 mins', period: 20, threshold: 1.5 },
  consecutive_candles: { symbol: 'ES', timeframe: '1 min', count: 5, direction: 'red' },
  candle_pattern: { symbol: 'ES', timeframe: '1 min', pattern: 'hammer', min_wick_ratio: 1.8, min_body_ratio: 0.40 },
  price_move: { symbol: 'ES', timeframe: '5 mins', bars: 3, direction: 'up', points: 5 },
  price_vs_orb: { symbol: 'SPX', timeframe: '5 mins', operator: 'above_high', tf_minutes: 5, or_minutes: 30 },
  price_vs_ema: { symbol: 'SPY', timeframe: '5 mins', period: 200, operator: 'above' },
  multi_timeframe_entry: { entry_symbol: 'ES', entry_timeframe: '2 mins', entry_direction: 'CALL', lookback_bars: 4 },
  session_window: { symbol: 'ES', timeframe: '5 mins', session: 'RTH', start: '09:30', end: '16:00' },
  vix_ema_relation: { timeframe: '5 mins', period_a: 5, period_b: 12, operator: 'below' },
  cross_market_sync: { timeframe: '10 mins', min_markets: 3, direction: 'bull' },
  veera_spy_ema: { timeframe: '5 mins' },
  veera_vix_ema: { timeframe: '5 mins' },
  veera_macd: { timeframe: '10 mins' },
  veera_ema_slope: { timeframe: '5 mins' },
  veera_adx: { timeframe: '5 mins' },
  veera_es_align: { timeframe: '10 mins' },
  veera_nq_align: { timeframe: '10 mins' },
  veera_qqq_align: { timeframe: '10 mins' },
  veera_stoch: { timeframe: '10 mins' },
}

// ── Sub-Components ───────────────────────────────────────────────────────────

function RuleCard({ rule, index, onRemove, onUpdate, info }: {
  rule: Rule
  index: number
  onRemove: () => void
  onUpdate: (params: Record<string, unknown>) => void
  info?: RuleType
}) {
  // Show every parameter the rule takes: saved values first, then defaults for the
  // ones an older scanner never stored (the engine applies the same defaults).
  const defaults = DEFAULT_PARAMS[rule.type] || {}
  const shownParams: Record<string, unknown> = { ...rule.params }
  for (const [k, v] of Object.entries(defaults)) {
    if (!(k in shownParams)) shownParams[k] = v
  }
  const category = Object.entries(RULE_CATEGORIES).find(([, types]) => types.includes(rule.type))?.[0] || 'Other'
  const catColors: Record<string, string> = {
    Trend: '#3b82f6', Momentum: '#8b5cf6', Volatility: '#f59e0b',
    Pattern: '#10b981', Session: '#64748b', 'Multi-TF': '#ec4899',
    'Cross-Market': '#06b6d4', 'Veera Rules': '#c9a84c', Other: '#64748b',
  }
  const color = catColors[category] || '#64748b'

  return (
    <div style={{
      padding: '12px 14px', borderRadius: 8,
      background: 'linear-gradient(145deg, rgba(15,23,42,0.8) 0%, rgba(30,41,59,0.5) 100%)',
      border: '1px solid rgba(148,163,184,0.1)',
      borderLeft: `3px solid ${color}`,
      position: 'relative',
    }}>
      {/* Header */}
      <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 8 }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
          <span style={{
            fontSize: 9, fontWeight: 700, color, fontFamily: MONO,
            padding: '1px 5px', borderRadius: 3,
            background: `${color}15`, border: `1px solid ${color}33`,
          }}>
            {category}
          </span>
          <span style={{ fontSize: 11, fontWeight: 700, color: '#cbd5e1', fontFamily: SANS }}>
            {info?.label || rule.type.replace(/_/g, ' ').replace(/\b\w/g, c => c.toUpperCase())}
          </span>
          <span style={{ fontSize: 9, color: '#475569', fontFamily: MONO }}>#{index + 1}</span>
        </div>
        <button
          type="button"
          onClick={(e) => { e.preventDefault(); e.stopPropagation(); onRemove(); }}
          style={{
            background: 'rgba(248,113,113,0.08)',
            border: '1px solid rgba(248,113,113,0.2)',
            color: '#f87171',
            cursor: 'pointer',
            fontSize: 12,
            fontWeight: 700,
            padding: '4px 10px',
            borderRadius: 5,
            lineHeight: 1,
          }}
          title="Remove this rule"
        >
          ✕
        </button>
      </div>

      {info?.description && (
        <div style={{ fontSize: 9, color: '#64748b', fontFamily: SANS, marginBottom: 8, lineHeight: 1.4 }}>
          {info.description}
        </div>
      )}

      {/* Params */}
      <div style={{ display: 'flex', flexWrap: 'wrap', gap: 6 }}>
        {Object.entries(shownParams).map(([key, val]) => {
          const choices = info?.options?.[key]
          return (
          <div key={key} style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
            <span title={key} style={{ fontSize: 9, color: '#64748b', fontFamily: MONO }}>{PARAM_LABELS[key] || key}:</span>
            {key === 'symbol' ? (
              <select
                value={String(val)}
                onChange={e => onUpdate({ ...rule.params, [key]: e.target.value })}
                style={{
                  fontSize: 10, fontFamily: MONO, padding: '2px 4px', borderRadius: 3,
                  background: '#0f172a', border: '1px solid rgba(148,163,184,0.15)',
                  color: SYMBOL_COLORS[String(val)] || '#cbd5e1', fontWeight: 700,
                }}
              >
                {SYMBOLS.map(s => <option key={s} value={s}>{s}</option>)}
              </select>
            ) : key === 'timeframe' ? (
              <select
                value={String(val)}
                onChange={e => onUpdate({ ...rule.params, [key]: e.target.value })}
                style={{
                  fontSize: 10, fontFamily: MONO, padding: '2px 4px', borderRadius: 3,
                  background: '#0f172a', border: '1px solid rgba(148,163,184,0.15)', color: '#cbd5e1',
                }}
              >
                {TIMEFRAMES.map(t => <option key={t} value={t}>{t}</option>)}
              </select>
            ) : key === 'pattern' ? (
              <select
                value={String(val)}
                onChange={e => onUpdate({ ...rule.params, [key]: e.target.value })}
                style={{
                  fontSize: 10, fontFamily: MONO, padding: '2px 4px', borderRadius: 3,
                  background: '#0f172a', border: '1px solid rgba(148,163,184,0.15)', color: '#cbd5e1',
                }}
              >
                {['hammer', 'shooting_star', 'bullish_engulfing', 'bearish_engulfing', 'doji', 'strong_body'].map(o => <option key={o} value={o}>{o}</option>)}
              </select>
            ) : choices && choices.length > 0 ? (
              <select
                value={String(val)}
                onChange={e => onUpdate({ ...rule.params, [key]: e.target.value })}
                style={{
                  fontSize: 10, fontFamily: MONO, padding: '2px 4px', borderRadius: 3,
                  background: '#0f172a', border: '1px solid rgba(148,163,184,0.15)',
                  color: String(val) === 'blue' ? '#60a5fa' : String(val) === 'red' ? '#f87171'
                    : String(val) === 'green' ? '#4ade80' : '#cbd5e1',
                  fontWeight: 700,
                }}
              >
                {/* keep an older saved value (e.g. "up", "above_signal") selectable */}
                {(choices.includes(String(val)) ? choices : [String(val), ...choices]).map(o =>
                  <option key={o} value={o}>{o.replace(/_/g, ' ')}</option>)}
              </select>
            ) : (key === 'ma_type' || key === 'fast_type' || key === 'slow_type') ? (
              <select
                value={String(val)}
                onChange={e => onUpdate({ ...rule.params, [key]: e.target.value })}
                style={{
                  fontSize: 10, fontFamily: MONO, padding: '2px 4px', borderRadius: 3,
                  background: '#0f172a', border: '1px solid rgba(148,163,184,0.15)', color: '#cbd5e1',
                }}
              >
                {['sma', 'ema'].map(o => <option key={o} value={o}>{o.toUpperCase()}</option>)}
              </select>
            ) : key === 'first_only' ? (
              <select
                value={String(val)}
                onChange={e => onUpdate({ ...rule.params, [key]: e.target.value === 'true' })}
                title="true = only the first close back across the slow MA after the cross"
                style={{
                  fontSize: 10, fontFamily: MONO, padding: '2px 4px', borderRadius: 3,
                  background: '#0f172a', border: '1px solid rgba(148,163,184,0.15)', color: '#cbd5e1',
                }}
              >
                <option value="true">first only</option>
                <option value="false">every time</option>
              </select>
            ) : key === 'price' ? (
              <select
                value={String(val)}
                onChange={e => onUpdate({ ...rule.params, [key]: e.target.value })}
                title="ha_close = the Heikin-Ashi candle's close (what an HA chart shows)"
                style={{
                  fontSize: 10, fontFamily: MONO, padding: '2px 4px', borderRadius: 3,
                  background: '#0f172a', border: '1px solid rgba(148,163,184,0.15)', color: '#cbd5e1',
                }}
              >
                {['ha_close', 'close', 'low', 'high'].map(o => <option key={o} value={o}>{o}</option>)}
              </select>
            ) : key === 'session' ? (
              <select
                value={String(val)}
                onChange={e => onUpdate({ ...rule.params, [key]: e.target.value })}
                style={{
                  fontSize: 10, fontFamily: MONO, padding: '2px 4px', borderRadius: 3,
                  background: '#0f172a', border: '1px solid rgba(148,163,184,0.15)', color: '#cbd5e1',
                }}
              >
                {['RTH', 'ETH', 'CUSTOM', 'ANY'].map(o => <option key={o} value={o}>{o}</option>)}
              </select>
            ) : (key === 'start' || key === 'end') ? (
              <input
                type="time"
                value={String(val)}
                onChange={e => onUpdate({ ...rule.params, [key]: e.target.value })}
                style={{
                  fontSize: 10, fontFamily: MONO, padding: '2px 4px', borderRadius: 3,
                  background: '#0f172a', border: '1px solid rgba(148,163,184,0.15)', color: '#cbd5e1',
                }}
              />
            ) : key === 'operator' || key === 'direction' ? (
              <select
                value={String(val)}
                onChange={e => onUpdate({ ...rule.params, [key]: e.target.value })}
                style={{
                  fontSize: 10, fontFamily: MONO, padding: '2px 4px', borderRadius: 3,
                  background: '#0f172a', border: '1px solid rgba(148,163,184,0.15)', color: '#cbd5e1',
                }}
              >
                {key === 'operator' && ['crosses_above', 'crosses_below', 'above', 'below', 'above_zero', 'below_zero', 'above_signal', 'below_signal', 'above_high', 'below_low', 'rising', 'falling'].map(o => <option key={o} value={o}>{o}</option>)}
                {key === 'direction' && ['positive', 'negative', 'red', 'green', 'bull', 'bear', 'up', 'down'].map(o => <option key={o} value={o}>{o}</option>)}
              </select>
            ) : (
              <input
                type="number"
                step="any"
                value={Number(val) || 0}
                onChange={e => onUpdate({ ...rule.params, [key]: Number(e.target.value) })}
                style={{
                  width: 50, fontSize: 10, fontFamily: MONO, padding: '2px 4px', borderRadius: 3,
                  background: '#0f172a', border: '1px solid rgba(148,163,184,0.15)', color: '#cbd5e1',
                  textAlign: 'center',
                }}
              />
            )}
          </div>
          )
        })}
      </div>
    </div>
  )
}

const CELL_COLOURS: Record<string, string> = { blue: '#60a5fa', red: '#f87171', green: '#4ade80' }

function TosCheck({ table }: { table: TosCheckTable }) {
  if (table.error) {
    return (
      <div style={{ fontSize: 10, color: '#f87171', fontFamily: MONO, marginTop: 6 }}>
        {table.symbol} {table.timeframe}: {table.error}
      </div>
    )
  }
  return (
    <div style={{ marginTop: 8, overflowX: 'auto' }}>
      <div style={{ fontSize: 10, color: '#94a3b8', fontWeight: 700, marginBottom: 4 }}>
        {table.symbol} {table.timeframe} — last closed candles, newest first. Hover the same candles in TOS to compare.
      </div>
      <table style={{ borderCollapse: 'collapse', fontSize: 10, fontFamily: MONO }}>
        <thead>
          <tr>
            {table.columns.map(c => (
              <th key={c.key} style={{ padding: '2px 8px', color: '#64748b', textAlign: 'right', fontWeight: 600, whiteSpace: 'nowrap' }}>
                {c.label}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {table.rows.map((row, i) => (
            <tr key={i} style={{ background: i === 0 ? 'rgba(125,211,252,0.06)' : 'transparent' }}>
              {table.columns.map(c => {
                const v = row[c.key]
                const s = v === null || v === undefined ? '—' : String(v)
                return (
                  <td key={c.key} style={{
                    padding: '2px 8px', textAlign: 'right', whiteSpace: 'nowrap',
                    color: CELL_COLOURS[s] || (s.includes('BULL') ? '#86efac' : s.includes('BEAR') ? '#fca5a5' : '#cbd5e1'),
                  }}>
                    {s}
                  </td>
                )
              })}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  )
}

function TestResultPanel({ result }: { result: TestResult }) {
  const tested = result.status === 'tested'
  return (
    <div style={{
      padding: '12px 14px', borderRadius: 8, marginTop: 10,
      background: result.passed
        ? 'linear-gradient(135deg, rgba(74,222,128,0.06) 0%, rgba(74,222,128,0.02) 100%)'
        : 'linear-gradient(135deg, rgba(248,113,113,0.06) 0%, rgba(248,113,113,0.02) 100%)',
      border: `1px solid ${result.passed ? 'rgba(74,222,128,0.2)' : 'rgba(248,113,113,0.2)'}`,
    }}>
      <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 8 }}>
        <span style={{ fontSize: 16 }}>{result.passed ? '✅' : tested ? '❌' : '⚠️'}</span>
        <span style={{ fontSize: 12, fontWeight: 700, color: result.passed ? '#4ade80' : '#f87171' }}>
          {result.passed ? 'ALL RULES PASSED' : tested ? 'NOT ALL RULES PASS' : result.status === 'no_data' ? 'NO DATA' : 'TEST FAILED'}
        </span>
        {result.price > 0 && (
          <span style={{ fontSize: 10, color: '#64748b', fontFamily: MONO }}>@ ${result.price.toFixed(2)}</span>
        )}
      </div>
      {result.message && (
        <div style={{ fontSize: 10, color: '#fca5a5', fontFamily: MONO, marginBottom: 6 }}>{result.message}</div>
      )}
      {(result.data || []).map((s, i) => (
        <div key={i} style={{ fontSize: 10, color: '#64748b', fontFamily: MONO, padding: '1px 0' }}>
          {s.symbol} {s.timeframe}: {s.last_closed ? `last closed candle ${s.last_closed}` : 'no candles'}
          {' · '}{s.bars} bars · {s.source}{s.error ? ` · ${s.error}` : ''}
        </div>
      ))}
      {result.rules.map((r, i) => (
        <div key={i} style={{ display: 'flex', alignItems: 'center', gap: 6, padding: '3px 0', fontSize: 10 }}>
          <span style={{ color: r.passed ? '#4ade80' : '#f87171', fontWeight: 700 }}>
            {r.passed ? '✓' : '✗'}
          </span>
          <span style={{ color: '#94a3b8', fontFamily: MONO }}>{r.name || r.type}</span>
          <span style={{ color: '#475569', fontFamily: MONO, flex: 1 }}>{r.error || r.value}</span>
        </div>
      ))}
      {(result.notes || []).map((n, i) => (
        <div key={i} style={{ fontSize: 9, color: '#eab308', fontFamily: SANS, marginTop: 4 }}>{n}</div>
      ))}
      {(result.tos_check || []).map((t, i) => <TosCheck key={i} table={t} />)}
    </div>
  )
}

// ── Main Component ───────────────────────────────────────────────────────────

export function CustomScannerBuilder({ showToast, editScannerId, onEditDone, prefillData }: {
  showToast: (tone: 'ok' | 'err', msg: string) => void
  editScannerId?: string | null
  onEditDone?: () => void
  prefillData?: { scannerId: string; name: string; direction: string; symbol: string } | null
}) {
  const queryClient = useQueryClient()
  const [scanners, setScanners] = useState<CustomScanner[]>([])
  const [loading, setLoading] = useState(true)
  const [showBuilder, setShowBuilder] = useState(false)
  const [editingId, setEditingId] = useState<string | null>(null)

  // Builder state
  const [scannerId, setScannerId] = useState('')
  const [scannerName, setScannerName] = useState('')
  const [direction, setDirection] = useState('CALL')
  const [symbol, setSymbol] = useState('ES')
  const [timeframe, setTimeframe] = useState('5 mins')
  const [cooldown, setCooldown] = useState(300)
  const [holdMinutes, setHoldMinutes] = useState(0)
  const [description, setDescription] = useState('')
  const [session, setSession] = useState('RTH')
  const [sessionStart, setSessionStart] = useState('09:30')
  const [sessionEnd, setSessionEnd] = useState('16:00')
  const [rules, setRules] = useState<Rule[]>([])
  const [testResult, setTestResult] = useState<TestResult | null>(null)
  const [testing, setTesting] = useState(false)
  const [saving, setSaving] = useState(false)
  // Rule catalogue from the engine: labels, descriptions and the exact dropdown choices.
  const [ruleInfo, setRuleInfo] = useState<Record<string, RuleType>>({})

  useEffect(() => {
    fetch('/api/custom-scanners/rule-types')
      .then(r => (r.ok ? r.json() : null))
      .then(j => {
        if (!j?.rule_types) return
        const m: Record<string, RuleType> = {}
        for (const rt of j.rule_types as RuleType[]) m[rt.type] = rt
        setRuleInfo(m)
      })
      .catch(() => { /* builder still works with local labels */ })
  }, [])

  // Fetch scanners
  const fetchScanners = useCallback(async () => {
    try {
      const res = await fetch('/api/custom-scanners')
      if (res.ok) {
        const json = await res.json()
        setScanners(json.scanners || [])
      }
    } catch { /* ignore */ }
    finally { setLoading(false) }
  }, [])

  useEffect(() => { fetchScanners() }, [fetchScanners])

  // Auto-open edit mode when editScannerId is set from parent (scanner table Edit button)
  useEffect(() => {
    if (!editScannerId) return
    // Fetch fresh scanner data and open editor
    const loadAndEdit = async () => {
      try {
        const res = await fetch(`/api/custom-scanners/${editScannerId}`)
        if (!res.ok) {
          showToast('err', `Scanner "${editScannerId}" not found`)
          onEditDone?.()
          return
        }
        const data = await res.json()
        setEditingId(data.scanner_id)
        setScannerId(data.scanner_id)
        setScannerName(data.name)
        setDirection(data.direction)
        setSymbol(data.symbol)
        setTimeframe(data.timeframe)
        setCooldown(data.cooldown_seconds)
        setHoldMinutes(data.hold_minutes ?? 0)
        setDescription(data.description || '')
        setSession(data.session || 'RTH')
        setSessionStart(data.session_start || '09:30')
        setSessionEnd(data.session_end || '16:00')
        setRules(data.rules || [])
        setTestResult(null)
        setShowBuilder(true)
      } catch {
        showToast('err', 'Failed to load scanner for editing')
        onEditDone?.()
      }
    }
    loadAndEdit()
  }, [editScannerId])

  // Auto-open builder in create mode with pre-filled data (for legacy scanners without rule definitions)
  useEffect(() => {
    if (!prefillData) return
    // Reset all fields first
    setEditingId(null)
    setTestResult(null)
    setRules([])
    setTimeframe('5 mins')
    setCooldown(300)
    setHoldMinutes(0)
    setDescription('')
    setSession('RTH')
    setSessionStart('09:30')
    setSessionEnd('16:00')
    // Apply prefill
    setScannerId(prefillData.scannerId)
    setScannerName(prefillData.name)
    setDirection(prefillData.direction)
    setSymbol(prefillData.symbol)
    setShowBuilder(true)
    onEditDone?.()
  }, [prefillData])

  // Reset builder
  const resetBuilder = () => {
    setScannerId('')
    setScannerName('')
    setDirection('CALL')
    setSymbol('ES')
    setTimeframe('5 mins')
    setCooldown(300)
    setHoldMinutes(0)
    setDescription('')
    setSession('RTH')
    setSessionStart('09:30')
    setSessionEnd('16:00')
    setRules([])
    setTestResult(null)
    setEditingId(null)
    onEditDone?.()
  }

  // Open builder for editing
  const editScanner = (s: CustomScanner) => {
    setEditingId(s.scanner_id)
    setScannerId(s.scanner_id)
    setScannerName(s.name)
    setDirection(s.direction)
    setSymbol(s.symbol)
    setTimeframe(s.timeframe)
    setCooldown(s.cooldown_seconds)
    setHoldMinutes(s.hold_minutes ?? 0)
    setDescription(s.description)
    setSession(s.session || 'RTH')
    setSessionStart(s.session_start || '09:30')
    setSessionEnd(s.session_end || '16:00')
    setRules(s.rules)
    setTestResult(null)
    setShowBuilder(true)
  }

  // Add a rule
  const addRule = (type: string) => {
    const params = DEFAULT_PARAMS[type] || {}
    setRules([...rules, { type, params: { ...params } }])
  }

  // Remove a rule
  const removeRule = (index: number) => {
    setRules(rules.filter((_, i) => i !== index))
  }

  // Update rule params
  const updateRuleParams = (index: number, params: Record<string, unknown>) => {
    setRules(rules.map((r, i) => i === index ? { ...r, params } : r))
  }

  // Save scanner
  const saveScanner = async () => {
    if (!scannerName.trim()) { showToast('err', 'Scanner name is required'); return }
    if (rules.length === 0) { showToast('err', 'Add at least one rule'); return }

    const autoId = scannerId || scannerName.trim().toLowerCase().replace(/[^a-z0-9]+/g, '_').replace(/^_|_$/g, '').slice(0, 49)
    if (!autoId || autoId.length < 2) { showToast('err', 'Scanner name too short'); return }

    setSaving(true)
    try {
      const payload = {
        scanner_id: autoId,
        name: scannerName.trim(),
        direction,
        symbol,
        timeframe,
        rules,
        cooldown_seconds: cooldown,
        hold_minutes: holdMinutes,
        description: description.trim(),
        session,
        session_start: sessionStart,
        session_end: sessionEnd,
      }

      const url = editingId
        ? `/api/custom-scanners/${editingId}`
        : '/api/custom-scanners'
      const method = editingId ? 'PUT' : 'POST'

      const res = await fetch(url, {
        method,
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(editingId ? { ...payload, scanner_id: undefined } : payload),
      })

      if (!res.ok) {
        const err = await res.json()
        throw new Error(err.detail || 'Save failed')
      }

      const saved = await res.json().catch(() => ({}))
      const realName = saved?.scanner?.scanner_name || strategyScannerName(autoId, direction)
      showToast('ok', editingId
        ? `Scanner updated (${realName})`
        : `Scanner created: ${realName}. Add it to a strategy's ${direction} scanners to trade it.`)
      // Surface lane-wiring warning so the user knows the scanner won't trade
      // until it's added to a strategy lane (no silent no-fire).
      if (saved && saved.warning) {
        showToast('err', saved.warning)
      }
      resetBuilder()
      setShowBuilder(false)
      fetchScanners()
      // Invalidate React Query scanner cache so strategy builder sees the new scanner immediately
      queryClient.invalidateQueries({ queryKey: ['scanners'] })
      queryClient.refetchQueries({ queryKey: ['scanners'] })
    } catch (e: unknown) {
      showToast('err', (e as Error).message || 'Save failed')
    } finally {
      setSaving(false)
    }
  }

  // Test scanner — always the rules as they are on screen (saved or not), so an
  // edit can be checked before it is saved. Runs on the bars the live scanner uses.
  const testScanner = async () => {
    if (rules.length === 0) { showToast('err', 'Add rules first'); return }

    setTesting(true)
    try {
      const res = await fetch('/api/custom-scanners/test-rules', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          direction,
          symbol,
          timeframe,
          rules,
          session,
          session_start: sessionStart,
          session_end: sessionEnd,
        }),
      })
      if (res.ok) {
        const result = await res.json()
        setTestResult(result)
      } else {
        const err = await res.json().catch(() => ({ detail: 'Test failed' }))
        showToast('err', err.detail || 'Test failed')
      }
    } catch {
      showToast('err', 'Test request failed')
    } finally {
      setTesting(false)
    }
  }

  // Delete scanner
  const deleteScanner = async (id: string) => {
    if (!confirm('Delete this custom scanner?')) return
    try {
      const res = await fetch(`/api/custom-scanners/${id}`, { method: 'DELETE' })
      if (res.status === 409) {
        // F3: Scanner referenced by strategies — show dependency details
        const err = await res.json().catch(() => ({ detail: 'Scanner is referenced by strategies' }))
        showToast('err', err.detail || 'Cannot delete: scanner is used by active strategies')
        return
      }
      if (res.ok) {
        showToast('ok', 'Scanner deleted')
        fetchScanners()
        // Invalidate scanner catalog so strategy builder reflects deletion immediately
        queryClient.invalidateQueries({ queryKey: ['scanners'] })
        queryClient.refetchQueries({ queryKey: ['scanners'] })
      } else {
        const err = await res.json().catch(() => ({ detail: 'Delete failed' }))
        showToast('err', err.detail || 'Delete failed')
      }
    } catch {
      showToast('err', 'Delete failed')
    }
  }

  // Toggle enabled
  const toggleEnabled = async (id: string, enabled: boolean) => {
    try {
      await fetch(`/api/custom-scanners/${id}`, {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ enabled }),
      })
      fetchScanners()
      queryClient.invalidateQueries({ queryKey: ['scanners'] })
    } catch { /* ignore */ }
  }

  return (
    <div style={{ marginBottom: 20 }}>
      {/* Section Header */}
      <div style={{
        display: 'flex', justifyContent: 'space-between', alignItems: 'center',
        marginBottom: 12, padding: '12px 16px', borderRadius: 10,
        background: 'linear-gradient(135deg, rgba(201,168,76,0.06) 0%, rgba(201,168,76,0.02) 100%)',
        border: '1px solid rgba(201,168,76,0.15)',
      }}>
        <div>
          <div style={{ fontSize: 13, fontWeight: 700, color: '#c9a84c', fontFamily: SANS }}>
            🧪 Custom Scanner Builder
          </div>
          <div style={{ fontSize: 10, color: '#64748b', marginTop: 2 }}>
            Create scanners from indicator combinations — no code required. Add a scanner to a strategy's CALL or PUT scanners to trade it.
          </div>
        </div>
        <button
          onClick={() => { resetBuilder(); setShowBuilder(!showBuilder) }}
          style={{
            padding: '8px 16px', borderRadius: 6, fontSize: 11, fontWeight: 700, fontFamily: MONO,
            background: showBuilder ? 'rgba(248,113,113,0.1)' : 'rgba(201,168,76,0.12)',
            border: `1px solid ${showBuilder ? 'rgba(248,113,113,0.3)' : 'rgba(201,168,76,0.3)'}`,
            color: showBuilder ? '#f87171' : '#c9a84c', cursor: 'pointer',
          }}
        >
          {showBuilder ? '✕ Close' : '+ Create Scanner'}
        </button>
      </div>

      {/* Existing Custom Scanners List — HIDDEN (unified into the Scanner Toggle table below) */}
      {/* The toggle table has Edit buttons that open this builder for editing */}

      {/* Builder Panel */}
      {showBuilder && (
        <div style={{
          padding: '16px 18px', borderRadius: 12,
          background: 'linear-gradient(145deg, rgba(15,23,42,0.95) 0%, rgba(30,41,59,0.7) 100%)',
          border: '1px solid rgba(201,168,76,0.2)',
        }}>
          {/* Identity Row */}
          <div style={{ marginBottom: 12 }}>
            <label style={{ fontSize: 9, color: '#64748b', fontWeight: 700, textTransform: 'uppercase', letterSpacing: '0.5px' }}>Scanner Name</label>
            <input
              value={scannerName}
              onChange={e => {
                setScannerName(e.target.value)
                // Auto-generate scanner_id from name
                if (!editingId) {
                  const id = e.target.value.trim().toLowerCase().replace(/[^a-z0-9]+/g, '_').replace(/^_|_$/g, '').slice(0, 49)
                  setScannerId(id)
                }
              }}
              placeholder="e.g. ES Morning EMA Cross"
              disabled={!!editingId}
              style={{
                width: '100%', marginTop: 4, padding: '10px 12px', borderRadius: 8,
                background: '#0f172a', border: '1px solid rgba(148,163,184,0.15)',
                color: '#cbd5e1', fontSize: 13, fontFamily: SANS,
              }}
            />
            {scannerId && (
              <div style={{ fontSize: 9, color: '#475569', marginTop: 4, fontFamily: MONO }}>
                ID: {scannerId}
              </div>
            )}
          </div>

          {/* Config Row */}
          <div style={{
            display: 'flex', gap: 10, marginBottom: 14, flexWrap: 'wrap',
            padding: '10px 14px', borderRadius: 8,
            background: 'rgba(15,23,42,0.5)', border: '1px solid rgba(148,163,184,0.06)',
            alignItems: 'center',
          }}>
            {/* Direction */}
            <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
              <span style={{ fontSize: 9, color: '#475569', fontWeight: 600, marginRight: 4 }}>DIR</span>
              {DIRECTIONS.map(d => (
                <button key={d} onClick={() => setDirection(d)} style={{
                  padding: '6px 14px', borderRadius: 6, fontSize: 11, fontWeight: 800, fontFamily: MONO,
                  background: direction === d ? (d === 'CALL' ? 'rgba(74,222,128,0.15)' : 'rgba(248,113,113,0.15)') : 'rgba(15,23,42,0.8)',
                  border: `1px solid ${direction === d ? (d === 'CALL' ? 'rgba(74,222,128,0.5)' : 'rgba(248,113,113,0.5)') : 'rgba(148,163,184,0.1)'}`,
                  color: direction === d ? (d === 'CALL' ? '#4ade80' : '#f87171') : '#475569',
                  cursor: 'pointer', transition: 'all 0.15s ease',
                }}>
                  {d === 'CALL' ? '▲' : '▼'} {d}
                </button>
              ))}
            </div>

            <div style={{ width: 1, height: 24, background: 'rgba(148,163,184,0.1)' }} />

            {/* Symbol */}
            <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
              <span style={{ fontSize: 9, color: '#475569', fontWeight: 600 }}>SYMBOL</span>
              <select value={symbol} onChange={e => setSymbol(e.target.value)} style={{
                padding: '6px 12px', borderRadius: 6, fontSize: 11, fontFamily: MONO, fontWeight: 700,
                background: '#0f172a', border: '1px solid rgba(148,163,184,0.2)',
                color: SYMBOL_COLORS[symbol] || '#cbd5e1', cursor: 'pointer',
              }}>
                {SYMBOLS.map(s => <option key={s} value={s}>{s}</option>)}
              </select>
            </div>

            <div style={{ width: 1, height: 24, background: 'rgba(148,163,184,0.1)' }} />

            {/* Timeframe */}
            <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
              <span style={{ fontSize: 9, color: '#475569', fontWeight: 600 }}>TF</span>
              <select value={timeframe} onChange={e => setTimeframe(e.target.value)} style={{
                padding: '6px 12px', borderRadius: 6, fontSize: 11, fontFamily: MONO,
                background: '#0f172a', border: '1px solid rgba(148,163,184,0.2)', color: '#cbd5e1',
                cursor: 'pointer',
              }}>
                {TIMEFRAMES.map(t => <option key={t} value={t}>{t}</option>)}
              </select>
            </div>

            <div style={{ width: 1, height: 24, background: 'rgba(148,163,184,0.1)' }} />

            {/* Cooldown */}
            <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
              <span style={{ fontSize: 9, color: '#475569', fontWeight: 600 }}>COOLDOWN</span>
              <input type="number" value={Math.round(cooldown / 60)} min={1} max={120}
                onChange={e => setCooldown(Number(e.target.value) * 60)}
                style={{
                  width: 44, padding: '5px 6px', borderRadius: 5, fontSize: 11, fontFamily: MONO,
                  background: '#0f172a', border: '1px solid rgba(148,163,184,0.2)', color: '#cbd5e1',
                  textAlign: 'center',
                }}
              />
              <span style={{ fontSize: 9, color: '#475569' }}>min</span>
            </div>

            <div style={{ width: 1, height: 24, background: 'rgba(148,163,184,0.1)' }} />

            {/* Hold (armed window) */}
            <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}
              title="After all rules pass, keep sending the signal for this many minutes (0 = off) so the strategy's VOG check can catch a retest entry, e.g. option price under a rising SMA18.">
              <span style={{ fontSize: 9, color: '#475569', fontWeight: 600 }}>HOLD</span>
              <input type="number" value={holdMinutes} min={0} max={120}
                onChange={e => setHoldMinutes(Math.max(0, Math.min(120, Number(e.target.value))))}
                style={{
                  width: 44, padding: '5px 6px', borderRadius: 5, fontSize: 11, fontFamily: MONO,
                  background: '#0f172a', border: '1px solid rgba(148,163,184,0.2)', color: '#cbd5e1',
                  textAlign: 'center',
                }}
              />
              <span style={{ fontSize: 9, color: '#475569' }}>min</span>
            </div>
            <div style={{ width: 1, height: 24, background: 'rgba(148,163,184,0.1)' }} />
            {/* Session (RTH / ETH / CUSTOM / ANY) */}
            <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
              <span style={{ fontSize: 9, color: '#475569', fontWeight: 600 }} title="RTH = 09:30-16:00 ET · ETH = overnight/extended · CUSTOM = your window · ANY = no time gate">SESSION</span>
              <select value={session} onChange={e => setSession(e.target.value)} style={{
                padding: '6px 12px', borderRadius: 6, fontSize: 11, fontFamily: MONO, fontWeight: 700,
                background: '#0f172a', border: '1px solid rgba(148,163,184,0.2)',
                color: session === 'RTH' ? '#4ade80' : session === 'ETH' ? '#60a5fa' : session === 'CUSTOM' ? '#eab308' : '#94a3b8',
                cursor: 'pointer',
              }}>
                {['RTH', 'ETH', 'CUSTOM', 'ANY'].map(s => <option key={s} value={s}>{s}</option>)}
              </select>
              {session === 'CUSTOM' && (
                <>
                  <input type="time" value={sessionStart} onChange={e => setSessionStart(e.target.value)} style={{
                    padding: '5px 6px', borderRadius: 5, fontSize: 11, fontFamily: MONO,
                    background: '#0f172a', border: '1px solid rgba(148,163,184,0.2)', color: '#cbd5e1',
                  }} />
                  <span style={{ fontSize: 9, color: '#475569' }}>→</span>
                  <input type="time" value={sessionEnd} onChange={e => setSessionEnd(e.target.value)} style={{
                    padding: '5px 6px', borderRadius: 5, fontSize: 11, fontFamily: MONO,
                    background: '#0f172a', border: '1px solid rgba(148,163,184,0.2)', color: '#cbd5e1',
                  }} />
                  <span style={{ fontSize: 9, color: '#475569' }}>ET</span>
                </>
              )}
            </div>
          </div>

          {/* Generated Scanner Name Preview */}
          {scannerId && (
            <div style={{
              padding: '6px 10px', borderRadius: 5, marginBottom: 12,
              background: 'rgba(201,168,76,0.04)', border: '1px solid rgba(201,168,76,0.1)',
              fontSize: 10, fontFamily: MONO, color: '#c9a84c',
            }}>
              Strategy scanner name: <strong>{strategyScannerName(scannerId, direction)}</strong>
              <span style={{ color: '#475569', marginLeft: 8 }}>← pick this in a strategy's {direction} scanners</span>
            </div>
          )}

          {/* Rule Picker */}
          <div style={{ marginBottom: 12 }}>
            <div style={{ fontSize: 10, color: '#64748b', fontWeight: 700, marginBottom: 8, textTransform: 'uppercase', letterSpacing: '0.5px' }}>
              Add Rules (AND logic — all must pass to fire)
            </div>
            <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
              {Object.entries(RULE_CATEGORIES).map(([cat, types]) => {
                const catColors: Record<string, string> = {
                  Trend: '#3b82f6', Momentum: '#8b5cf6', Volatility: '#f59e0b',
                  Pattern: '#10b981', 'Cross-Market': '#06b6d4', 'Veera Rules': '#c9a84c',
                }
                const color = catColors[cat] || '#64748b'
                return (
                  <div key={cat} style={{
                    padding: '8px 12px', borderRadius: 8,
                    background: `${color}08`,
                    border: `1px solid ${color}20`,
                  }}>
                    <div style={{
                      fontSize: 9, fontWeight: 700, color, fontFamily: MONO,
                      textTransform: 'uppercase', letterSpacing: '0.8px', marginBottom: 6,
                    }}>
                      {cat}
                    </div>
                    <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4 }}>
                      {types.map(type => (
                        <button key={type} onClick={() => addRule(type)} title={ruleInfo[type]?.description || type} style={{
                          padding: '5px 10px', borderRadius: 5, fontSize: 10, fontFamily: SANS,
                          fontWeight: 600,
                          background: 'rgba(15,23,42,0.8)',
                          border: `1px solid ${color}33`,
                          color: '#cbd5e1', cursor: 'pointer', whiteSpace: 'nowrap',
                          transition: 'all 0.15s ease',
                        }}
                        onMouseEnter={e => {
                          (e.currentTarget as HTMLElement).style.borderColor = `${color}88`;
                          (e.currentTarget as HTMLElement).style.color = color;
                          (e.currentTarget as HTMLElement).style.background = `${color}15`;
                        }}
                        onMouseLeave={e => {
                          (e.currentTarget as HTMLElement).style.borderColor = `${color}33`;
                          (e.currentTarget as HTMLElement).style.color = '#cbd5e1';
                          (e.currentTarget as HTMLElement).style.background = 'rgba(15,23,42,0.8)';
                        }}
                        >
                          + {ruleInfo[type]?.label || type.replace(/_/g, ' ').replace(/\b\w/g, c => c.toUpperCase())}
                        </button>
                      ))}
                    </div>
                  </div>
                )
              })}
            </div>
          </div>

          {/* Active Rules */}
          {rules.length > 0 && (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 6, marginBottom: 12 }}>
              <div style={{ fontSize: 10, color: '#94a3b8', fontWeight: 700 }}>
                {rules.length} Rule{rules.length > 1 ? 's' : ''} (ALL must pass to fire signal)
              </div>
              {rules.map((rule, i) => (
                <RuleCard
                  key={i}
                  rule={rule}
                  index={i}
                  info={ruleInfo[rule.type]}
                  onRemove={() => removeRule(i)}
                  onUpdate={(params) => updateRuleParams(i, params)}
                />
              ))}
            </div>
          )}

          {/* Test Result */}
          {testResult && <TestResultPanel result={testResult} />}

          {/* Actions */}
          <div style={{
            display: 'flex', gap: 8, marginTop: 14, paddingTop: 14,
            borderTop: '1px solid rgba(148,163,184,0.08)',
          }}>
            <button onClick={saveScanner} disabled={saving || rules.length === 0} style={{
              padding: '10px 20px', borderRadius: 8, fontSize: 12, fontWeight: 700,
              background: rules.length > 0 ? 'rgba(74,222,128,0.15)' : 'rgba(74,222,128,0.05)',
              border: `1px solid ${rules.length > 0 ? 'rgba(74,222,128,0.4)' : 'rgba(74,222,128,0.1)'}`,
              color: rules.length > 0 ? '#4ade80' : '#334155',
              cursor: rules.length > 0 ? 'pointer' : 'not-allowed',
              fontFamily: SANS, transition: 'all 0.15s ease',
            }}>
              {saving ? '⏳ Saving...' : editingId ? '💾 Update Scanner' : '💾 Create Scanner'}
            </button>
            {rules.length > 0 && (
              <button onClick={testScanner} disabled={testing}
                title="Evaluates these rules now on the last closed candles the live scanner uses (broker history when the market is closed). Never sends a signal."
                style={{
                padding: '10px 20px', borderRadius: 8, fontSize: 12, fontWeight: 700,
                background: 'rgba(125,211,252,0.1)', border: '1px solid rgba(125,211,252,0.3)',
                color: '#7dd3fc', cursor: testing ? 'wait' : 'pointer', fontFamily: SANS,
              }}>
                {testing ? '⏳ Testing…' : '🧪 Test Now (last closed candles)'}
              </button>
            )}
            <button onClick={() => { resetBuilder(); setShowBuilder(false) }} style={{
              padding: '10px 20px', borderRadius: 8, fontSize: 12, fontWeight: 700,
              background: 'transparent', border: '1px solid rgba(148,163,184,0.15)',
              color: '#64748b', cursor: 'pointer', fontFamily: SANS,
            }}>
              Cancel
            </button>
          </div>
        </div>
      )}
    </div>
  )
}
