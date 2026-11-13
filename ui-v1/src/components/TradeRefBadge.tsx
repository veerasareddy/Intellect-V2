/**
 * TradeRefBadge — the ONE shared component for displaying Trade#.
 *
 * PRODUCTION FORMAT: Always shows both numbers when available
 * - Format: #129 (S15739) — display number (system ID)
 * - Display ID: Sequential session number (e.g., 129)
 * - System ID: Unique trade identifier (e.g., S15739, M12345)
 *
 * Rules:
 * - Primary label: #session_trade_num (system_trade_id) for executed trades
 * - Pre-trade: candidateRef only (e.g., C-12058)
 * - Environment chip: PAPER or LIVE beside it
 * - Click navigates to #trade-center?tab=story&trade={trade_id} or &candidate={candidateRef}
 * - Hover tooltip shows full trade information
 * - Promoted trades: tooltip shows "C-12058 → Trade #73 (S15739)"
 */

import { buildTradePageHref, buildCandidatePageHref } from '../utils/navigation'

interface TradeRefBadgeProps {
  tradeId?: string | null
  sessionTradeNum?: number | null
  candidateRef?: string | null
  environment?: string | null
  /** If true, render as a clickable link to story tab */
  linkToTimeline?: boolean
  /** Optional: smaller/muted style */
  compact?: boolean
  /** Optional: ultra-compact — show only #num, no (tradeId) suffix. For very narrow columns. */
  tiny?: boolean
}

function formatLabel(
  sessionTradeNum?: number | null,
  candidateRef?: string | null,
  tradeId?: string | null,
): string {
  // PRODUCTION FIX: Always show both numbers when available
  // Format: #129 (S15739) - display number (system ID)
  
  // Primary: session_trade_num for executed trades
  if (sessionTradeNum != null && sessionTradeNum !== 0) {
    const tid = tradeId || ''
    // Always show system ID in parentheses if available
    if (tid) {
      // System IDs like S15739 or M12345
      if (/^[SM]\d{5}$/.test(tid)) {
        return `#${sessionTradeNum} (${tid})`
      }
      // Legacy numeric trade_id
      if (/^\d+$/.test(tid)) {
        return `#${sessionTradeNum} (${tid})`
      }
      // UUID-style trade_id - show short suffix
      const parts = tid.split('-')
      const suffix = parts[parts.length - 1]
      const shortId = suffix?.length >= 6 ? suffix.slice(0, 8) : tid.slice(-8)
      return `#${sessionTradeNum} (${shortId})`
    }
    // Only session number available
    return `#${sessionTradeNum}`
  }
  // Secondary: candidateRef for pre-trade candidates
  if (candidateRef) {
    return candidateRef
  }
  // Fallback: raw trade_id only
  const tid = tradeId || ''
  if (tid) {
    // System IDs like S15739 or M12345
    if (/^[SM]\d{5}$/.test(tid)) {
      return tid
    }
    // Legacy numeric trade_id
    if (/^\d+$/.test(tid)) {
      return `#${tid}`
    }
    // UUID-style trade_id - show short suffix
    const parts = tid.split('-')
    const suffix = parts[parts.length - 1]
    return suffix?.length >= 6 ? `#${suffix.slice(0, 8)}` : `#${tid.slice(-8)}`
  }
  return '—'
}

function envLabel(environment?: string | null): string {
  if (!environment) return ''
  const normalized = environment.toUpperCase().trim()
  if (normalized === 'PAPER' || normalized === 'LIVE') return normalized
  return normalized
}

function buildTooltip(
  sessionTradeNum?: number | null,
  candidateRef?: string | null,
  tradeId?: string | null,
): string {
  // PRODUCTION FIX: Enhanced tooltip with full trade information
  const parts: string[] = []
  
  if (sessionTradeNum) {
    parts.push(`Display ID: #${sessionTradeNum}`)
  }
  if (tradeId) {
    parts.push(`System ID: ${tradeId}`)
  }
  if (candidateRef) {
    parts.push(`Candidate: ${candidateRef}`)
  }
  
  // Promoted trade: show continuity
  if (sessionTradeNum && candidateRef) {
    return `${candidateRef} → Trade #${sessionTradeNum}${tradeId ? ` (${tradeId})` : ''}`
  }
  
  return parts.join(' | ') || tradeId || ''
}

export function TradeRefBadge({
  tradeId,
  sessionTradeNum,
  candidateRef,
  environment,
  linkToTimeline = true,
  compact = false,
  tiny = false,
}: TradeRefBadgeProps) {
  // tiny mode: show only #num (no tradeId suffix) — for very narrow table columns
  const tinyLabel = sessionTradeNum != null && sessionTradeNum !== 0
    ? `#${sessionTradeNum}`
    : (tradeId ? `#${tradeId.slice(-6)}` : '—')

  const label = tiny ? tinyLabel : formatLabel(sessionTradeNum, candidateRef, tradeId)
  const env = envLabel(environment)
  // Always show full detail in tooltip so tiny mode isn't lossy
  const tooltip = buildTooltip(sessionTradeNum, candidateRef, tradeId)

  const badge = (
    <span
      className="trade-ref-badge"
      style={{
        display: 'inline-flex',
        alignItems: 'center',
        gap: '4px',
        fontSize: tiny ? '0.75rem' : compact ? '0.82rem' : '0.9rem',
      }}
    >
      <span
        style={{
          color: '#c9a84c',
          fontWeight: 700,
          fontFamily: 'ui-monospace, SFMono-Regular, Menlo, monospace',
        }}
      >
        {label}
      </span>
      {env ? (
        <span
          style={{
            fontSize: '0.7rem',
            fontWeight: 600,
            padding: '1px 5px',
            borderRadius: '4px',
            background: env === 'LIVE' ? 'rgba(255,100,100,0.15)' : 'rgba(124,180,255,0.12)',
            color: env === 'LIVE' ? '#ff8a8a' : '#7cb4ff',
            border: `1px solid ${env === 'LIVE' ? 'rgba(255,100,100,0.3)' : 'rgba(124,180,255,0.25)'}`,
          }}
        >
          {env}
        </span>
      ) : null}
    </span>
  )

  if (linkToTimeline) {
    // Determine the correct href
    let href: string | null = null
    if (tradeId) {
      href = buildTradePageHref(tradeId)
    } else if (candidateRef) {
      href = buildCandidatePageHref(candidateRef)
    }

    if (href) {
      return (
        <a
          href={href}
          style={{ textDecoration: 'none' }}
          title={tooltip}
        >
          {badge}
        </a>
      )
    }
  }

  return <span title={tooltip}>{badge}</span>
}
