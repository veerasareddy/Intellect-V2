/**
 * LatencyWaterfall — horizontal bar chart of V2 execution stage durations.
 *
 * Each bar is color-coded: green (fast), yellow (normal), red (slow).
 * Total signal-to-fill summary bar at the bottom (Req 4.4).
 * Falls back gracefully for legacy trades (Req 4.6).
 */
import type { LatencyWaterfall as WaterfallData, LatencyWaterfallStage } from '../../types/tradeStory'

const MONO = "'SF Mono', 'Fira Code', Consolas, monospace"

const COLORS: Record<string, string> = {
  green: '#4ade80',
  yellow: '#facc15',
  red: '#f87171',
}

function BarRow({ stage, maxMs }: { stage: LatencyWaterfallStage; maxMs: number }) {
  const pct = maxMs > 0 ? Math.min((stage.duration_ms / maxMs) * 100, 100) : 0
  const color = COLORS[stage.color] || COLORS.green
  const label = stage.duration_ms < 1
    ? (stage.duration_ms * 1000).toFixed(0) + '\u00b5s'
    : stage.duration_ms.toFixed(1) + 'ms'

  return (
    <div style={{ display: 'flex', alignItems: 'center', gap: 8, padding: '3px 0' }}>
      <div style={{
        width: 120, fontSize: 10, color: '#94a3b8', fontWeight: 600,
        textAlign: 'right', flexShrink: 0, fontFamily: MONO,
      }}>
        {stage.stage_name}
      </div>
      <div style={{
        flex: 1, height: 16, background: 'rgba(255,255,255,0.04)',
        borderRadius: 3, overflow: 'hidden', position: 'relative',
      }}>
        <div style={{
          width: Math.max(pct, 1) + '%', height: '100%',
          background: color + '33', borderRight: '2px solid ' + color,
          borderRadius: 3, transition: 'width 0.3s ease',
        }} />
      </div>
      <div style={{
        width: 70, fontSize: 10, color, fontWeight: 700,
        textAlign: 'right', flexShrink: 0, fontFamily: MONO,
      }}>
        {label}
      </div>
    </div>
  )
}

export function LatencyWaterfallChart({ data }: { data: WaterfallData | null }) {
  if (!data) {
    return (
      <div style={{
        padding: '12px 16px', borderRadius: 8,
        background: 'rgba(148,163,184,0.06)', border: '1px solid rgba(148,163,184,0.15)',
        color: '#64748b', fontSize: 11, fontFamily: MONO,
      }}>
        Detailed latency data requires V2 execution engine
      </div>
    )
  }

  const maxMs = Math.max(...data.stages.map(s => s.duration_ms), 1)
  const totalColor = data.total_signal_to_fill_ms < 500 ? '#4ade80'
    : data.total_signal_to_fill_ms < 2000 ? '#facc15' : '#f87171'

  return (
    <div style={{
      padding: '10px 14px', borderRadius: 8,
      background: 'rgba(15,23,42,0.6)', border: '1px solid rgba(148,163,184,0.1)',
    }}>
      {/* Stage bars */}
      {data.stages.map(stage => (
        <BarRow key={stage.stage_key} stage={stage} maxMs={maxMs} />
      ))}

      {/* Total signal-to-fill — summary bar at bottom (Req 4.4) */}
      <div style={{
        display: 'flex', justifyContent: 'space-between', alignItems: 'center',
        marginTop: 8, paddingTop: 6,
        borderTop: '1px solid rgba(148,163,184,0.1)',
      }}>
        <span style={{ fontSize: 10, color: '#94a3b8', fontWeight: 700, textTransform: 'uppercase', letterSpacing: '0.5px', fontFamily: MONO }}>
          Signal \u2192 Fill{!data.is_v2 && <span style={{ fontWeight: 400, opacity: 0.7, marginLeft: 6, textTransform: 'none' }}>(from event timestamps)</span>}
        </span>
        <span style={{ fontSize: 14, color: totalColor, fontWeight: 800, fontFamily: MONO }}>
          {data.total_signal_to_fill_ms.toFixed(1)}ms
        </span>
      </div>
    </div>
  )
}
