/**
 * PatternDetailPanel — Detail view for a selected mined pattern
 *
 * Shows stats overview, forward return bar chart, time-of-day heatmap,
 * confluence table with lift values, and deploy button.
 *
 * Requirements: REQ-8
 */

import { useCallback } from 'react'
import { usePatternMinerStore } from '../store/patternMinerStore'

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

// ─── Styles ───────────────────────────────────────────────────────────────────
const styles = {
  overlay: {
    position: 'fixed' as const,
    top: 0,
    right: 0,
    bottom: 0,
    width: 480,
    background: '#0b1120',
    borderLeft: `1px solid ${T.border}`,
    zIndex: 1000,
    overflowY: 'auto' as const,
    boxShadow: '-4px 0 20px rgba(0,0,0,0.5)',
    fontFamily: T.font,
    color: '#e2e8f0',
  } as React.CSSProperties,
  backdrop: {
    position: 'fixed' as const,
    top: 0,
    left: 0,
    right: 480,
    bottom: 0,
    background: 'rgba(0,0,0,0.4)',
    zIndex: 999,
  } as React.CSSProperties,
  header: {
    display: 'flex',
    justifyContent: 'space-between',
    alignItems: 'center',
    padding: '14px 16px',
    borderBottom: `1px solid ${T.border}`,
    background: '#0f172a',
  } as React.CSSProperties,
  closeBtn: {
    background: 'none',
    border: `1px solid ${T.border}`,
    borderRadius: 4,
    color: T.muted,
    fontSize: 14,
    cursor: 'pointer',
    padding: '4px 10px',
    fontFamily: T.font,
  } as React.CSSProperties,
  body: {
    padding: '14px 16px',
  } as React.CSSProperties,
  section: {
    marginBottom: 18,
  } as React.CSSProperties,
  sectionTitle: {
    fontSize: 10,
    fontWeight: 700,
    color: T.gold,
    letterSpacing: '1px',
    marginBottom: 8,
    textTransform: 'uppercase' as const,
  } as React.CSSProperties,
  statGrid: {
    display: 'grid',
    gridTemplateColumns: 'repeat(3, 1fr)',
    gap: 8,
  } as React.CSSProperties,
  statCard: {
    background: '#1e293b',
    borderRadius: 6,
    padding: '8px 10px',
    textAlign: 'center' as const,
  } as React.CSSProperties,
  statValue: {
    fontSize: 14,
    fontWeight: 700,
    color: '#e2e8f0',
  } as React.CSSProperties,
  statLabel: {
    fontSize: 9,
    color: T.dim,
    marginTop: 2,
  } as React.CSSProperties,
  barContainer: {
    display: 'flex',
    alignItems: 'flex-end',
    gap: 4,
    height: 80,
    padding: '0 4px',
  } as React.CSSProperties,
  heatmapRow: {
    display: 'flex',
    gap: 4,
    flexWrap: 'wrap' as const,
  } as React.CSSProperties,
  confluenceTable: {
    width: '100%',
    borderCollapse: 'collapse' as const,
    fontSize: 10,
  } as React.CSSProperties,
  cth: {
    textAlign: 'left' as const,
    padding: '6px 6px',
    borderBottom: `1px solid ${T.border}`,
    color: T.muted,
    fontSize: 9,
    fontWeight: 700,
  } as React.CSSProperties,
  ctd: {
    padding: '5px 6px',
    borderBottom: `1px solid ${T.border}22`,
    fontSize: 10,
  } as React.CSSProperties,
  deployBtn: {
    width: '100%',
    padding: '10px 0',
    background: `linear-gradient(135deg, ${T.green}22, ${T.green}44)`,
    border: `1px solid ${T.green}66`,
    borderRadius: 6,
    fontSize: 12,
    fontWeight: 700,
    color: T.green,
    cursor: 'pointer',
    fontFamily: T.font,
    marginTop: 12,
  } as React.CSSProperties,
}

