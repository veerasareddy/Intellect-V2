/**
 * DataSourceBadge - HyperCare visibility component
 * 
 * Displays mode/source/degraded_reason for any page that uses
 * runtime data. Required for Phase 1 HyperCare compliance.
 */
import type { CSSProperties } from 'react'

export interface DataSourceInfo {
  mode?: string
  source?: string
  degraded_reason?: string | null
}

interface DataSourceBadgeProps {
  info: DataSourceInfo
  compact?: boolean
}

export function DataSourceBadge({ info, compact = false }: DataSourceBadgeProps) {
  const { mode, source, degraded_reason } = info
  
  if (!mode && !source) return null
  
  const isModernOnly = mode === 'modern_only'
  const isRuntimeStore = source === 'runtime_store'
  const isDegraded = source === 'degraded'
  const isLegacy = source === 'legacy_dashboard' || source === 'legacy_fallback'
  
  // Determine colors
  const modeColor = isModernOnly ? '#22c55e' : '#eab308'
  const sourceColor = isRuntimeStore ? '#22c55e' : isDegraded ? '#ef4444' : '#eab308'
  
  const badgeStyle: CSSProperties = {
    display: 'inline-flex',
    alignItems: 'center',
    gap: compact ? 4 : 8,
    padding: compact ? '2px 6px' : '4px 10px',
    borderRadius: 6,
    fontSize: compact ? 9 : 11,
    fontWeight: 600,
    background: isDegraded ? 'rgba(239, 68, 68, 0.1)' : isLegacy ? 'rgba(234, 179, 8, 0.1)' : 'rgba(34, 197, 94, 0.1)',
    border: `1px solid ${isDegraded ? 'rgba(239, 68, 68, 0.3)' : isLegacy ? 'rgba(234, 179, 8, 0.3)' : 'rgba(34, 197, 94, 0.3)'}`,
  }
  
  const dotStyle = (color: string): CSSProperties => ({
    width: compact ? 6 : 8,
    height: compact ? 6 : 8,
    borderRadius: '50%',
    background: color,
  })
  
  const labelStyle: CSSProperties = {
    color: '#94a3b8',
    fontSize: compact ? 8 : 10,
  }
  
  const valueStyle = (color: string): CSSProperties => ({
    color,
    textTransform: 'uppercase' as const,
  })
  
  if (compact) {
    return (
      <div style={badgeStyle}>
        <span style={dotStyle(sourceColor)} />
        <span style={valueStyle(sourceColor)}>
          {isRuntimeStore ? 'RUNTIME' : isDegraded ? 'DEGRADED' : 'LEGACY'}
        </span>
        {isDegraded && degraded_reason && (
          <span style={{ color: '#ef4444', fontSize: 8 }}>({degraded_reason})</span>
        )}
      </div>
    )
  }
  
  return (
    <div style={badgeStyle}>
      <span style={labelStyle}>Source:</span>
      <span style={dotStyle(sourceColor)} />
      <span style={valueStyle(sourceColor)}>
        {isRuntimeStore ? 'RUNTIME' : isDegraded ? 'DEGRADED' : 'UNKNOWN'}
      </span>
      {isDegraded && degraded_reason && (
        <>
          <span style={{ color: '#334155' }}>|</span>
          <span style={{ color: '#ef4444' }}>{degraded_reason}</span>
        </>
      )}
    </div>
  )
}

/**
 * Inline version for page headers
 */
export function DataSourceChip({ info }: { info: DataSourceInfo }) {
  const { source, degraded_reason } = info
  
  if (!source) return null
  
  const isRuntimeStore = source === 'runtime_store'
  const isDegraded = source === 'degraded'
  
  const tone = isRuntimeStore ? 'live' : isDegraded ? 'offline' : 'warn'
  const label = isRuntimeStore ? 'RUNTIME' : isDegraded ? 'DEGRADED' : 'LEGACY'
  
  const chipStyle: CSSProperties = {
    display: 'inline-flex',
    alignItems: 'center',
    gap: 4,
    padding: '2px 8px',
    borderRadius: 4,
    fontSize: 10,
    fontWeight: 600,
    background: tone === 'live' ? 'rgba(34, 197, 94, 0.15)' : tone === 'offline' ? 'rgba(239, 68, 68, 0.15)' : 'rgba(234, 179, 8, 0.15)',
    color: tone === 'live' ? '#22c55e' : tone === 'offline' ? '#ef4444' : '#eab308',
    border: `1px solid ${tone === 'live' ? 'rgba(34, 197, 94, 0.3)' : tone === 'offline' ? 'rgba(239, 68, 68, 0.3)' : 'rgba(234, 179, 8, 0.3)'}`,
  }
  
  return (
    <span style={chipStyle}>
      {label}
      {isDegraded && degraded_reason && (
        <span style={{ fontWeight: 400, opacity: 0.8 }}>: {degraded_reason}</span>
      )}
    </span>
  )
}
