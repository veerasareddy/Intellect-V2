/**
 * System Mode Section - System Configuration
 * 
 * Configurable system settings including auto-restart schedule.
 */

import { useState } from 'react'
import type { ConfigSectionProps } from './types'
import { useConfigDomain, useSaveConfigDomain } from '../../../hooks/useConfig'
import { LegacySaveArea } from './shared'

export function SystemModeSection({ env, onConfigChanged, showToast, registerSave }: ConfigSectionProps) {
  const { data, isLoading, error } = useConfigDomain('system', env)
  const saveMutation = useSaveConfigDomain('system', env)

  const [drafts, setDrafts] = useState<Record<string, any>>({})
  const [newTime, setNewTime] = useState('09:32')

  const isDirty = Object.keys(drafts).length > 0

  const getValue = (key: string, fallback: any) => {
    if (key in drafts) return drafts[key]
    return data?.data?.values?.[key] ?? fallback
  }

  const updateDraft = (key: string, value: any) => {
    setDrafts(prev => ({ ...prev, [key]: value }))
  }

  const handleSave = async () => {
    if (!isDirty) return
    
    try {
      await saveMutation.mutateAsync(drafts)
      setDrafts({})
      showToast('ok', 'System configuration saved')
      onConfigChanged?.()
    } catch (err) {
      showToast('err', (err as Error).message || 'Failed to save system configuration')
    }
  }

  if (isLoading) {
    return <div className="scanner-loading">Loading system configuration...</div>
  }

  if (error) {
    return (
      <div className="config-error">
        Failed to load system configuration: {(error as Error).message}
      </div>
    )
  }

  const autoRestartEnabled = Boolean(getValue('auto_restart_enabled', true))
  const restartTimes = Array.isArray(getValue('auto_restart_times', ['09:32', '18:01']))
    ? (getValue('auto_restart_times', ['09:32', '18:01']) as unknown[]).map(time => String(time))
    : ['09:32', '18:01']

  const warmerEnabled     = Boolean(getValue('premarket_warmer_enabled', true))
  const warmerStartEt     = String(getValue('premarket_warmer_start_et', '09:28'))
  const warmerForceOpenEt = String(getValue('premarket_warmer_force_open_et', '09:33'))
  const warmerDeltaRaw    = getValue('premarket_warmer_delta_targets', [0.20, 0.25, 0.30, 0.35, 0.40, 0.45, 0.50])
  const warmerDeltas: number[] = Array.isArray(warmerDeltaRaw)
    ? warmerDeltaRaw.map(Number)
    : [0.20, 0.25, 0.30, 0.35, 0.40, 0.45, 0.50]

  const updateRestartTimes = (next: string[]) => {
    updateDraft('auto_restart_times', next.filter(Boolean))
  }

  const addRestartTime = () => {
    if (newTime && !restartTimes.includes(newTime)) {
      updateRestartTimes([...restartTimes, newTime].sort())
      setNewTime('09:32')
    }
  }

  const removeRestartTime = (time: string) => {
    updateRestartTimes(restartTimes.filter(t => t !== time))
  }

  return (
    <div className="system-mode-section">
      <div className="config-panel-card accent-blue">
        <div className="config-panel-header">
          <div>
            <div className="config-panel-title">⚙️ System Configuration</div>
            <div className="config-panel-subtitle">
              System-wide settings and automation
            </div>
          </div>
        </div>
        <div className="config-panel-body">
          
          {/* Auto-Restart Schedule */}
          <div className="config-section-group">
            <div className="config-section-group-title">Auto-Restart Schedule</div>
            <div className="config-section-group-subtitle">
              Configure scheduled system restart times
            </div>

            <div className="config-domain-row" style={{ marginTop: '1rem' }}>
              <div className="config-domain-copy">
                <div className="config-domain-title">Enable Auto-Restart</div>
                <div className="config-domain-help">
                  Automatically restart the system at configured times for maintenance and stability.
                </div>
              </div>
              <div className="config-domain-control">
                <label className="toggle">
                  <input
                    type="checkbox"
                    checked={autoRestartEnabled}
                    onChange={e => updateDraft('auto_restart_enabled', e.target.checked)}
                  />
                  <span className="slider" />
                </label>
              </div>
            </div>

            {autoRestartEnabled && (
              <>
                <div className="config-time-list" style={{ marginTop: '1rem' }}>
                  {restartTimes.map((time, idx) => (
                    <div key={idx} className="config-time-row">
                      <input
                        type="time"
                        step="1"
                        value={time}
                        onChange={e => {
                          const updated = [...restartTimes]
                          updated[idx] = e.target.value
                          updateRestartTimes(updated.sort())
                        }}
                        className="config-time-input"
                      />
                      <button
                        type="button"
                        className="config-mini-btn config-mini-btn-danger"
                        onClick={() => removeRestartTime(time)}
                      >
                        Remove
                      </button>
                    </div>
                  ))}
                </div>

                <div className="config-time-add-row" style={{ marginTop: '0.5rem' }}>
                  <input
                    type="time"
                    step="1"
                    value={newTime}
                    onChange={e => setNewTime(e.target.value)}
                    className="config-time-input"
                  />
                  <button
                    type="button"
                    className="config-mini-btn"
                    onClick={addRestartTime}
                  >
                    + Add Time
                  </button>
                </div>

                <div className="config-help-box" style={{ marginTop: '1rem' }}>
                  <strong>Restart times are in 24-hour format (HH:MM:SS).</strong> The system will automatically restart at these times for maintenance. Common times: 09:32:00 (after market open), 18:01:00 (after market close). Changes take effect immediately.
                </div>
              </>
            )}
          </div>

          {/* Pre-Market Greek Warm-Up */}
          <div className="config-section-group" style={{ marginTop: '1.5rem' }}>
            <div className="config-section-group-title">Pre-Market Greek Warm-Up</div>
            <div className="config-section-group-subtitle">
              Prevents morning signal drops at 9:30 open by warming the greek cache before RTH starts.
            </div>

            {/* Enable toggle */}
            <div className="config-domain-row" style={{ marginTop: '1rem' }}>
              <div className="config-domain-copy">
                <div className="config-domain-title">Enable Pre-Market Warmer</div>
                <div className="config-domain-help">
                  Warms greek subscriptions before 9:30 open. Prevents the 5/12 Curl and other morning signals from being silently dropped while greeks load.
                </div>
              </div>
              <div className="config-domain-control">
                <label className="toggle">
                  <input
                    type="checkbox"
                    checked={warmerEnabled}
                    onChange={e => updateDraft('premarket_warmer_enabled', e.target.checked)}
                  />
                  <span className="slider" />
                </label>
              </div>
            </div>

            {warmerEnabled && (
              <>
                {/* Warm start time */}
                <div className="config-domain-row" style={{ marginTop: '1rem' }}>
                  <div className="config-domain-copy">
                    <div className="config-domain-title">Warm-Up Start Time (ET)</div>
                    <div className="config-domain-help">
                      When to begin warming greeks. Default 09:28 — 2 minutes before RTH open.
                    </div>
                  </div>
                  <div className="config-domain-control">
                    <input
                      type="time"
                      value={warmerStartEt}
                      onChange={e => updateDraft('premarket_warmer_start_et', e.target.value)}
                      className="config-time-input"
                    />
                  </div>
                </div>

                {/* Force-open time */}
                <div className="config-domain-row" style={{ marginTop: '0.75rem' }}>
                  <div className="config-domain-copy">
                    <div className="config-domain-title">Force-Open Gate Time (ET)</div>
                    <div className="config-domain-help">
                      If greeks aren't ready by this time, force-open the trade gate anyway. Greeks will arrive within 30s. Default 09:33.
                    </div>
                  </div>
                  <div className="config-domain-control">
                    <input
                      type="time"
                      value={warmerForceOpenEt}
                      onChange={e => updateDraft('premarket_warmer_force_open_et', e.target.value)}
                      className="config-time-input"
                    />
                  </div>
                </div>

                {/* Delta targets */}
                <div className="config-domain-row" style={{ marginTop: '0.75rem', alignItems: 'flex-start' }}>
                  <div className="config-domain-copy">
                    <div className="config-domain-title">Delta Targets to Warm</div>
                    <div className="config-domain-help">
                      Which delta buckets to pre-warm. Should cover all strategy delta targets. Toggle each delta on/off.
                    </div>
                  </div>
                  <div className="config-domain-control" style={{ flexDirection: 'column', alignItems: 'flex-end', gap: '0.5rem' }}>
                    <div style={{ display: 'flex', flexWrap: 'wrap', gap: '0.4rem', justifyContent: 'flex-end' }}>
                      {[0.10, 0.15, 0.20, 0.25, 0.30, 0.35, 0.40, 0.45, 0.50].map(d => {
                        const active = warmerDeltas.includes(d)
                        return (
                          <button
                            key={d}
                            type="button"
                            onClick={() => {
                              const next = active
                                ? warmerDeltas.filter(x => x !== d)
                                : [...warmerDeltas, d].sort((a, b) => a - b)
                              updateDraft('premarket_warmer_delta_targets', next)
                            }}
                            style={{
                              padding: '3px 10px',
                              borderRadius: 6,
                              border: `1px solid ${active ? '#4ade8066' : '#334155'}`,
                              background: active ? '#4ade8018' : 'transparent',
                              color: active ? '#4ade80' : '#64748b',
                              fontSize: '0.75rem',
                              fontWeight: active ? 700 : 400,
                              cursor: 'pointer',
                              fontFamily: 'monospace',
                            }}
                          >
                            Δ{d.toFixed(2)}
                          </button>
                        )
                      })}
                    </div>
                    <div style={{ fontSize: '0.7rem', color: '#64748b' }}>
                      {warmerDeltas.length} delta{warmerDeltas.length !== 1 ? 's' : ''} selected
                    </div>
                  </div>
                </div>

                <div className="config-help-box" style={{ marginTop: '1rem' }}>
                  <strong>How it works:</strong> At {warmerStartEt} ET, the warmer waits for IBKR to complete greek subscriptions, then pre-subscribes all selected delta targets. If greeks aren't ready by {warmerForceOpenEt} ET, the trade gate is force-opened (greeks arrive within 30s). This prevents the 5/12 Curl and other morning strategies from silently failing at 9:30 open.
                </div>
              </>
            )}
          </div>

          <LegacySaveArea 
            isDirty={isDirty} 
            onSave={handleSave} 
            disabled={saveMutation.isPending} 
            pending={saveMutation.isPending} 
          />
        </div>
      </div>

      <style>{`
        .system-mode-section {
          padding: 0;
        }
        .config-section-group {
          padding: 1rem;
          background: var(--bg-secondary, #1e293b);
          border-radius: 8px;
        }
        .config-section-group-title {
          font-size: 1rem;
          font-weight: 600;
          color: var(--text-primary, #f1f5f9);
          margin-bottom: 0.25rem;
        }
        .config-section-group-subtitle {
          font-size: 0.875rem;
          color: var(--text-secondary, #94a3b8);
        }
        .config-time-list {
          display: flex;
          flex-direction: column;
          gap: 0.5rem;
        }
        .config-time-row {
          display: flex;
          align-items: center;
          gap: 0.5rem;
        }
        .config-time-input {
          padding: 0.5rem;
          background: var(--bg-tertiary, #0f172a);
          border: 1px solid var(--border-color, #334155);
          border-radius: 4px;
          color: var(--text-primary, #f1f5f9);
          font-size: 0.875rem;
          font-family: 'JetBrains Mono', monospace;
        }
        .config-time-add-row {
          display: flex;
          align-items: center;
          gap: 0.5rem;
        }
        .config-mini-btn {
          padding: 0.5rem 1rem;
          background: var(--accent-blue, #3b82f6);
          color: white;
          border: none;
          border-radius: 4px;
          font-size: 0.875rem;
          font-weight: 500;
          cursor: pointer;
          transition: background 0.2s;
        }
        .config-mini-btn:hover {
          background: var(--accent-blue-hover, #2563eb);
        }
        .config-mini-btn-danger {
          background: var(--accent-red, #ef4444);
        }
        .config-mini-btn-danger:hover {
          background: var(--accent-red-hover, #dc2626);
        }
      `}</style>
    </div>
  )
}
