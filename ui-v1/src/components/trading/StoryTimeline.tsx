/**
 * StoryTimeline — vertical stitched lifecycle timeline.
 *
 * Events: stage, timestamp, duration, details.
 * Visual: completed (filled), current (pulsing), pending (hollow).
 * Heading: session_trade_num primary, trade_id on hover.
 * Supports 3 flow types: unresolved, promoted, normal.
 */

import { EventDetailRenderer } from '../common/EventDetailRenderer'

export type FlowType = 'unresolved' | 'promoted' | 'normal'

export interface TimelineEvent {
  stage: string
  timestamp?: string | null
  duration_since_previous?: number | null
  details?: Record<string, unknown> | null
  status: 'completed' | 'current' | 'pending'
}

export interface StoryTimelineProps {
  events: TimelineEvent[]
  flowType: FlowType
  sessionTradeNum?: number | null
  tradeId?: string | null
  candidateRef?: string | null
  mode?: 'trader' | 'debug'
}

function formatStage(stage: string): string {
  return stage
    .replace(/_/g, ' ')
    .replace(/\b\w/g, (c) => c.toUpperCase())
}

function formatTimestamp(ts?: string | null): string {
  if (!ts) return '—'
  try {
    const d = new Date(ts)
    return d.toLocaleString([], {
      month: 'short', day: 'numeric',
      hour: '2-digit', minute: '2-digit', second: '2-digit',
    })
  } catch {
    return '—'
  }
}

function formatDuration(seconds?: number | null): string {
  if (seconds == null) return ''
  if (seconds < 60) return `${Math.round(seconds)}s`
  const m = Math.floor(seconds / 60)
  const s = Math.round(seconds % 60)
  if (m >= 60) {
    const h = Math.floor(m / 60)
    return `${h}h ${m % 60}m`
  }
  return `${m}m ${s}s`
}

function buildHeading(
  sessionTradeNum?: number | null,
  candidateRef?: string | null,
  flowType?: FlowType,
): string {
  if (sessionTradeNum) return `#${sessionTradeNum}`
  if (candidateRef) return candidateRef
  return 'Trade Story'
}

function buildSecondaryRef(
  sessionTradeNum?: number | null,
  candidateRef?: string | null,
  flowType?: FlowType,
): string | null {
  if (flowType === 'promoted' && candidateRef && sessionTradeNum) {
    return `${candidateRef} → Trade #${sessionTradeNum}`
  }
  return null
}

const DOT_SIZE = 14
const LINE_WIDTH = 2

function DotIndicator({ status }: { status: TimelineEvent['status'] }) {
  const base: React.CSSProperties = {
    width: DOT_SIZE,
    height: DOT_SIZE,
    borderRadius: '50%',
    flexShrink: 0,
  }

  if (status === 'completed') {
    return <div style={{ ...base, background: '#22c55e' }} />
  }
  if (status === 'current') {
    return (
      <div style={{ ...base, background: '#c9a84c', boxShadow: '0 0 8px #c9a84c88', animation: 'pulse 1.5s ease-in-out infinite' }} />
    )
  }
  // pending
  return (
    <div style={{ ...base, background: 'transparent', border: '2px solid #475569' }} />
  )
}

export function StoryTimeline({
  events,
  flowType,
  sessionTradeNum,
  tradeId,
  candidateRef,
  mode = 'trader',
}: StoryTimelineProps) {
  const heading = buildHeading(sessionTradeNum, candidateRef, flowType)
  const secondaryRef = buildSecondaryRef(sessionTradeNum, candidateRef, flowType)

  return (
    <div className="story-timeline" style={{ padding: '8px 0' }}>
      {/* Pulse animation */}
      <style>{`@keyframes pulse { 0%, 100% { opacity: 1; } 50% { opacity: 0.5; } }`}</style>

      {/* Heading */}
      <div style={{ marginBottom: 16 }}>
        <h3
          style={{ color: '#edf3ff', margin: 0, fontSize: '1.1rem', fontWeight: 700 }}
          title={tradeId || undefined}
        >
          {heading}
        </h3>
        {secondaryRef && (
          <div style={{ color: '#a9b7d4', fontSize: '0.82rem', marginTop: 2 }}>
            {secondaryRef}
          </div>
        )}
        <div style={{
          display: 'inline-block', marginTop: 4, fontSize: '0.72rem', fontWeight: 600,
          padding: '1px 6px', borderRadius: 4,
          background: flowType === 'promoted' ? 'rgba(201,168,76,0.12)' : flowType === 'unresolved' ? 'rgba(124,180,255,0.12)' : 'rgba(34,197,94,0.12)',
          color: flowType === 'promoted' ? '#c9a84c' : flowType === 'unresolved' ? '#7cb4ff' : '#22c55e',
          border: `1px solid ${flowType === 'promoted' ? 'rgba(201,168,76,0.3)' : flowType === 'unresolved' ? 'rgba(124,180,255,0.25)' : 'rgba(34,197,94,0.25)'}`,
        }}>
          {flowType}
        </div>
      </div>

      {/* Timeline */}
      <div style={{ position: 'relative', paddingLeft: DOT_SIZE / 2 + 16 }}>
        {events.map((event, i) => {
          const isLast = i === events.length - 1
          const duration = formatDuration(event.duration_since_previous)

          return (
            <div key={`${event.stage}-${i}`} style={{ position: 'relative', paddingBottom: isLast ? 0 : 20 }}>
              {/* Vertical line */}
              {!isLast && (
                <div style={{
                  position: 'absolute',
                  left: -(DOT_SIZE / 2 + 16) + DOT_SIZE / 2 - LINE_WIDTH / 2,
                  top: DOT_SIZE + 2,
                  bottom: 0,
                  width: LINE_WIDTH,
                  background: event.status === 'completed' ? '#22c55e44' : '#475569',
                }} />
              )}

              {/* Dot */}
              <div style={{
                position: 'absolute',
                left: -(DOT_SIZE / 2 + 16),
                top: 2,
              }}>
                <DotIndicator status={event.status} />
              </div>

              {/* Content */}
              <div>
                <div style={{ display: 'flex', alignItems: 'baseline', gap: 8, flexWrap: 'wrap' }}>
                  <span style={{
                    color: event.status === 'pending' ? '#64748b' : '#edf3ff',
                    fontWeight: 600, fontSize: '0.9rem',
                  }}>
                    {formatStage(event.stage)}
                  </span>
                  <span style={{ color: '#64748b', fontSize: '0.78rem' }}>
                    {formatTimestamp(event.timestamp)}
                  </span>
                  {duration && (
                    <span style={{ color: '#475569', fontSize: '0.75rem' }}>
                      +{duration}
                    </span>
                  )}
                </div>

                {/* Details */}
                {event.details && Object.keys(event.details).length > 0 && (
                  <div style={{ marginTop: 4 }}>
                    <EventDetailRenderer details={event.details} mode={mode} />
                  </div>
                )}
              </div>
            </div>
          )
        })}
      </div>
    </div>
  )
}

/** Classify flow type from trade data */
export function classifyFlowType(
  candidateRef?: string | null,
  sessionTradeNum?: number | null,
): FlowType {
  if (candidateRef && sessionTradeNum) return 'promoted'
  if (candidateRef && !sessionTradeNum) return 'unresolved'
  return 'normal'
}
