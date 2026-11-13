/**
 * First-login setup panel.
 *
 * A new user logs in, lands on a dashboard with no numbers, and cannot tell
 * whether the product is broken or simply not finished setting up. With no broker
 * session there genuinely is no market data — charts, quotes and option chains are
 * all served from live caches — so the empty screen is correct but unexplained.
 * That ambiguity is what makes a working install feel untrustworthy.
 *
 * This panel replaces the guessing. It reads /api/system/readiness and shows the
 * remaining steps with the exact next action for each, refreshing as the user
 * completes them so progress is visible.
 *
 * It hides itself once setup is complete, and never blocks the UI.
 */

import { useCallback, useEffect, useState } from 'react'

const POLL_MS = 15_000
const DISMISS_KEY = 'intellect_setup_panel_dismissed'
// Steps the user has permanently suppressed (e.g. Telegram — optional, one-time nag only)
const SUPPRESSED_STEPS_KEY = 'intellect_setup_steps_suppressed'
const SUPPRESSABLE_STEPS = new Set(['telegram'])

function loadSuppressed(): Set<string> {
  try {
    const raw = localStorage.getItem(SUPPRESSED_STEPS_KEY)
    return raw ? new Set(JSON.parse(raw) as string[]) : new Set()
  } catch { return new Set() }
}
function saveSuppressed(keys: Set<string>) {
  try { localStorage.setItem(SUPPRESSED_STEPS_KEY, JSON.stringify([...keys])) } catch { /* ignore */ }
}

type StepStatus = 'ok' | 'action_needed' | 'attention' | 'unknown'

interface SetupStep {
  key: string
  title: string
  status: StepStatus
  detail?: string
  action?: string
  blocking?: boolean
}

interface Readiness {
  ready_for_live_data: boolean
  setup_complete: boolean
  /** Process is still inside its normal boot window and the only outstanding
   *  steps are ones that resolve themselves (broker session, cache warmup). */
  starting_up?: boolean
  uptime_seconds?: number
  summary: string
  next_action?: string
  steps: SetupStep[]
}

const STEP_STYLE: Record<StepStatus, { icon: string; color: string; label: string }> = {
  ok:            { icon: '✓', color: '#4ade80', label: 'Done' },
  action_needed: { icon: '!', color: '#fbbf24', label: 'Action needed' },
  attention:     { icon: '…', color: '#93c5fd', label: 'In progress' },
  unknown:       { icon: '?', color: '#94a3b8', label: 'Unknown' },
}

async function fetchReadiness(): Promise<Readiness | null> {
  try {
    const res = await fetch('/api/system/readiness', { cache: 'no-store' })
    if (!res.ok) return null
    const body = await res.json()
    const data = body?.data ?? body
    if (!data || !Array.isArray(data.steps)) return null
    return data as Readiness
  } catch {
    return null
  }
}

