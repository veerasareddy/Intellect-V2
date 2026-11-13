import { type CSSProperties, useEffect, useRef, useState } from 'react'
import { getHealthFull, systemRestart, systemStop } from '../../services/api'
import { useQueryClient } from '@tanstack/react-query'

// ── Session helper (mirrors AppPageHeader — reads same localStorage keys) ─────
function getSessionDisplay(): { name: string; role: string } {
  try {
    const stored = localStorage.getItem('intellect_auth_user') ?? ''
    const token  = localStorage.getItem('intellect_auth_token') ?? ''
    const role   = token ? (JSON.parse(atob(token)).role ?? '') : ''
    const name   = stored || (token ? (JSON.parse(atob(token)).sub ?? '') : '')
    return { name, role }
  } catch { return { name: '', role: '' } }
}

function signOut() {
  try {
    ['intellect_auth_token', 'intellect_auth_user', 'intellect_auth_env', 'intellect_auth_expiry']
      .forEach(k => localStorage.removeItem(k))
  } catch { /* ignore */ }
  if (typeof window !== 'undefined') {
    window.history.replaceState(null, '', '/login')
    window.location.reload()
  }
}

interface SystemInfo {
  environment?: string
  dry_run?: boolean
  running?: boolean
  shutdown?: boolean
}

interface Props {
  system: SystemInfo
  onRefresh?: (health: any) => void
  showRestart?: boolean
  restartRequired?: boolean
}

const buttonBase: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  gap: 4,
  border: 'none',
  fontFamily: 'monospace',
  whiteSpace: 'nowrap',
}

