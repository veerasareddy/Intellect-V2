import { Panel } from '../common/Panel'
import { StatusBadge } from '../common/StatusBadge'
import { useFlow } from '../../hooks/useFlow'
import { useFlowSocket } from '../../hooks/useFlowSocket'
import type { FlowPoint } from '../../types/api'

function linePath(points: number[], width: number, height: number) {
  if (points.length < 2) return ''
  const min = Math.min(...points)
  const max = Math.max(...points)
  const range = max - min || 1
  return points.map((v, i) => {
    const x = (i / Math.max(points.length - 1, 1)) * width
    const y = height - ((v - min) / range) * height
    return `${i === 0 ? 'M' : 'L'} ${x.toFixed(2)} ${y.toFixed(2)}`
  }).join(' ')
}

function FlowChart({ points }: { points: FlowPoint[] }) {
  const calls = points.map((p) => p.calls)
  const puts = points.map((p) => p.puts)
  if (points.length < 2) return <div className="chart-empty">Waiting for data…</div>
  return (
    <svg viewBox="0 0 300 90" className="flow-chart" preserveAspectRatio="none">
      <path d={linePath(calls, 300, 90)} className="flow-line flow-line-calls" />
      <path d={linePath(puts, 300, 90)} className="flow-line flow-line-puts" />
    </svg>
  )
}

export function FlowPanel({ symbol }: { symbol: 'SPX' | 'ES' }) {
  const { snapshot, history } = useFlow(symbol)
  const liveSnapshot = useFlowSocket(symbol)
  const flow = liveSnapshot?.data ?? snapshot.data?.data
  const points = history.data?.data ?? []
  const ratio = flow?.cp_ratio == null ? '—' : flow.cp_ratio.toFixed(2)
  return (
    <Panel title={`${symbol} 0DTE Flow`} className="span-8" headerRight={<StatusBadge status={liveSnapshot?.status ?? snapshot.data?.status ?? 'warming'} />}>
      <div className="flow-layout">
        <div className="flow-chart-shell">
          <FlowChart points={points} />
        </div>
        <div className="flow-stat-grid">
          <div className="flow-box calls"><span>CALLS</span><strong>{flow?.call_premium?.toFixed(2) ?? '—'}</strong></div>
          <div className="flow-box puts"><span>PUTS</span><strong>{flow?.put_premium?.toFixed(2) ?? '—'}</strong></div>
          <div className="flow-box neutral"><span>NET</span><strong>{flow?.net_premium?.toFixed(2) ?? '—'}</strong></div>
          <div className="flow-box neutral"><span>C/P</span><strong>{ratio}</strong></div>
        </div>
        <div className="stack-sm">
          <div className="metric-row"><span className="muted">Trend</span><span className="highlight">{flow?.trend ?? '—'}</span></div>
          <div className="metric-row"><span className="muted">1m Δ</span><span>{flow?.delta_1m?.toFixed(2) ?? '—'}</span></div>
          <div className="metric-row"><span className="muted">5m Δ</span><span>{flow?.delta_5m?.toFixed(2) ?? '—'}</span></div>
          <div className="metric-row"><span className="muted">Live</span><span>{flow ? `${flow.contracts_live}/${flow.contracts_expected}` : '—'}</span></div>
          <div className="metric-row"><span className="muted">Basis</span><span>{flow?.basis ?? '—'}</span></div>
        </div>
      </div>
    </Panel>
  )
}
