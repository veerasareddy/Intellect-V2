/**
 * DiscoveryTab — Pattern Mining Discovery interface
 *
 * Mining control panel, results filter bar, sortable results table,
 * and pattern detail panel integration.
 *
 * Requirements: REQ-8
 */

import { useState, useEffect, useCallback } from 'react'
import { usePatternMinerStore, type MiningConfig, type RankedPattern } from '../store/patternMinerStore'
import { PatternDetailPanel } from './PatternDetailPanel'

// ─── Design tokens (matching LabsPage) ───────────────────────────────────────
const T = {
  bgDeep:  '#0b1120',
  border:  '#1e293b',
  gold:    '#c9a84c',
  goldDim: '#c9a84c22',
  cyan:    '#22d3ee',
  green:   '#4ade80',
  purple:  '#a78bfa',
  muted:   '#94a3b8',
  dim:     '#64748b',
  font:    "'SF Mono','Fira Code','Consolas',monospace",
}

// ─── Constants ────────────────────────────────────────────────────────────────
const AVAILABLE_SYMBOLS = ['SPX', 'ES', 'SPY', 'NQ', 'VIX']
const AVAILABLE_TIMEFRAMES = ['1_min', '2_mins', '5_mins', '10_mins', '30_mins']
const TIME_WINDOWS = [
  { value: '', label: 'All' },
  { value: '09:30-10:30', label: '09:30–10:30' },
  { value: '10:30-12:00', label: '10:30–12:00' },
  { value: '12:00-14:00', label: '12:00–14:00' },
  { value: '14:00-15:30', label: '14:00–15:30' },
]

const SORT_OPTIONS = [
  { value: 'composite_score', label: 'Composite Score' },
  { value: 'win_rate', label: 'Win Rate' },
  { value: 'profit_factor', label: 'Profit Factor' },
  { value: 'sample_size', label: 'Sample Size' },
  { value: 'consistency', label: 'Consistency' },
]

// ─── Inline styles ────────────────────────────────────────────────────────────
const styles = {
  container: {
    padding: '16px 20px',
    fontFamily: T.font,
    color: '#e2e8f0',
    minHeight: '80vh',
  } as React.CSSProperties,
  section: {
    background: '#0f172a',
    border: `1px solid ${T.border}`,
    borderRadius: 8,
    padding: '14px 16px',
    marginBottom: 14,
  } as React.CSSProperties,
  sectionTitle: {
    fontSize: 11,
    fontWeight: 700,
    color: T.gold,
    letterSpacing: '1px',
    marginBottom: 10,
    textTransform: 'uppercase' as const,
  } as React.CSSProperties,
  formRow: {
    display: 'flex',
    flexWrap: 'wrap' as const,
    gap: 12,
    alignItems: 'flex-end',
  } as React.CSSProperties,
  formGroup: {
    display: 'flex',
    flexDirection: 'column' as const,
    gap: 4,
  } as React.CSSProperties,
  label: {
    fontSize: 10,
    color: T.muted,
    fontWeight: 600,
  } as React.CSSProperties,
  input: {
    background: '#1e293b',
    border: `1px solid ${T.border}`,
    borderRadius: 4,
    padding: '5px 8px',
    fontSize: 11,
    color: '#e2e8f0',
    fontFamily: T.font,
    width: 110,
  } as React.CSSProperties,
  select: {
    background: '#1e293b',
    border: `1px solid ${T.border}`,
    borderRadius: 4,
    padding: '5px 8px',
    fontSize: 11,
    color: '#e2e8f0',
    fontFamily: T.font,
    minWidth: 100,
  } as React.CSSProperties,
  button: {
    background: `linear-gradient(135deg, ${T.green}22, ${T.green}44)`,
    border: `1px solid ${T.green}66`,
    borderRadius: 5,
    padding: '6px 16px',
    fontSize: 11,
    fontWeight: 700,
    color: T.green,
    cursor: 'pointer',
    fontFamily: T.font,
  } as React.CSSProperties,
  buttonDisabled: {
    opacity: 0.5,
    cursor: 'not-allowed',
  } as React.CSSProperties,
  progressBar: {
    width: '100%',
    height: 6,
    background: '#1e293b',
    borderRadius: 3,
    overflow: 'hidden' as const,
    marginTop: 8,
  } as React.CSSProperties,
  progressFill: {
    height: '100%',
    background: `linear-gradient(90deg, ${T.green}, ${T.cyan})`,
    borderRadius: 3,
    transition: 'width 0.3s ease',
  } as React.CSSProperties,
  table: {
    width: '100%',
    borderCollapse: 'collapse' as const,
    fontSize: 11,
  } as React.CSSProperties,
  th: {
    textAlign: 'left' as const,
    padding: '8px 8px',
    borderBottom: `1px solid ${T.border}`,
    color: T.muted,
    fontSize: 10,
    fontWeight: 700,
    cursor: 'pointer',
    userSelect: 'none' as const,
    whiteSpace: 'nowrap' as const,
  } as React.CSSProperties,
  td: {
    padding: '7px 8px',
    borderBottom: `1px solid ${T.border}22`,
    whiteSpace: 'nowrap' as const,
  } as React.CSSProperties,
  row: {
    cursor: 'pointer',
    transition: 'background 0.1s',
  } as React.CSSProperties,
  deployBtn: {
    background: `${T.cyan}22`,
    border: `1px solid ${T.cyan}55`,
    borderRadius: 4,
    padding: '3px 8px',
    fontSize: 10,
    color: T.cyan,
    cursor: 'pointer',
    fontFamily: T.font,
    fontWeight: 600,
  } as React.CSSProperties,
  chip: {
    display: 'inline-block',
    padding: '2px 6px',
    borderRadius: 3,
    fontSize: 9,
    fontWeight: 700,
  } as React.CSSProperties,
}

