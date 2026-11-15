/**
 * DirectionCard — Real-time DirectionEngine verdict display.
 *
 * Shows CALL / PUT / ABSTAIN with net score, vote breakdown, and a
 * live pulse indicator. Designed to sit at the top of the Manual Orders
 * page so traders can see the engine's bias at a glance before entering.
 */
import { useDirectionEngine } from '../../hooks/useDirectionEngine'

const MONO = "'SF Mono', 'Fira Code', Consolas, monospace"

// ── Colour palette per direction ─────────────────────────────────────────────
function directionColors(label: string) {
  switch (label) {
    case 'CALL':
      return {
        primary: '#4ade80',
        bg: 'rgba(74,222,128,0.10)',
        border: 'rgba(74,222,128,0.45)',
        glow: 'rgba(74,222,128,0.18)',
        badge: 'rgba(74,222,128,0.20)',
        badgeBorder: 'rgba(74,222,128,0.50)',
      }
    case 'PUT':
      return {
        primary: '#f87171',
        bg: 'rgba(248,113,113,0.10)',
        border: 'rgba(248,113,113,0.45)',
        glow: 'rgba(248,113,113,0.18)',
        badge: 'rgba(248,113,113,0.20)',
        badgeBorder: 'rgba(248,113,113,0.50)',
      }
    default: // ABSTAIN / UNAVAILABLE / ERROR
      return {
        primary: '#94a3b8',
        bg: 'rgba(148,163,184,0.06)',
        border: 'rgba(148,163,184,0.22)',
        glow: 'transparent',
        badge: 'rgba(148,163,184,0.12)',
        badgeBorder: 'rgba(148,163,184,0.30)',
      }
  }
}

// ── Per-timeframe alignment strip ─────────────────────────────────────────────
function FrameAlignmentStrip({ frames, direction }: {
  frames: NonNullable<import('../../hooks/useDirectionEngine').DirectionVerdict['frames']>
  direction: 'CALL' | 'PUT' | null
}) {
  if (!frames || frames.length === 0) return null
  return (
    <div style={{ display: 'flex', gap: 4 }}>
      {frames.map((f) => {
        const c = f.lean === 'CALL' ? '#4ade80' : f.lean === 'PUT' ? '#f87171' : '#475569'
        const bg = f.lean === 'CALL' ? 'rgba(74,222,128,0.10)'
                 : f.lean === 'PUT' ? 'rgba(248,113,113,0.10)'
                 : 'rgba(148,163,184,0.05)'
        const border = f.lean === 'CALL' ? 'rgba(74,222,128,0.35)'
                     : f.lean === 'PUT' ? 'rgba(248,113,113,0.35)'
                     : 'rgba(148,163,184,0.20)'
        // Highlight when the frame disagrees with the verdict direction.
        // Helps the operator see the dragging frame at a glance.
        const disagrees = direction != null && f.lean !== 'FLAT' && f.lean !== direction
        return (
          <div key={f.tf}
               title={`${f.tf}: ${f.calls}C / ${f.puts}P / ${f.abstains}A · net ${f.net > 0 ? '+' : ''}${f.net}`}
               style={{
                 flex: 1, padding: '3px 4px', borderRadius: 4,
                 background: bg,
                 border: `1px solid ${disagrees ? '#fbbf24' : border}`,
                 textAlign: 'center', minWidth: 0,
               }}>
            <div style={{ fontSize: 7, color: '#64748b', fontWeight: 700, letterSpacing: '0.3px' }}>{f.tf}</div>
            <div style={{ fontSize: 11, fontWeight: 900, color: c, fontFamily: MONO, lineHeight: 1.1 }}>
              {f.net > 0 ? '+' : ''}{f.net}
            </div>
          </div>
        )
      })}
    </div>
  )
}

