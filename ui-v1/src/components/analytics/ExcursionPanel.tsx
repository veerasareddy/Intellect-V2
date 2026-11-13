/**
 * ExcursionPanel — MFE/MAE (Maximum Favorable/Adverse Excursion) analytics.
 *
 * Shows how far trades moved in your favor (MFE) and against you (MAE)
 * during their lifetime. Critical for data-driven stop/target tuning.
 *
 * Key insights:
 * - "Winners that dipped past X% before recovering" → validates stop level
 * - MAE distribution → shows where most losses bottom out
 * - Per-strategy MFE/MAE → identifies which strategies need tighter/looser stops
 */

import { useEffect, useState } from 'react'

interface ExcursionSummary {
  total: number
  winners: number
  losers: number
  avg_mfe: number
  avg_mae: number
  p50_mae: number
  p75_mae: number
  p90_mae: number
  winners_avg_mae: number
  winners_p75_mae: number
  losers_avg_mae: number
  message?: string
}

interface StopAnalysisEntry {
  winners_killed: number
  total_winners: number
  pct_killed: number
}

interface StrategyRow {
  strategy: string
  trades: number
  win_rate: number
  avg_mfe: number
  avg_mae: number
  p75_mae: number
  max_mae: number
}

interface ExcursionData {
  summary: ExcursionSummary
  distributions: {
    mae_buckets: Record<string, number>
    stop_analysis: Record<string, StopAnalysisEntry>
  }
  by_strategy: StrategyRow[]
}

