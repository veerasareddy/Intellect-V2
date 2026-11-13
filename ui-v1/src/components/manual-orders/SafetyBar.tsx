import type { SafetyStatus } from '../../types/manual-orders'

interface SafetyBarProps {
  status: SafetyStatus
  /**
   * False when this page cannot reach the Intellect server (live/serverReachability).
   * The broker / ready values are then unknown, not "disconnected" — showing
   * DISCONNECTED/NOT READY told the operator the broker was down when it was
   * the page that had lost the server (2026-10-26).
   */
  serverReachable?: boolean
}

function StatusBadge({ ok, labelOn, labelOff, variant }: {
  ok: boolean
  labelOn: string
  labelOff: string
  variant: 'green-red' | 'amber-off' | 'green-off'
}) {
  const label = ok ? labelOn : labelOff
  let cls = 'badge '
  if (variant === 'green-red') cls += ok ? 'live' : 'error'
  else if (variant === 'amber-off') cls += ok ? 'warming' : ''
  else cls += ok ? 'live' : 'error'
  return <span className={cls} style={{ fontSize: '0.58rem', padding: '1px 5px' }}>{label}</span>
}

export function SafetyBar({ status, serverReachable = true }: SafetyBarProps) {
  if (!serverReachable) {
    return (
      <div role="alert" style={{
        display: 'flex', alignItems: 'center', gap: 6, padding: '2px 8px',
        fontSize: '0.64rem', fontFamily: "'SF Mono', 'Fira Code', Consolas, monospace",
        background: 'rgba(245,158,11,0.08)', border: '1px solid rgba(245,158,11,0.35)',
        borderRadius: 4, flex: 1, color: '#fbbf24', fontWeight: 700,
      }}>
        <span className="badge warming" style={{ fontSize: '0.58rem', padding: '1px 5px' }}>SERVER UNREACHABLE</span>
        <span style={{ fontWeight: 600 }}>Reconnecting — prices and order status on this page are frozen</span>
      </div>
    )
  }

  const critical = status.killSwitch || !status.brokerConnected

  return (
    <div style={{
      display: 'flex',
      alignItems: 'center',
      gap: 6,
      padding: '2px 8px',
      fontSize: '0.64rem',
      fontFamily: "'SF Mono', 'Fira Code', Consolas, monospace",
      background: critical ? 'rgba(248,113,113,0.06)' : 'rgba(255,255,255,0.02)',
      border: critical ? '1px solid rgba(248,113,113,0.2)' : '1px solid var(--border-panel)',
      borderRadius: 4,
      flex: 1,
    }}>
      <StatusBadge ok={!status.killSwitch} labelOn="KILL OFF" labelOff="KILL ON" variant="green-red" />
      <StatusBadge ok={status.brokerConnected} labelOn="CONNECTED" labelOff="DISCONNECTED" variant="green-red" />
      <StatusBadge ok={!status.dryRun} labelOn="LIVE" labelOff="DRY RUN" variant="amber-off" />
      <StatusBadge ok={status.ready} labelOn="READY" labelOff="NOT READY" variant="green-off" />
      {critical && (
        <span style={{
          marginLeft: 'auto',
          color: 'var(--accent-red)',
          fontSize: '0.62rem',
          fontWeight: 700,
          letterSpacing: '0.5px',
        }}>
          ⚠ TRADING DISABLED
        </span>
      )}
    </div>
  )
}