// ── Threshold gauge — shows net score vs ±threshold ─────────────────────────
function ThresholdGauge({ score, threshold }: { score: number; threshold: number }) {
  // Gauge spans -threshold-2 to +threshold+2 so the ±threshold marks live in
  // the band where they matter most.
  const MAX = threshold + 2
  const clamped = Math.max(-MAX, Math.min(MAX, score))
  const pct = ((clamped + MAX) / (MAX * 2)) * 100
  const callMarkPct = ((threshold + MAX) / (MAX * 2)) * 100
  const putMarkPct = ((-threshold + MAX) / (MAX * 2)) * 100
  const color = score >= threshold ? '#4ade80'
              : score <= -threshold ? '#f87171'
              : score > 0 ? '#86efac'
              : score < 0 ? '#fca5a5'
              : '#475569'
  return (
    <div style={{ position: 'relative', height: 6, background: '#1e293b', borderRadius: 3, overflow: 'visible' }}>
      {/* Centre line */}
      <div style={{ position: 'absolute', left: '50%', top: -1, width: 1, height: 8, background: '#334155' }} />
      {/* CALL threshold mark */}
      <div title={`CALL threshold +${threshold}`} style={{ position: 'absolute', left: `${callMarkPct}%`, top: -2, width: 1, height: 10, background: 'rgba(74,222,128,0.6)' }} />
      {/* PUT threshold mark */}
      <div title={`PUT threshold -${threshold}`} style={{ position: 'absolute', left: `${putMarkPct}%`, top: -2, width: 1, height: 10, background: 'rgba(248,113,113,0.6)' }} />
      {/* Filled bar from centre */}
      <div style={{
        position: 'absolute',
        left: score >= 0 ? '50%' : `${pct}%`,
        width: `${Math.abs(pct - 50)}%`,
        height: '100%',
        background: color,
        borderRadius: 3,
        transition: 'width 0.4s, left 0.4s',
        boxShadow: `0 0 6px ${color}66`,
      }} />
    </div>
  )
}

// ── Live pulse dot ────────────────────────────────────────────────────────────
function PulseDot({ connected }: { connected: boolean }) {
  return (
    <span style={{
      display: 'inline-block',
      width: 6, height: 6,
      borderRadius: '50%',
      background: connected ? '#4ade80' : '#475569',
      boxShadow: connected ? '0 0 6px #4ade8099' : 'none',
      flexShrink: 0,
    }} />
  )
}

// ── Main component ────────────────────────────────────────────────────────────
export function DirectionCard() {
  const { verdict, connected, lastUpdated } = useDirectionEngine()

  const label = verdict?.label ?? 'ABSTAIN'
  const colors = directionColors(label)
  const score = verdict?.net_score ?? 0
  const threshold = verdict?.threshold ?? 6

  return (
    <div style={{
      background: `linear-gradient(135deg, ${colors.bg} 0%, rgba(10,16,24,0.95) 100%)`,
      border: `1px solid ${colors.border}`,
      borderRadius: 6,
      padding: '4px 8px',
      fontFamily: MONO,
      boxShadow: verdict?.direction ? `0 0 8px ${colors.glow}` : 'none',
      display: 'flex',
      alignItems: 'center',
      gap: 8,
      minHeight: 0,
      flexShrink: 0,
    }}>
      {/* Pulse dot */}
      <PulseDot connected={connected} />

      {/* Direction badge — compact */}
      <span style={{
        fontSize: 11,
        fontWeight: 900,
        color: colors.primary,
        letterSpacing: '1px',
        flexShrink: 0,
      }}>
        {label}
      </span>

      {/* Net score */}
      <span style={{
        fontSize: 11,
        fontWeight: 800,
        fontFamily: MONO,
        color: score > 0 ? '#4ade80' : score < 0 ? '#f87171' : '#475569',
        flexShrink: 0,
      }}>
        {score > 0 ? `+${score}` : score}
      </span>

      {/* Mini threshold gauge — inline */}
      <div style={{ flex: 1, minWidth: 40 }}>
        <ThresholdGauge score={score} threshold={threshold} />
      </div>

      {/* Frame mini-dots */}
      {verdict?.available && verdict.frames && verdict.frames.length > 0 && (
        <div style={{ display: 'flex', gap: 3, flexShrink: 0 }}>
          {verdict.frames.map((f) => {
            const c = f.lean === 'CALL' ? '#4ade80' : f.lean === 'PUT' ? '#f87171' : '#334155'
            return (
              <span
                key={f.tf}
                title={`${f.tf}: net ${f.net > 0 ? '+' : ''}${f.net}`}
                style={{
                  display: 'inline-flex',
                  alignItems: 'center',
                  justifyContent: 'center',
                  width: 18,
                  height: 16,
                  borderRadius: 3,
                  background: f.lean !== 'FLAT' ? `${c}18` : 'rgba(255,255,255,0.03)',
                  border: `1px solid ${f.lean !== 'FLAT' ? `${c}44` : '#1e293b'}`,
                  fontSize: 8,
                  fontWeight: 800,
                  color: c,
                  fontFamily: MONO,
                }}>
                {f.net > 0 ? `+${f.net}` : f.net}
              </span>
            )
          })}
        </div>
      )}

      {/* Abstain hint — one-liner */}
      {verdict?.available && !verdict.direction && verdict.progress_hint && (
        <span style={{
          fontSize: 7,
          color: '#475569',
          whiteSpace: 'nowrap',
          overflow: 'hidden',
          textOverflow: 'ellipsis',
          maxWidth: 100,
        }}>
          {verdict.progress_hint}
        </span>
      )}
    </div>
  )
}