export function SetupChecklist({ onNavigateConfig }: { onNavigateConfig?: () => void }) {
  const [data, setData] = useState<Readiness | null>(null)
  const [dismissed, setDismissed] = useState<boolean>(() => {
    try { return localStorage.getItem(DISMISS_KEY) === '1' } catch { return false }
  })
  const [suppressed, setSuppressed] = useState<Set<string>>(() => loadSuppressed())
  const [collapsed, setCollapsed] = useState<boolean>(false)
  const [busy, setBusy] = useState(false)

  const load = useCallback(async () => {
    const next = await fetchReadiness()
    if (next) setData(next)
  }, [])

  useEffect(() => {
    load()
    const id = window.setInterval(load, POLL_MS)
    return () => window.clearInterval(id)
  }, [load])

  // Once everything is set up, stop nagging and clear the dismissal so the panel
  // can return if the user's setup later regresses (e.g. broker disconnected).
  useEffect(() => {
    if (data?.setup_complete) {
      try { localStorage.removeItem(DISMISS_KEY) } catch { /* ignore */ }
    }
  }, [data?.setup_complete])

  const suppressStep = (key: string) => {
    setSuppressed(prev => {
      const next = new Set(prev)
      next.add(key)
      saveSuppressed(next)
      return next
    })
  }

  const refresh = async () => {
    setBusy(true)
    await load()
    // Brief hold so the button visibly acknowledges the click.
    window.setTimeout(() => setBusy(false), 400)
  }

  if (!data) return null
  if (data.setup_complete) return null
  // User explicitly dismissed — respect it unless there's a blocking step
  // (e.g. broker connected but position unprotected — that must still show)
  const hasBlocking = data.steps.some(s => s.blocking && s.status !== 'ok' && !suppressed.has(s.key))
  if (dismissed && !hasBlocking) return null

  // Boot in progress: the broker session and cache warmup take tens of seconds,
  // and during that window "not connected yet" is correct rather than wrong.
  // Rendering the full amber checklist here meant EVERY restart flashed
  // "Broker connection: IN PROGRESS / Live market data: ACTION NEEDED / The
  // dashboard stays empty until a broker is connected" before settling seconds
  // later — which reads as the product breaking on every restart. Say what is
  // actually happening instead. The backend only sets this flag while the
  // outstanding steps are self-resolving ones, so a real misconfiguration
  // (Telegram not enrolled, no broker linked at all) still shows in full.
  if (data.starting_up) {
    return (
      <section
        aria-label="Starting up"
        aria-live="polite"
        style={{
          margin: '12px 12px 0',
          borderRadius: 12,
          border: '1px solid rgba(147,197,253,0.28)',
          background: 'linear-gradient(135deg, rgba(20,28,45,0.96), rgba(11,17,32,0.98))',
          padding: '11px 16px',
          display: 'flex', alignItems: 'center', gap: 12,
        }}
      >
        <span
          aria-hidden="true"
          style={{
            width: 13, height: 13, borderRadius: '50%',
            border: '2px solid rgba(147,197,253,0.28)',
            borderTopColor: '#93c5fd',
            animation: 'intellect-spin 0.9s linear infinite',
            flexShrink: 0,
          }}
        />
        <style>{'@keyframes intellect-spin{to{transform:rotate(360deg)}}'}</style>
        <div style={{ minWidth: 0 }}>
          <div style={{ fontSize: 12, fontWeight: 700, color: '#dbeafe' }}>
            Starting up — connecting to your broker
          </div>
          <div style={{ fontSize: 11, color: '#94a3b8', marginTop: 2 }}>
            Prices, charts and the option chain fill in as the session establishes.
            This normally takes under a minute.
          </div>
        </div>
      </section>
    )
  }

  const remaining = data.steps.filter(s => s.status !== 'ok' && !suppressed.has(s.key))
  // If all non-suppressed steps are done, nothing to show
  if (remaining.length === 0 && !hasBlocking) return null
  const done = data.steps.length - remaining.length
  const pct = data.steps.length ? Math.round((done / data.steps.length) * 100) : 0

  return (
    <section
      aria-label="Setup checklist"
      style={{
        position: 'fixed',
        top: 0,
        left: 80,
        right: 0,
        zIndex: 99,
        borderBottom: '1px solid rgba(201,168,76,0.35)',
        background: 'linear-gradient(135deg, rgba(20,28,45,0.97), rgba(11,17,32,0.99))',
        overflow: 'visible',
      }}
    >
      {/* Header */}
      <div style={{
        display: 'flex', alignItems: 'center', gap: 8,
        padding: '10px 12px',
        borderBottom: '1px solid rgba(30,41,59,0.9)',
      }}>
        {/* Action buttons on the LEFT — never covered by the top-right SystemControlBar */}
        <button
          type="button"
          onClick={() => {
            try { localStorage.setItem(DISMISS_KEY, '1') } catch { /* ignore */ }
            setDismissed(true)
          }}
          aria-label="Hide setup checklist"
          title="Hide — you can re-open from Config"
          style={{
            flexShrink: 0, padding: '4px 8px', borderRadius: 6, fontSize: 10, fontWeight: 700,
            background: 'rgba(100,116,139,0.15)', color: '#94a3b8',
            border: '1px solid #1e293b', cursor: 'pointer',
          }}
        >
          OK, hide
        </button>
        <button
          type="button"
          onClick={refresh}
          disabled={busy}
          aria-label="Re-check setup status"
          style={{
            flexShrink: 0, padding: '4px 8px', borderRadius: 6, fontSize: 10, fontWeight: 700,
            background: 'rgba(201,168,76,0.12)', color: '#e2c87a',
            border: '1px solid rgba(201,168,76,0.4)',
            cursor: busy ? 'default' : 'pointer', opacity: busy ? 0.6 : 1,
          }}
        >
          {busy ? '…' : 'Re-check'}
        </button>
        <span aria-hidden="true" style={{ fontSize: 16, flexShrink: 0 }}>🚀</span>
        <div
          style={{ flex: 1, minWidth: 0, cursor: 'pointer' }}
          onClick={() => setCollapsed(c => !c)}
        >
          <div style={{ fontSize: 12, fontWeight: 800, color: '#e2e8f0', whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>
            Finish setting up — {done} of {data.steps.length} done
            <span style={{ marginLeft: 6, fontSize: 9, color: '#475569' }}>{collapsed ? '▼' : '▲'}</span>
          </div>
        </div>
      </div>

      {/* Progress bar */}
      <div style={{ height: 3, background: '#0f172a' }}>
        <div style={{
          height: '100%', width: `${pct}%`,
          background: 'linear-gradient(90deg, #c9a84c, #4ade80)',
          transition: 'width 0.4s ease',
        }} />
      </div>

      {/* Collapsible steps */}
      {!collapsed && (
      <div>
      {/* Steps */}
      <div style={{ padding: '10px 16px 14px' }}>
        {data.steps.map(step => {
          if (suppressed.has(step.key)) return null
          const s = STEP_STYLE[step.status] ?? STEP_STYLE.unknown
          const isDone = step.status === 'ok'
          const canSuppress = SUPPRESSABLE_STEPS.has(step.key) && !isDone
          return (
            <div
              key={step.key}
              style={{
                display: 'flex', gap: 12, padding: '9px 0',
                borderBottom: '1px solid rgba(30,41,59,0.5)',
                opacity: isDone ? 0.65 : 1,
              }}
            >
              <span
                aria-hidden="true"
                style={{
                  flexShrink: 0, width: 20, height: 20, borderRadius: '50%',
                  display: 'flex', alignItems: 'center', justifyContent: 'center',
                  fontSize: 11, fontWeight: 800,
                  background: `${s.color}1f`, color: s.color,
                  border: `1px solid ${s.color}55`,
                }}
              >
                {s.icon}
              </span>
              <div style={{ minWidth: 0, flex: 1 }}>
                <div style={{ fontSize: 12, fontWeight: 700, color: isDone ? '#94a3b8' : '#e2e8f0' }}>
                  {step.title}
                  <span style={{
                    marginLeft: 8, fontSize: 9, fontWeight: 600,
                    color: s.color, textTransform: 'uppercase', letterSpacing: '0.4px',
                  }}>
                    {s.label}
                  </span>
                </div>
                {step.detail && (
                  <div style={{ fontSize: 11, color: '#cbd5e1', marginTop: 3, lineHeight: 1.5 }}>
                    {step.detail}
                  </div>
                )}
                {!isDone && step.action && (
                  <div style={{ fontSize: 11, color: '#fbbf24', marginTop: 4, lineHeight: 1.5 }}>
                    → {step.action}
                  </div>
                )}
                {canSuppress && (
                  <button
                    type="button"
                    onClick={() => suppressStep(step.key)}
                    style={{
                      marginTop: 6, padding: '2px 8px', borderRadius: 5,
                      fontSize: 10, fontWeight: 600,
                      background: 'transparent', color: '#64748b',
                      border: '1px solid #1e293b', cursor: 'pointer',
                    }}
                  >
                    OK, don't show this again
                  </button>
                )}
              </div>
            </div>
          )
        })}

        {onNavigateConfig && remaining.some(s => s.key === 'telegram' || s.key === 'broker') && !suppressed.has('telegram') && (
          <button
            type="button"
            onClick={onNavigateConfig}
            style={{
              marginTop: 12, padding: '8px 16px', borderRadius: 8,
              fontSize: 12, fontWeight: 700,
              background: 'linear-gradient(135deg, #c9a84c, #b8973c)',
              color: '#0b1120', border: 'none', cursor: 'pointer',
            }}
          >
            Open Config → My Profile
          </button>
        )}
      </div>
      </div>
      )}
    </section>
  )
}

export default SetupChecklist
