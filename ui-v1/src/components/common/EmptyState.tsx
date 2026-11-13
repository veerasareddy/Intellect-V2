import type { ReactNode } from 'react'

export interface EmptyStateProps {
  message: string
  hint?: string
  icon?: ReactNode
}

/**
 * Centered empty-state component with contextual message, optional hint, and optional icon.
 * Used across all pages to replace blank space, contradictory "No trades yet", or rows of dashes.
 */
export function EmptyState({ message, hint, icon }: EmptyStateProps) {
  return (
    <div
      className="empty-state"
      style={{
        display: 'flex',
        flexDirection: 'column',
        alignItems: 'center',
        justifyContent: 'center',
        padding: '32px 16px',
        textAlign: 'center',
        gap: '8px',
      }}
    >
      {icon ? (
        <div className="empty-state__icon" style={{ fontSize: '2rem', opacity: 0.7 }}>
          {icon}
        </div>
      ) : null}
      <div
        className="empty-state__message"
        style={{ color: '#a9b7d4', fontSize: '0.95rem', fontWeight: 500 }}
      >
        {message}
      </div>
      {hint ? (
        <div
          className="empty-state__hint"
          style={{ color: '#6b7a99', fontSize: '0.85rem' }}
        >
          {hint}
        </div>
      ) : null}
    </div>
  )
}