// ─── Helper: format percentage ────────────────────────────────────────────────
function pct(v: number): string {
  return `${(v * 100).toFixed(1)}%`
}

// ═══════════════════════════════════════════════════════════════════════════════
// Component
// ═══════════════════════════════════════════════════════════════════════════════

export function DiscoveryTab() {
  const {
    jobStatus, progress, currentPhase, error, results,
    selectedPattern, filters,
    startMining, pollStatus, fetchResults, selectPattern,
    deployPattern, setFilter,
  } = usePatternMinerStore()

  // ─── Mining config form state ─────────────────────────────────────────
  const [config, setConfig] = useState<MiningConfig>({
    symbols: ['SPX', 'ES', 'SPY', 'NQ'],
    timeframes: ['5_mins', '10_mins'],
    startDate: '2020-01-01',
    endDate: '2026-06-30',
    minOccurrences: 50,
    minWr: 0.60,
    minPf: 1.5,
    topN: 50,
  })

  // ─── Sort state ───────────────────────────────────────────────────────
  const [sortCol, setSortCol] = useState<string>('compositeScore')
  const [sortDir, setSortDir] = useState<'asc' | 'desc'>('desc')

  // ─── Polling interval (2s) when job is running ────────────────────────
  useEffect(() => {
    if (jobStatus !== 'running') return
    const timer = setInterval(() => { pollStatus() }, 2000)
    return () => clearInterval(timer)
  }, [jobStatus, pollStatus])

  // ─── Fetch results when filters change (only if completed) ────────────
  useEffect(() => {
    if (jobStatus === 'completed') {
      fetchResults()
    }
  }, [filters, jobStatus, fetchResults])

  // ─── Handlers ─────────────────────────────────────────────────────────
  const handleRun = useCallback(() => {
    if (jobStatus === 'running') return
    startMining(config)
  }, [config, jobStatus, startMining])

  const handleSort = useCallback((col: string) => {
    if (sortCol === col) {
      setSortDir(d => d === 'asc' ? 'desc' : 'asc')
    } else {
      setSortCol(col)
      setSortDir('desc')
    }
  }, [sortCol])

  // ─── Sort results ─────────────────────────────────────────────────────
  const sortedResults = [...results].sort((a, b) => {
    const aVal = a[sortCol as keyof RankedPattern] as number
    const bVal = b[sortCol as keyof RankedPattern] as number
    return sortDir === 'desc' ? bVal - aVal : aVal - bVal
  })

  const handleDeploy = useCallback((e: React.MouseEvent, patternId: string) => {
    e.stopPropagation()
    if (confirm('Deploy this pattern to paper trading?')) {
      deployPattern(patternId)
    }
  }, [deployPattern])

  // ─── Render ───────────────────────────────────────────────────────────
  return (
    <div style={styles.container}>
      {/* Detail panel overlay */}
      {selectedPattern && <PatternDetailPanel />}

      {/* ═══ Mining Control Panel ═══ */}
      <div style={styles.section}>
        <div style={styles.sectionTitle}>⛏ Mining Control</div>
        <div style={styles.formRow}>
          <div style={styles.formGroup}>
            <span style={styles.label}>Symbols</span>
            <select
              multiple
              style={{ ...styles.select, height: 60, width: 100 }}
              value={config.symbols}
              onChange={e => {
                const selected = Array.from(e.target.selectedOptions, o => o.value)
                setConfig(c => ({ ...c, symbols: selected }))
              }}
            >
              {AVAILABLE_SYMBOLS.map(s => <option key={s} value={s}>{s}</option>)}
            </select>
          </div>

          <div style={styles.formGroup}>
            <span style={styles.label}>Timeframes</span>
            <select
              multiple
              style={{ ...styles.select, height: 60, width: 110 }}
              value={config.timeframes}
              onChange={e => {
                const selected = Array.from(e.target.selectedOptions, o => o.value)
                setConfig(c => ({ ...c, timeframes: selected }))
              }}
            >
              {AVAILABLE_TIMEFRAMES.map(tf => <option key={tf} value={tf}>{tf}</option>)}
            </select>
          </div>

          <div style={styles.formGroup}>
            <span style={styles.label}>Start Date</span>
            <input
              type="date"
              style={styles.input}
              value={config.startDate}
              onChange={e => setConfig(c => ({ ...c, startDate: e.target.value }))}
            />
          </div>

          <div style={styles.formGroup}>
            <span style={styles.label}>End Date</span>
            <input
              type="date"
              style={styles.input}
              value={config.endDate}
              onChange={e => setConfig(c => ({ ...c, endDate: e.target.value }))}
            />
          </div>

          <div style={styles.formGroup}>
            <span style={styles.label}>Min Occ.</span>
            <input
              type="number"
              style={{ ...styles.input, width: 60 }}
              value={config.minOccurrences}
              onChange={e => setConfig(c => ({ ...c, minOccurrences: +e.target.value }))}
            />
          </div>

          <div style={styles.formGroup}>
            <span style={styles.label}>Min WR</span>
            <input
              type="number"
              step="0.05"
              style={{ ...styles.input, width: 60 }}
              value={config.minWr}
              onChange={e => setConfig(c => ({ ...c, minWr: +e.target.value }))}
            />
          </div>

          <div style={styles.formGroup}>
            <span style={styles.label}>Min PF</span>
            <input
              type="number"
              step="0.1"
              style={{ ...styles.input, width: 60 }}
              value={config.minPf}
              onChange={e => setConfig(c => ({ ...c, minPf: +e.target.value }))}
            />
          </div>

          <div style={styles.formGroup}>
            <span style={styles.label}>Top N</span>
            <input
              type="number"
              style={{ ...styles.input, width: 60 }}
              value={config.topN}
              onChange={e => setConfig(c => ({ ...c, topN: +e.target.value }))}
            />
          </div>

          <button
            style={{
              ...styles.button,
              ...(jobStatus === 'running' ? styles.buttonDisabled : {}),
            }}
            disabled={jobStatus === 'running'}
            onClick={handleRun}
          >
            {jobStatus === 'running' ? '⏳ Running…' : '▶ Run Mining'}
          </button>
        </div>

        {/* Progress bar */}
        {jobStatus === 'running' && (
          <div>
            <div style={styles.progressBar}>
              <div style={{ ...styles.progressFill, width: `${progress}%` }} />
            </div>
            <div style={{ fontSize: 10, color: T.dim, marginTop: 4 }}>
              {currentPhase} — {progress.toFixed(0)}%
            </div>
          </div>
        )}

        {/* Error */}
        {error && (
          <div style={{ fontSize: 10, color: '#f87171', marginTop: 6 }}>⚠ {error}</div>
        )}

        {/* Completed badge */}
        {jobStatus === 'completed' && (
          <div style={{ fontSize: 10, color: T.green, marginTop: 6 }}>
            ✓ Mining complete — {results.length} patterns found
          </div>
        )}
      </div>

      {/* ═══ Results Filter Bar ═══ */}
      {(jobStatus === 'completed' || results.length > 0) && (
        <div style={styles.section}>
          <div style={styles.sectionTitle}>🔍 Filters</div>
          <div style={styles.formRow}>
            <div style={styles.formGroup}>
              <span style={styles.label}>Min WR</span>
              <input
                type="number"
                step="0.05"
                style={{ ...styles.input, width: 60 }}
                value={filters.minWr}
                onChange={e => setFilter('minWr', +e.target.value)}
              />
            </div>

            <div style={styles.formGroup}>
              <span style={styles.label}>Min PF</span>
              <input
                type="number"
                step="0.1"
                style={{ ...styles.input, width: 60 }}
                value={filters.minPf}
                onChange={e => setFilter('minPf', +e.target.value)}
              />
            </div>

            <div style={styles.formGroup}>
              <span style={styles.label}>Min Trades</span>
              <input
                type="number"
                style={{ ...styles.input, width: 60 }}
                value={filters.minTrades}
                onChange={e => setFilter('minTrades', +e.target.value)}
              />
            </div>

            <div style={styles.formGroup}>
              <span style={styles.label}>Time Window</span>
              <select
                style={styles.select}
                value={filters.timeWindow || ''}
                onChange={e => setFilter('timeWindow', e.target.value || null)}
              >
                {TIME_WINDOWS.map(tw => (
                  <option key={tw.value} value={tw.value}>{tw.label}</option>
                ))}
              </select>
            </div>

            <div style={styles.formGroup}>
              <span style={styles.label}>Symbol</span>
              <select
                style={styles.select}
                value={filters.symbol || ''}
                onChange={e => setFilter('symbol', e.target.value || null)}
              >
                <option value="">All</option>
                {AVAILABLE_SYMBOLS.map(s => <option key={s} value={s}>{s}</option>)}
              </select>
            </div>

            <div style={styles.formGroup}>
              <span style={styles.label}>Sort By</span>
              <select
                style={styles.select}
                value={filters.sortBy}
                onChange={e => setFilter('sortBy', e.target.value)}
              >
                {SORT_OPTIONS.map(o => (
                  <option key={o.value} value={o.value}>{o.label}</option>
                ))}
              </select>
            </div>
          </div>
        </div>
      )}

      {/* ═══ Results Table ═══ */}
      {sortedResults.length > 0 && (
        <div style={{ ...styles.section, overflowX: 'auto' }}>
          <div style={styles.sectionTitle}>📊 Ranked Patterns ({sortedResults.length})</div>
          <table style={styles.table}>
            <thead>
              <tr>
                {[
                  { key: 'rank', label: '#' },
                  { key: 'patternType', label: 'Pattern' },
                  { key: 'winRate', label: 'WR%' },
                  { key: 'profitFactor', label: 'PF' },
                  { key: 'avgMovePct', label: 'Avg Move' },
                  { key: 'sampleSize', label: 'Trades' },
                  { key: 'consistencyScore', label: 'Consistency' },
                  { key: 'compositeScore', label: 'Score' },
                  { key: '_deploy', label: '' },
                ].map(col => (
                  <th
                    key={col.key}
                    style={styles.th}
                    onClick={() => col.key !== '_deploy' && handleSort(col.key)}
                  >
                    {col.label}
                    {sortCol === col.key && (
                      <span style={{ marginLeft: 3 }}>{sortDir === 'desc' ? '▼' : '▲'}</span>
                    )}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {sortedResults.map((p) => (
                <tr
                  key={p.patternId}
                  style={styles.row}
                  onClick={() => selectPattern(p.patternId)}
                  onMouseEnter={e => { (e.currentTarget as HTMLElement).style.background = '#1e293b44' }}
                  onMouseLeave={e => { (e.currentTarget as HTMLElement).style.background = '' }}
                >
                  <td style={styles.td}>{p.rank}</td>
                  <td style={styles.td}>
                    <span style={{ color: '#e2e8f0', fontWeight: 600 }}>
                      {p.patternType}
                    </span>
                    <span style={{ color: T.dim, marginLeft: 6, fontSize: 9 }}>
                      {p.symbol} {p.timeframe}
                    </span>
                    <span style={{
                      ...styles.chip,
                      marginLeft: 6,
                      background: p.direction === 'bullish' ? `${T.green}22` : '#f8717122',
                      color: p.direction === 'bullish' ? T.green : '#f87171',
                    }}>
                      {p.direction === 'bullish' ? '▲' : '▼'}
                    </span>
                  </td>
                  <td style={{ ...styles.td, color: p.winRate >= 0.65 ? T.green : T.muted }}>
                    {pct(p.winRate)}
                  </td>
                  <td style={{ ...styles.td, color: p.profitFactor >= 2 ? T.cyan : T.muted }}>
                    {p.profitFactor.toFixed(2)}
                  </td>
                  <td style={styles.td}>{p.avgMovePct.toFixed(3)}%</td>
                  <td style={styles.td}>{p.sampleSize}</td>
                  <td style={styles.td}>
                    <span style={{ color: p.consistencyScore >= 0.8 ? T.green : T.dim }}>
                      {pct(p.consistencyScore)}
                    </span>
                  </td>
                  <td style={{ ...styles.td, color: T.gold, fontWeight: 700 }}>
                    {p.compositeScore.toFixed(3)}
                  </td>
                  <td style={styles.td}>
                    <button
                      style={styles.deployBtn}
                      onClick={(e) => handleDeploy(e, p.patternId)}
                    >
                      Deploy
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}

      {/* Empty state */}
      {jobStatus === 'completed' && results.length === 0 && (
        <div style={{ ...styles.section, textAlign: 'center', padding: 40 }}>
          <div style={{ fontSize: 13, color: T.dim }}>
            No patterns found matching current thresholds.
          </div>
          <div style={{ fontSize: 11, color: T.dim, marginTop: 6 }}>
            Try lowering min WR or min PF, or expanding the date range.
          </div>
        </div>
      )}

      {/* Idle state */}
      {jobStatus === 'idle' && results.length === 0 && (
        <div style={{ ...styles.section, textAlign: 'center', padding: 40 }}>
          <div style={{ fontSize: 13, color: T.dim }}>
            🔬 Configure parameters above and click "Run Mining" to discover patterns.
          </div>
        </div>
      )}
    </div>
  )
}