// ─── Helpers ──────────────────────────────────────────────────────────────────
function pct(v: number): string {
  return `${(v * 100).toFixed(1)}%`
}

function wrColor(wr: number): string {
  if (wr >= 0.70) return T.green
  if (wr >= 0.60) return T.cyan
  if (wr >= 0.50) return T.gold
  return '#f87171'
}

function heatColor(wr: number): string {
  if (wr >= 0.70) return `${T.green}88`
  if (wr >= 0.60) return `${T.cyan}66`
  if (wr >= 0.50) return `${T.gold}44`
  return '#f8717133'
}

// ═══════════════════════════════════════════════════════════════════════════════
// Component
// ═══════════════════════════════════════════════════════════════════════════════

export function PatternDetailPanel() {
  const selectedPattern = usePatternMinerStore(s => s.selectedPattern)
  const deployPattern = usePatternMinerStore(s => s.deployPattern)
  const store = usePatternMinerStore

  const handleClose = useCallback(() => {
    store.setState({ selectedPattern: null })
  }, [])

  const handleDeploy = useCallback(() => {
    if (!selectedPattern) return
    if (confirm('Deploy this pattern to paper trading? This will create a scanner + strategy lane.')) {
      deployPattern(selectedPattern.patternId)
    }
  }, [selectedPattern, deployPattern])

  if (!selectedPattern) return null
  const p = selectedPattern

  // Forward returns data
  const forwardEntries = Object.entries(p.forwardReturns)
    .map(([k, v]) => ({ horizon: Number(k), ret: v }))
    .sort((a, b) => a.horizon - b.horizon)
  const maxRet = Math.max(...forwardEntries.map(e => Math.abs(e.ret)), 0.01)

  // Time window WR data
  const timeEntries = Object.entries(p.timeWindowWr || {})

  // Confluence results
  const confluenceResults = p.confluenceResults || []

  return (
    <>
      {/* Backdrop */}
      <div style={styles.backdrop} onClick={handleClose} />

      {/* Panel */}
      <div style={styles.overlay}>
        {/* Header */}
        <div style={styles.header}>
          <div>
            <div style={{ fontSize: 12, fontWeight: 700, color: '#e2e8f0' }}>
              {p.patternType}
            </div>
            <div style={{ fontSize: 10, color: T.dim, marginTop: 2 }}>
              {p.symbol} • {p.timeframe} • {p.direction}
            </div>
          </div>
          <button style={styles.closeBtn} onClick={handleClose}>✕</button>
        </div>

        <div style={styles.body}>
          {/* ═══ Stats Overview ═══ */}
          <div style={styles.section}>
            <div style={styles.sectionTitle}>Stats Overview</div>
            <div style={styles.statGrid}>
              <div style={styles.statCard}>
                <div style={{ ...styles.statValue, color: wrColor(p.winRate) }}>{pct(p.winRate)}</div>
                <div style={styles.statLabel}>Win Rate</div>
              </div>
              <div style={styles.statCard}>
                <div style={{ ...styles.statValue, color: T.cyan }}>{p.profitFactor.toFixed(2)}</div>
                <div style={styles.statLabel}>Profit Factor</div>
              </div>
              <div style={styles.statCard}>
                <div style={styles.statValue}>{p.sampleSize}</div>
                <div style={styles.statLabel}>Sample Size</div>
              </div>
              <div style={styles.statCard}>
                <div style={{ ...styles.statValue, color: wrColor(p.testWr) }}>{pct(p.testWr)}</div>
                <div style={styles.statLabel}>Test WR</div>
              </div>
              <div style={styles.statCard}>
                <div style={{ ...styles.statValue, color: T.green }}>+{p.mfe.toFixed(3)}%</div>
                <div style={styles.statLabel}>MFE</div>
              </div>
              <div style={styles.statCard}>
                <div style={{ ...styles.statValue, color: '#f87171' }}>-{p.mae.toFixed(3)}%</div>
                <div style={styles.statLabel}>MAE</div>
              </div>
            </div>
          </div>

          {/* ═══ Forward Return Bar Chart ═══ */}
          {forwardEntries.length > 0 && (
            <div style={styles.section}>
              <div style={styles.sectionTitle}>Forward Returns</div>
              <div style={styles.barContainer}>
                {forwardEntries.map(e => {
                  const height = Math.abs(e.ret) / maxRet * 60
                  const isPositive = e.ret >= 0
                  return (
                    <div
                      key={e.horizon}
                      style={{
                        display: 'flex',
                        flexDirection: 'column',
                        alignItems: 'center',
                        flex: 1,
                      }}
                    >
                      <div
                        style={{
                          width: '100%',
                          maxWidth: 28,
                          height: Math.max(height, 2),
                          background: isPositive
                            ? `linear-gradient(180deg, ${T.green}cc, ${T.green}44)`
                            : `linear-gradient(180deg, #f87171cc, #f8717144)`,
                          borderRadius: '3px 3px 0 0',
                          transition: 'height 0.2s',
                        }}
                        title={`${e.horizon}m: ${e.ret >= 0 ? '+' : ''}${e.ret.toFixed(3)}%`}
                      />
                      <div style={{ fontSize: 8, color: T.dim, marginTop: 3 }}>
                        {e.horizon}m
                      </div>
                    </div>
                  )
                })}
              </div>
              <div style={{ fontSize: 9, color: T.dim, marginTop: 4, textAlign: 'center' }}>
                Avg return at each forward horizon
              </div>
            </div>
          )}

          {/* ═══ Time-of-Day Heatmap ═══ */}
          {timeEntries.length > 0 && (
            <div style={styles.section}>
              <div style={styles.sectionTitle}>Time-of-Day Heatmap</div>
              <div style={styles.heatmapRow}>
                {timeEntries.map(([window, wr]) => (
                  <div
                    key={window}
                    style={{
                      background: heatColor(wr),
                      border: `1px solid ${T.border}`,
                      borderRadius: 4,
                      padding: '6px 10px',
                      textAlign: 'center',
                      minWidth: 80,
                    }}
                  >
                    <div style={{ fontSize: 11, fontWeight: 700, color: wrColor(wr) }}>
                      {pct(wr)}
                    </div>
                    <div style={{ fontSize: 8, color: T.muted, marginTop: 2 }}>
                      {window}
                    </div>
                  </div>
                ))}
              </div>
            </div>
          )}

          {/* ═══ Confluence Table ═══ */}
          {confluenceResults.length > 0 && (
            <div style={styles.section}>
              <div style={styles.sectionTitle}>Confluence (Veera Rules)</div>
              <table style={styles.confluenceTable}>
                <thead>
                  <tr>
                    <th style={styles.cth}>Rule</th>
                    <th style={styles.cth}>Base WR</th>
                    <th style={styles.cth}>Enhanced WR</th>
                    <th style={styles.cth}>Lift</th>
                    <th style={styles.cth}>Occ.</th>
                  </tr>
                </thead>
                <tbody>
                  {confluenceResults.map(c => (
                    <tr key={c.ruleName}>
                      <td style={styles.ctd}>{c.ruleName.replace(/_/g, ' ')}</td>
                      <td style={styles.ctd}>{pct(c.baseWr)}</td>
                      <td style={{ ...styles.ctd, color: wrColor(c.enhancedWr) }}>
                        {pct(c.enhancedWr)}
                      </td>
                      <td style={{
                        ...styles.ctd,
                        color: c.liftPp > 0 ? T.green : c.liftPp < 0 ? '#f87171' : T.dim,
                        fontWeight: 700,
                      }}>
                        {c.liftPp > 0 ? '+' : ''}{c.liftPp.toFixed(1)}pp
                      </td>
                      <td style={styles.ctd}>{c.enhancedOccurrences}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}

          {/* ═══ Deploy Button ═══ */}
          <button style={styles.deployBtn} onClick={handleDeploy}>
            🚀 Deploy to Paper Trading
          </button>
        </div>
      </div>
    </>
  )
}