export function SystemControlBar({ system, onRefresh, showRestart = true, restartRequired: externalRestartRequired }: Props) {
  const queryClient = useQueryClient()
  const [restartPending, setRestartPending] = useState(false)
  const [configDirty, setConfigDirty] = useState(false)
  // Local override for instant UI feedback after toggle
  const [dryRunOverride, setDryRunOverride] = useState<boolean | null>(null)
  const overrideTimer = useRef<ReturnType<typeof setTimeout> | null>(null)

  // ── Reactive session — re-reads localStorage after login ─────────────
  const [session, setSession] = useState<{ name: string; role: string }>(() => getSessionDisplay())
  useEffect(() => {
    setSession(getSessionDisplay())
    function onStorage(e: StorageEvent) {
      if (e.key === 'intellect_auth_user' || e.key === 'intellect_auth_token') {
        setSession(getSessionDisplay())
      }
    }
    window.addEventListener('storage', onStorage)
    return () => window.removeEventListener('storage', onStorage)
  }, [])

  const env = system.environment?.toLowerCase() || 'paper'
  const isLive = env.startsWith('live')
  // Use local override if set, otherwise fall back to prop
  const isDry = dryRunOverride !== null ? dryRunOverride : (system.dry_run ?? false)
  const isRunning = system.running ?? false
  const needsRestart = externalRestartRequired || configDirty

  // Clear override when prop catches up
  useEffect(() => {
    if (dryRunOverride !== null && system.dry_run === dryRunOverride) {
      setDryRunOverride(null)
    }
  }, [system.dry_run, dryRunOverride])

  // Poll for config changes that need restart
  useEffect(() => {
    const check = async () => {
      try {
        const resp = await fetch('/api/config/meta')
        const data = await resp.json()
        const lastApplied = data?.data?.last_applied_at
        const lastChanged = data?.data?.last_changed_at
        if (lastChanged && lastApplied && lastChanged > lastApplied) {
          setConfigDirty(true)
        } else {
          setConfigDirty(false)
        }
      } catch { /* ignore */ }
    }
    check()
    const interval = setInterval(check, 10000)
    return () => clearInterval(interval)
  }, [])

  const handleDryRunToggle = async () => {
    const newState = !isDry
    if (!newState && !confirm('⚠️ Switch to LIVE mode?\n\nReal orders will be placed with real money.')) return
    // Optimistic UI update — instant feedback
    setDryRunOverride(newState)
    // Clear override after 10s as safety net (queries should catch up well before)
    if (overrideTimer.current) clearTimeout(overrideTimer.current)
    overrideTimer.current = setTimeout(() => setDryRunOverride(null), 10_000)
    try {
      await fetch(`/api/system/dry-run?enabled=${newState}`, { method: 'POST' })
      // Invalidate all queries that carry dry_run state so every page updates
      queryClient.invalidateQueries({ queryKey: ['config-runtime-state'] })
      queryClient.invalidateQueries({ queryKey: ['health'] })
      const fresh = await getHealthFull()
      if (fresh && onRefresh) onRefresh(fresh)
    } catch (e) {
      // Revert optimistic update on failure
      setDryRunOverride(!newState)
      console.error('Failed to toggle dry_run:', e)
    }
  }

  const handleRestart = async () => {
    if (!confirm('Restart the system?\n\nThe backend will go offline for ~20 seconds while it restarts.')) return
    setRestartPending(true)
    try {
      await systemRestart()

      // Wait for TRADING READINESS, not just "the port answers".
      //
      // This used to poll /api/health and reload the page the instant it got a
      // 200. FastAPI binds :8000 several seconds before IBKR is connected and
      // prices are flowing, so the reload landed on a page that rendered an
      // "Online" badge while the engine was still warming up — the operator saw
      // a healthy-looking system that could not yet trade.
      //
      // /api/system/restart-readiness reports the subsystems that actually
      // matter (broker_connected, prices_live, config_loaded) and returns
      // ready=true only when all of them are satisfied.
      let attempts = 0
      const maxAttempts = 40          // 40 x 3s = 120s ceiling
      const pollReadiness = () => {
        setTimeout(async () => {
          attempts++
          if (attempts > maxAttempts) {
            // Give up waiting for full readiness, but still refresh so the UI
            // reflects whatever state the backend reached rather than sitting
            // on a stale pre-restart page forever.
            setRestartPending(false)
            window.location.reload()
            return
          }
          try {
            const resp = await fetch('/api/system/restart-readiness', { cache: 'no-store' })
            if (resp.ok) {
              const body = await resp.json()
              if (body?.data?.ready === true) {
                window.location.reload()
                return
              }
            }
            pollReadiness()   // backend up but not trading-ready yet
          } catch {
            pollReadiness()   // backend still down
          }
        }, 3000)
      }
      setTimeout(pollReadiness, 5000)
    } catch {
      setRestartPending(false)
    }
  }

  const handleShutdown = async () => {
    if (!confirm('⚠️ Shutdown the system?\n\nAll services will stop. You will need to restart manually.')) return
    try {
      await systemStop()
    } catch { /* ignore — server going down will cause a network error */ }
  }

  return (
    <div style={{
      position: 'fixed', top: 8, right: 14,
      display: 'flex', alignItems: 'center', gap: 8, zIndex: 10001,
      background: 'linear-gradient(135deg, var(--bg-app, #0f172a) 0%, var(--bg-panel, #1e293b) 100%)',
      padding: '6px 12px', borderRadius: 14,
      border: '1px solid var(--border-panel, #334155)',
      boxShadow: '0 4px 20px rgba(0,0,0,0.4)',
    }}>
      {/* Environment + Status pill */}
      <div style={{
        display: 'flex', alignItems: 'center', gap: 6,
        padding: '4px 10px', borderRadius: 10,
        fontSize: 10, fontWeight: 700, letterSpacing: 0.8,
        background: isLive
          ? (isDry ? 'rgba(234,179,8,0.12)' : 'rgba(239,68,68,0.12)')
          : 'rgba(59,130,246,0.12)',
        border: `1px solid ${isLive ? (isDry ? 'rgba(234,179,8,0.3)' : 'rgba(239,68,68,0.3)') : 'rgba(59,130,246,0.3)'}`,
        color: isLive ? (isDry ? '#fbbf24' : '#f87171') : '#60a5fa',
      }}>
        <span style={{
          width: 6, height: 6, borderRadius: '50%',
          background: isLive ? (isDry ? '#eab308' : '#ef4444') : '#3b82f6',
          boxShadow: `0 0 6px ${isLive ? (isDry ? '#eab308' : '#ef4444') : '#3b82f6'}`,
          animation: isRunning ? 'pulse 2s ease-in-out infinite' : 'none',
        }} />
        {isLive ? (isDry ? 'LIVE · DRY RUN' : 'LIVE') : 'PAPER'}
        <span style={{ width: 1, height: 12, background: 'var(--border-panel, #334155)', margin: '0 2px' }} />
        <span style={{
          width: 6, height: 6, borderRadius: '50%',
          background: isRunning ? '#22c55e' : '#ef4444',
          boxShadow: isRunning ? '0 0 6px #22c55e' : '0 0 6px #ef4444',
          animation: isRunning ? 'pulse 2s ease-in-out infinite' : 'none',
        }} />
        <span style={{ fontSize: 9, color: '#94a3b8', fontWeight: 500 }}>
          {isRunning ? 'Online' : 'Offline'}
        </span>
      </div>

      {/* Dry Run / Live status + toggle */}
      {isDry ? (
        <>
          <span style={{
            padding: '4px 10px', borderRadius: 10, fontSize: 10, fontWeight: 700,
            background: 'rgba(234,179,8,0.15)', border: '1px solid rgba(234,179,8,0.4)',
            color: '#fbbf24', letterSpacing: 0.3,
          }}>
            🛡️ DRY RUN ACTIVE
          </span>
          <button
            disabled={restartPending}
            onClick={handleDryRunToggle}
            style={{
              ...buttonBase,
              cursor: 'pointer', padding: '4px 10px', borderRadius: 10,
              fontSize: 9, fontWeight: 600,
              background: 'rgba(239,68,68,0.1)', border: '1px solid rgba(239,68,68,0.3)',
              color: '#f87171', opacity: 0.7,
            }}
            title="Disable dry run — real orders will execute"
          >
            🔴 Go Live
          </button>
        </>
      ) : (
        <>
          <span style={{
            padding: '4px 10px', borderRadius: 10, fontSize: 10, fontWeight: 700,
            background: 'rgba(239,68,68,0.18)', border: '1px solid rgba(239,68,68,0.5)',
            color: '#f87171', letterSpacing: 0.3, animation: 'pulse 2s ease-in-out infinite',
          }}>
            🔴 LIVE — REAL ORDERS
          </span>
          <button
            disabled={restartPending}
            onClick={handleDryRunToggle}
            style={{
              ...buttonBase,
              cursor: 'pointer', padding: '4px 10px', borderRadius: 10,
              fontSize: 10, fontWeight: 700,
              background: 'linear-gradient(135deg, rgba(234,179,8,0.2) 0%, rgba(234,179,8,0.3) 100%)',
              border: '1px solid rgba(234,179,8,0.5)',
              color: '#fbbf24',
            }}
            title="Enable dry run — stop real orders immediately"
          >
            🛡️ Enable Dry Run
          </button>
        </>
      )}

      {/* Restart Required indicator */}
      {needsRestart && (
        <span style={{
          padding: '3px 8px', borderRadius: 8,
          fontSize: 9, fontWeight: 700, letterSpacing: 0.5,
          background: 'rgba(239,68,68,0.15)',
          border: '1px solid rgba(239,68,68,0.4)',
          color: '#f87171',
          animation: 'pulse 1.5s ease-in-out infinite',
        }}>
          ⚠️ Restart Required
        </span>
      )}

      {/* Restart + Shutdown */}
      {showRestart && (
        <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
          <button
            disabled={restartPending}
            onClick={handleRestart}
            title={restartPending ? 'Restarting…' : 'Restart System'}
            style={{
              ...buttonBase,
              cursor: restartPending ? 'progress' : 'pointer',
              height: 28,
              padding: isRunning ? '0' : '0 10px',
              width: isRunning ? 28 : 'auto',
              borderRadius: 8,
              justifyContent: 'center',
              gap: 5,
              background: needsRestart || !isRunning
                ? 'linear-gradient(135deg, rgba(239,68,68,0.15) 0%, rgba(220,38,38,0.2) 100%)'
                : restartPending
                  ? 'linear-gradient(135deg, rgba(234,179,8,0.15) 0%, rgba(202,138,4,0.2) 100%)'
                  : 'linear-gradient(135deg, rgba(59,130,246,0.15) 0%, rgba(37,99,235,0.2) 100%)',
              border: needsRestart || !isRunning
                ? '1px solid rgba(239,68,68,0.4)'
                : restartPending
                  ? '1px solid rgba(234,179,8,0.4)'
                  : '1px solid rgba(59,130,246,0.4)',
              color: needsRestart || !isRunning ? '#f87171' : restartPending ? '#fbbf24' : '#60a5fa',
              animation: needsRestart || !isRunning ? 'pulse 1.5s ease-in-out infinite' : 'none',
              fontSize: 10, fontWeight: 700,
            }}
          >
            {restartPending ? (
              <><span style={{ fontSize: 12 }}>⏳</span>{!isRunning && <span style={{ marginLeft: 4 }}>Restarting…</span>}</>
            ) : (
              <>
                <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.5" strokeLinecap="round" strokeLinejoin="round" style={{ flexShrink: 0 }}>
                  <polyline points="23 4 23 10 17 10" />
                  <polyline points="1 20 1 14 7 14" />
                  <path d="M3.51 9a9 9 0 0 1 14.85-3.36L23 10M1 14l4.64 4.36A9 9 0 0 0 20.49 15" />
                </svg>
                {!isRunning && <span style={{ marginLeft: 4 }}>Restart</span>}
              </>
            )}
          </button>

          {/* Shutdown — icon only */}
          <button
            onClick={handleShutdown}
            title="Shutdown System"
            style={{
              ...buttonBase,
              cursor: 'pointer',
              width: 28, height: 28,
              padding: 0,
              borderRadius: 8,
              justifyContent: 'center',
              background: 'rgba(239,68,68,0.08)',
              border: '1px solid rgba(239,68,68,0.3)',
              color: '#f87171',
              transition: 'all 0.15s ease',
            }}
            onMouseEnter={e => {
              e.currentTarget.style.background = 'rgba(239,68,68,0.2)'
              e.currentTarget.style.borderColor = 'rgba(239,68,68,0.6)'
              e.currentTarget.style.boxShadow = '0 0 10px rgba(239,68,68,0.3)'
            }}
            onMouseLeave={e => {
              e.currentTarget.style.background = 'rgba(239,68,68,0.08)'
              e.currentTarget.style.borderColor = 'rgba(239,68,68,0.3)'
              e.currentTarget.style.boxShadow = 'none'
            }}
          >
            <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.5" strokeLinecap="round" strokeLinejoin="round">
              <path d="M18.36 6.64a9 9 0 1 1-12.73 0" />
              <line x1="12" y1="2" x2="12" y2="12" />
            </svg>
          </button>
        </div>
      )}

      {/* ── User strip — display name + sign out ─────────────────────────
           Lives inside the control bar so it's always visible and never
           clipped by a higher z-index element.                           */}
      {session.name && (
        <>
          {/* Thin divider between controls and user strip */}
          <div style={{ width: 1, height: 18, background: 'var(--border-panel, #334155)', flexShrink: 0, marginLeft: 4 }} />

          {/* Gold avatar initial */}
          <div style={{
            width: 22, height: 22, borderRadius: '50%', flexShrink: 0,
            background: 'linear-gradient(135deg, rgba(201,168,76,0.25), rgba(201,168,76,0.08))',
            border: '1px solid rgba(201,168,76,0.5)',
            display: 'flex', alignItems: 'center', justifyContent: 'center',
            fontSize: 9, fontWeight: 900, color: '#e2c87a',
          }}>
            {session.name[0]?.toUpperCase()}
          </div>

          {/* Display name */}
          <span style={{
            fontSize: 10, fontWeight: 700, color: '#cbd5e1',
            letterSpacing: '0.2px', lineHeight: 1,
            maxWidth: 110, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap',
          }}>
            {session.name}
          </span>

          {/* Sign-out button — always visible amber, pulses, turns red on hover */}
          <button
            type="button"
            onClick={signOut}
            title="Sign out"
            style={{
              ...buttonBase,
              width: 26, height: 26, borderRadius: 6,
              justifyContent: 'center',
              cursor: 'pointer', flexShrink: 0,
              background: 'rgba(201,168,76,0.12)',
              border: '1px solid rgba(201,168,76,0.4)',
              color: '#c9a84c',
              transition: 'all 0.15s ease',
              animation: 'signout-pulse 3s ease-in-out infinite',
            }}
            onMouseEnter={e => {
              e.currentTarget.style.color = '#f87171'
              e.currentTarget.style.borderColor = 'rgba(248,113,113,0.6)'
              e.currentTarget.style.background = 'rgba(248,113,113,0.15)'
              e.currentTarget.style.animation = 'none'
            }}
            onMouseLeave={e => {
              e.currentTarget.style.color = '#c9a84c'
              e.currentTarget.style.borderColor = 'rgba(201,168,76,0.4)'
              e.currentTarget.style.background = 'rgba(201,168,76,0.12)'
              e.currentTarget.style.animation = 'signout-pulse 3s ease-in-out infinite'
            }}
          >
            <svg width={12} height={12} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={2.4}>
              <path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4"/>
              <polyline points="16 17 21 12 16 7"/>
              <line x1="21" y1="12" x2="9" y2="12"/>
            </svg>
          </button>
        </>
      )}
    </div>
  )
}
