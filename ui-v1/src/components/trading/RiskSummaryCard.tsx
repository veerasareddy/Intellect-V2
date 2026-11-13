/**
 * RiskSummaryCard — above-the-fold risk snapshot.
 *
 * Displays: total open positions, total unrealized P/L,
 * largest single-position loss, total risk-to-stop.
 *
 * Validates: Requirements 9.1, 9.2, 9.4
 */

interface RiskSummary {
  total_open_positions: number
  total_unrealized_pnl: number
  largest_single_loss: number
  total_risk_to_stop: number | null
}

function fmtPnl(val: number | null | undefined): string {
  if (val == null) return '—'
  const sign = val >= 0 ? '+' : ''
  return `${sign}$${val.toFixed(2)}`
}

function pnlColor(val: number | null | undefined): string {
  if (val == null) return '#a9b7d4'
  return val >= 0 ? '#22c55e' : '#ef4444'
}

function Metric({ label, value, color }: { label: string; value: string; color?: string }) {
  return (
    <div style={{ flex: '1 1 140px', minWidth: 120 }}>
      <div style={{ color: '#64748b', fontSize: '0.75rem', fontWeight: 600, marginBottom: 4 }}>
        {label}
      </div>
      <div style={{ color: color || '#edf3ff', fontSize: '1.1rem', fontWeight: 700, fontFamily: 'ui-monospace, monospace' }}>
        {value}
      </div>
    </div>
  )
}

export function RiskSummaryCard({ summary }: { summary: RiskSummary }) {
  return (
    <div
      style={{
        background: 'linear-gradient(135deg, #131b2e 0%, #0f172a 100%)',
        border: '1px solid #1e293b',
        borderRadius: 12,
        padding: '16px 20px',
        display: 'flex',
        flexWrap: 'wrap',
        gap: 20,
      }}
    >
      <Metric
        label="Open Positions"
        value={String(summary.total_open_positions)}
      />
      <Metric
        label="Unrealized P/L"
        value={fmtPnl(summary.total_unrealized_pnl)}
        color={pnlColor(summary.total_unrealized_pnl)}
      />
      <Metric
        label="Worst Position"
        value={fmtPnl(summary.largest_single_loss)}
        color={pnlColor(summary.largest_single_loss)}
      />
      <Metric
        label="Risk to Stop"
        value={summary.total_risk_to_stop != null ? `$${summary.total_risk_to_stop.toFixed(2)}` : '—'}
        color="#f59e0b"
      />
    </div>
  )
}
