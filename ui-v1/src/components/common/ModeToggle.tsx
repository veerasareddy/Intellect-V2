/**
 * ModeToggle — toggle between Trader Mode and Debug Mode.
 *
 * Persists to localStorage via ModeContext.
 * Placed in the navigation sidebar.
 *
 * Validates: Requirements 11.1, 11.6
 */

import { useMode } from '../../hooks/useModeContext'

export function ModeToggle() {
  const { mode, setMode } = useMode()
  const isDebug = mode === 'debug'

  return (
    <button
      type="button"
      onClick={() => setMode(isDebug ? 'trader' : 'debug')}
      title={isDebug ? 'Switch to Trader Mode' : 'Switch to Debug Mode'}
      style={{
        display: 'flex',
        flexDirection: 'column',
        alignItems: 'center',
        justifyContent: 'center',
        width: 52,
        height: 36,
        borderRadius: 8,
        border: `1px solid ${isDebug ? 'rgba(124,180,255,0.3)' : '#1e293b'}`,
        background: isDebug ? 'rgba(124,180,255,0.08)' : 'transparent',
        color: isDebug ? '#7cb4ff' : '#475569',
        cursor: 'pointer',
        fontSize: '0.6rem',
        fontWeight: 700,
        letterSpacing: '0.5px',
        transition: 'all 0.15s',
      }}
    >
      {isDebug ? 'DEBUG' : 'TRADER'}
    </button>
  )
}