export function ExcursionPanel() {
  const [data, setData] = useState<ExcursionData | null>(null)
  const [loading, setLoading] = useState(true)
  const [range, setRange] = useState('7d')

  useEffect(() => {
    setLoading(true)
    fetch(`/api/analytics/excursion?range=${range}`, { cache: 'no-store' })
      .then(r => r.json())
      .then(json => {
        setData(json.data)
        setLoading(false)
      })
      .catch(() => setLoading(false))
  }, [range])

  if (loading) {
    return (
      <div style={styles.panel}>
        <div style={styles.title}>📊 EXCURSION ANALYSIS (MFE/MAE)</div>
        <div style={styles.loading}>Loading...</div>
      </div>
    )
  }

  if (!data || !data.summary || data.summary.total === 0) {
    return (
      <div style={styles.panel}>
        <div style={styles.title}>📊 EXCURSION ANALYSIS (MFE/MAE)</div>
        <div style={styles.empty}>
          {data?.summary?.message || 'No excursion data yet — will populate after next trade close'}
        </div>
      </div>
    )
  }

  const { summary, distributions, by_strategy } = data
  const buckets = distributions.mae_buckets || {}
  const stopAnalysis = distributions.stop_analysis || {}

  return (
    <div style={styles.panel}>
      <div style={styles.header}>
        <div style={styles.title}>📊 EXCURSION ANALYSIS (MFE/MAE)</div>
        <div style={styles.rangeSelector}>
          {['3d', '7d', '30d', 'all'].map(r => (
            <button
              key={r}
              onClick={() => setRange(r)}
              style={r === range ? styles.rangeBtnActive : styles.rangeBtn}
            >
              {r}
            </button>
          ))}
        </div>
      </div>

      {/* Summary Cards */}
      <div style={styles.cardRow}>
        <div style={styles.card}>
          <div style={styles.cardLabel}>Avg MFE (peak profit)</div>
          <div style={{ ...styles.cardValue, color: '#22c55e' }}>+{summary.avg_mfe}%</div>
        </div>
        <div style={styles.card}>
          <div style={styles.cardLabel}>Avg MAE (max dip)</div>
          <div style={{ ...styles.cardValue, color: '#ef4444' }}>-{summary.avg_mae}%</div>
        </div>
        <div style={styles.card}>
          <div style={styles.cardLabel}>Winners dip (avg)</div>
          <div style={{ ...styles.cardValue, color: '#f59e0b' }}>-{summary.winners_avg_mae}%</div>
        </div>
        <div style={styles.card}>
          <div style={styles.cardLabel}>Trades</div>
          <div style={styles.cardValue}>{summary.total}</div>
        </div>
      </div>

      {/* Stop Level Analysis — THE KEY INSIGHT */}
      <div style={styles.section}>
        <div style={styles.sectionTitle}>🎯 STOP VALIDATION — Winners killed by each stop level</div>
        <div style={styles.stopGrid}>
          {Object.entries(stopAnalysis).map(([level, entry]) => (
            <div key={level} style={styles.stopItem}>
              <div style={styles.stopLevel}>{level} stop</div>
              <div style={{
                ...styles.stopValue,
                color: entry.pct_killed > 10 ? '#ef4444' : entry.pct_killed > 5 ? '#f59e0b' : '#22c55e'
              }}>
                {entry.pct_killed}%
              </div>
              <div style={styles.stopDetail}>
                {entry.winners_killed}/{entry.total_winners} winners would die
              </div>
            </div>
          ))}
        </div>
      </div>

      {/* MAE Distribution Histogram */}
      <div style={styles.section}>
        <div style={styles.sectionTitle}>📉 MAE DISTRIBUTION — How deep do trades dip?</div>
        <div style={styles.histogramRow}>
          {Object.entries(buckets).map(([bucket, count]) => {
            const maxCount = Math.max(...Object.values(buckets), 1)
            const height = Math.max((count / maxCount) * 60, 4)
            return (
              <div key={bucket} style={styles.histogramBar}>
                <div style={styles.histogramCount}>{count}</div>
                <div style={{
                  width: 32,
                  height,
                  background: bucket.includes('25') ? '#ef4444' : bucket.includes('20') ? '#f97316' : bucket.includes('15') ? '#f59e0b' : '#3b82f6',
                  borderRadius: '3px 3px 0 0',
                }} />
                <div style={styles.histogramLabel}>{bucket}</div>
              </div>
            )
          })}
        </div>
      </div>

      {/* Per-Strategy Table */}
      {by_strategy.length > 0 && (
        <div style={styles.section}>
          <div style={styles.sectionTitle}>📋 PER-STRATEGY EXCURSION</div>
          <table style={styles.table}>
            <thead>
              <tr>
                <th style={styles.th}>Strategy</th>
                <th style={styles.thR}>Trades</th>
                <th style={styles.thR}>W%</th>
                <th style={styles.thR}>Avg MFE</th>
                <th style={styles.thR}>Avg MAE</th>
                <th style={styles.thR}>P75 MAE</th>
                <th style={styles.thR}>Max MAE</th>
              </tr>
            </thead>
            <tbody>
              {by_strategy.map(row => (
                <tr key={row.strategy}>
                  <td style={styles.td}>{row.strategy}</td>
                  <td style={styles.tdR}>{row.trades}</td>
                  <td style={styles.tdR}>{row.win_rate}%</td>
                  <td style={{ ...styles.tdR, color: '#22c55e' }}>+{row.avg_mfe}%</td>
                  <td style={{ ...styles.tdR, color: '#ef4444' }}>-{row.avg_mae}%</td>
                  <td style={{ ...styles.tdR, color: '#f59e0b' }}>-{row.p75_mae}%</td>
                  <td style={{ ...styles.tdR, color: '#ef4444' }}>-{row.max_mae}%</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </div>
  )
}

const styles: Record<string, React.CSSProperties> = {
  panel: {
    background: '#0f172a',
    border: '1px solid #1e293b',
    borderRadius: 8,
    padding: 16,
    marginBottom: 16,
  },
  header: {
    display: 'flex',
    justifyContent: 'space-between',
    alignItems: 'center',
    marginBottom: 12,
  },
  title: {
    color: '#e2e8f0',
    fontSize: '0.85rem',
    fontWeight: 700,
    letterSpacing: '0.5px',
  },
  rangeSelector: { display: 'flex', gap: 4 },
  rangeBtn: {
    background: '#1e293b',
    border: '1px solid #334155',
    borderRadius: 4,
    color: '#94a3b8',
    fontSize: '0.65rem',
    padding: '2px 8px',
    cursor: 'pointer',
  },
  rangeBtnActive: {
    background: '#3b82f6',
    border: '1px solid #3b82f6',
    borderRadius: 4,
    color: '#fff',
    fontSize: '0.65rem',
    padding: '2px 8px',
    cursor: 'pointer',
    fontWeight: 700,
  },
  loading: { color: '#64748b', fontSize: '0.75rem', textAlign: 'center', padding: 20 },
  empty: { color: '#64748b', fontSize: '0.75rem', textAlign: 'center', padding: 20 },
  cardRow: { display: 'grid', gridTemplateColumns: 'repeat(4, 1fr)', gap: 8, marginBottom: 14 },
  card: {
    background: '#1e293b',
    borderRadius: 6,
    padding: '8px 10px',
    textAlign: 'center',
  },
  cardLabel: { color: '#64748b', fontSize: '0.6rem', fontWeight: 600, marginBottom: 2 },
  cardValue: { color: '#e2e8f0', fontSize: '1rem', fontWeight: 800, fontFamily: 'ui-monospace, monospace' },
  section: { marginTop: 14 },
  sectionTitle: { color: '#94a3b8', fontSize: '0.7rem', fontWeight: 700, marginBottom: 8 },
  stopGrid: { display: 'grid', gridTemplateColumns: 'repeat(6, 1fr)', gap: 6 },
  stopItem: { background: '#1e293b', borderRadius: 4, padding: '6px 4px', textAlign: 'center' },
  stopLevel: { color: '#64748b', fontSize: '0.6rem', fontWeight: 600 },
  stopValue: { fontSize: '0.9rem', fontWeight: 800, fontFamily: 'ui-monospace, monospace' },
  stopDetail: { color: '#475569', fontSize: '0.55rem', marginTop: 2 },
  histogramRow: { display: 'flex', alignItems: 'flex-end', gap: 6, justifyContent: 'center' },
  histogramBar: { display: 'flex', flexDirection: 'column', alignItems: 'center' },
  histogramCount: { color: '#94a3b8', fontSize: '0.6rem', fontWeight: 700, marginBottom: 2 },
  histogramLabel: { color: '#475569', fontSize: '0.55rem', marginTop: 3 },
  table: { width: '100%', borderCollapse: 'collapse', fontSize: '0.7rem' },
  th: { color: '#64748b', fontWeight: 700, textAlign: 'left', padding: '4px 6px', borderBottom: '1px solid #1e293b' },
  thR: { color: '#64748b', fontWeight: 700, textAlign: 'right', padding: '4px 6px', borderBottom: '1px solid #1e293b' },
  td: { color: '#cbd5e1', padding: '3px 6px', borderBottom: '1px solid #1e293b22' },
  tdR: { textAlign: 'right', padding: '3px 6px', borderBottom: '1px solid #1e293b22', fontFamily: 'ui-monospace, monospace' },
}
