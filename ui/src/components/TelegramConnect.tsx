/**
 * TelegramConnect — One-click Telegram registration component.
 *
 * Shows a step-by-step guide:
 *   1. Open Telegram, message the bot /start
 *   2. Click "Connect" here
 *   3. Done — welcome message arrives
 *
 * Used in two places:
 *   - As a banner after login when telegram_setup_needed=true
 *   - Inside the Notifications section of ConfigPage
 */
import { useState } from 'react'
import { apiUrl } from '../config'

type ConnectResult = {
  connected: Record<string, { connected: boolean; chat_id: string }>
  errors: string[]
  message: string
}

type TelegramStatusData = {
  user_chat_id: string | null
  alerts: { bot_configured: boolean; user_connected: boolean }
  scanners: { bot_configured: boolean; user_connected: boolean }
  needs_setup: boolean
}

interface TelegramConnectProps {
  /** Session token for API calls */
  token: string
  /** Called after successful connection (parent can dismiss the banner) */
  onConnected?: () => void
  /** Show as compact banner (true) or full card (false) */
  compact?: boolean
}

export function TelegramConnect({ token, onConnected, compact = false }: TelegramConnectProps) {
  const [step, setStep] = useState<'idle' | 'instructions' | 'connecting' | 'done' | 'error'>('idle')
  const [result, setResult] = useState<ConnectResult | null>(null)
  const [error, setError] = useState('')
  const [status, setStatus] = useState<TelegramStatusData | null>(null)

  const checkStatus = async () => {
    try {
      const res = await fetch(apiUrl(`/api/auth/telegram-status?token=${encodeURIComponent(token)}`))
      if (res.ok) {
        const data = await res.json()
        setStatus(data?.data || data)
      }
    } catch { /* ignore */ }
  }

  const handleConnect = async () => {
    setStep('connecting')
    setError('')
    try {
      const res = await fetch(apiUrl('/api/auth/connect-telegram'), {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ token, bot: 'both' }),
      })
      const data = await res.json()
      if (!res.ok) {
        const detail = data?.detail || data?.message || `HTTP ${res.status}`
        setError(typeof detail === 'string' ? detail : JSON.stringify(detail))
        setStep('error')
        return
      }
      const payload = data?.data || data
      setResult(payload)
      setStep('done')
      onConnected?.()
    } catch (e: unknown) {
      setError((e as Error).message || 'Connection failed')
      setStep('error')
    }
  }

  const handleStartSetup = () => {
    setStep('instructions')
    checkStatus()
  }

  // ── Compact banner mode (top of dashboard) ─────────────────────────────
  if (compact && step === 'idle') {
    return (
      <div style={styles.banner}>
        <span style={styles.bannerIcon}>📱</span>
        <span style={styles.bannerText}>
          <strong>Telegram alerts not connected.</strong> Set up in 30 seconds to receive trade alerts on your phone.
        </span>
        <button style={styles.bannerBtn} onClick={handleStartSetup}>
          Connect Now
        </button>
      </div>
    )
  }

  // ── Done state ─────────────────────────────────────────────────────────
  if (step === 'done') {
    return (
      <div style={styles.card}>
        <div style={styles.header}>
          <span style={{ fontSize: 24 }}>🎉</span>
          <span style={styles.title}>Telegram Connected!</span>
        </div>
        <p style={styles.successText}>
          {result?.message || 'Check your Telegram — you should see a welcome message from each bot.'}
        </p>
        {result?.errors && result.errors.length > 0 && (
          <div style={styles.warningBox}>
            ⚠️ {result.errors.join('; ')}
          </div>
        )}
        <button style={styles.btnSecondary} onClick={() => { setStep('idle'); onConnected?.() }}>
          Done
        </button>
      </div>
    )
  }

  // ── Error state ────────────────────────────────────────────────────────
  if (step === 'error') {
    return (
      <div style={styles.card}>
        <div style={styles.header}>
          <span style={{ fontSize: 24 }}>⚠️</span>
          <span style={styles.title}>Connection Issue</span>
        </div>
        <p style={styles.errorText}>{error}</p>
        <div style={styles.helpBox}>
          <strong>Tips:</strong>
          <ul style={{ margin: '6px 0 0', paddingLeft: 18 }}>
            <li>Make sure you messaged the bot <code>/start</code> in the last 24 hours</li>
            <li>Check that you messaged the correct bot (not a different one)</li>
            <li>Try sending <code>/start</code> again, then click Retry</li>
          </ul>
        </div>
        <div style={styles.btnRow}>
          <button style={styles.btnPrimary} onClick={handleConnect}>Retry</button>
          <button style={styles.btnSecondary} onClick={() => setStep('instructions')}>Back</button>
        </div>
      </div>
    )
  }

  // ── Connecting state ───────────────────────────────────────────────────
  if (step === 'connecting') {
    return (
      <div style={styles.card}>
        <div style={styles.header}>
          <span style={{ fontSize: 24, animation: 'pulse 1.5s infinite' }}>🔍</span>
          <span style={styles.title}>Looking for your message...</span>
        </div>
        <p style={styles.desc}>Checking Telegram for your /start message. This takes a few seconds.</p>
      </div>
    )
  }

  // ── Instructions state ─────────────────────────────────────────────────
  if (step === 'instructions') {
    return (
      <div style={styles.card}>
        <div style={styles.header}>
          <span style={{ fontSize: 24 }}>📱</span>
          <span style={styles.title}>Connect Telegram Alerts</span>
        </div>

        <div style={styles.stepsContainer}>
          <div style={styles.step}>
            <span style={styles.stepNum}>1</span>
            <div>
              <strong>Open Telegram</strong> on your phone or desktop
            </div>
          </div>

          <div style={styles.step}>
            <span style={styles.stepNum}>2</span>
            <div>
              <strong>Search for the bot</strong> and tap <strong>Start</strong>
              <div style={styles.stepHint}>
                Search "@IntellectAlertBot" (trade alerts) and "@IntellectScanBot" (scanner signals)
              </div>
            </div>
          </div>

          <div style={styles.step}>
            <span style={styles.stepNum}>3</span>
            <div>
              <strong>Come back here</strong> and click the button below
            </div>
          </div>
        </div>

        <button style={styles.btnPrimary} onClick={handleConnect}>
          ✅ I've messaged the bot — Connect Now
        </button>

        {status && !status.needs_setup && (
          <div style={styles.alreadyConnected}>
            ✅ Already connected (chat ID: {status.user_chat_id})
          </div>
        )}

        <button style={styles.btnLink} onClick={() => setStep('idle')}>
          Cancel
        </button>
      </div>
    )
  }

  // ── Idle state (full card mode) ────────────────────────────────────────
  return (
    <div style={styles.card}>
      <div style={styles.header}>
        <span style={{ fontSize: 24 }}>📱</span>
        <span style={styles.title}>Telegram Alerts</span>
      </div>
      <p style={styles.desc}>
        Get real-time trade alerts, scanner signals, and system health notifications
        delivered directly to your Telegram.
      </p>
      <button style={styles.btnPrimary} onClick={handleStartSetup}>
        Set Up Telegram
      </button>
    </div>
  )
}

// ── Inline styles (matches project's CSS variable approach) ──────────────────

const styles: Record<string, React.CSSProperties> = {
  banner: {
    display: 'flex',
    alignItems: 'center',
    gap: 12,
    padding: '10px 16px',
    background: 'linear-gradient(135deg, rgba(210,177,95,0.12) 0%, rgba(210,177,95,0.06) 100%)',
    border: '1px solid rgba(210,177,95,0.25)',
    borderRadius: 10,
    marginBottom: 12,
  },
  bannerIcon: { fontSize: 20, flexShrink: 0 },
  bannerText: { flex: 1, fontSize: 12, color: '#e5edf7', lineHeight: '1.4' },
  bannerBtn: {
    padding: '6px 14px',
    background: 'linear-gradient(135deg, #c9a84c 0%, #b8953f 100%)',
    border: 'none',
    borderRadius: 6,
    color: '#0f172a',
    fontSize: 11,
    fontWeight: 700,
    cursor: 'pointer',
    whiteSpace: 'nowrap',
  },
  card: {
    background: 'linear-gradient(180deg, #111827 0%, #0b1220 100%)',
    border: '1px solid #1f2d3d',
    borderRadius: 14,
    padding: 20,
    maxWidth: 480,
  },
  header: {
    display: 'flex',
    alignItems: 'center',
    gap: 10,
    marginBottom: 14,
  },
  title: {
    fontSize: 16,
    fontWeight: 700,
    color: '#e5edf7',
  },
  desc: {
    fontSize: 13,
    color: '#8ea0b8',
    lineHeight: '1.5',
    margin: '0 0 16px',
  },
  stepsContainer: {
    display: 'flex',
    flexDirection: 'column',
    gap: 14,
    marginBottom: 20,
  },
  step: {
    display: 'flex',
    alignItems: 'flex-start',
    gap: 12,
    fontSize: 13,
    color: '#e5edf7',
    lineHeight: '1.4',
  },
  stepNum: {
    display: 'flex',
    alignItems: 'center',
    justifyContent: 'center',
    width: 24,
    height: 24,
    borderRadius: '50%',
    background: 'rgba(210,177,95,0.2)',
    border: '1px solid rgba(210,177,95,0.4)',
    color: '#d2b15f',
    fontSize: 12,
    fontWeight: 700,
    flexShrink: 0,
  },
  stepHint: {
    fontSize: 11,
    color: '#64748b',
    marginTop: 4,
  },
  btnPrimary: {
    padding: '10px 20px',
    background: 'linear-gradient(135deg, #c9a84c 0%, #b8953f 100%)',
    border: 'none',
    borderRadius: 8,
    color: '#0f172a',
    fontSize: 13,
    fontWeight: 700,
    cursor: 'pointer',
    width: '100%',
  },
  btnSecondary: {
    padding: '8px 16px',
    background: 'rgba(148,163,184,0.1)',
    border: '1px solid rgba(148,163,184,0.2)',
    borderRadius: 8,
    color: '#8ea0b8',
    fontSize: 12,
    fontWeight: 600,
    cursor: 'pointer',
  },
  btnLink: {
    display: 'block',
    marginTop: 12,
    padding: 0,
    background: 'none',
    border: 'none',
    color: '#64748b',
    fontSize: 11,
    cursor: 'pointer',
    textAlign: 'center' as const,
    width: '100%',
  },
  btnRow: {
    display: 'flex',
    gap: 10,
    marginTop: 14,
  },
  successText: {
    fontSize: 13,
    color: '#4ade80',
    lineHeight: '1.5',
    margin: '0 0 14px',
  },
  errorText: {
    fontSize: 13,
    color: '#f87171',
    lineHeight: '1.5',
    margin: '0 0 14px',
  },
  helpBox: {
    background: 'rgba(148,163,184,0.06)',
    border: '1px solid rgba(148,163,184,0.12)',
    borderRadius: 8,
    padding: 12,
    fontSize: 12,
    color: '#8ea0b8',
    marginBottom: 14,
  },
  warningBox: {
    background: 'rgba(251,191,36,0.08)',
    border: '1px solid rgba(251,191,36,0.2)',
    borderRadius: 8,
    padding: 10,
    fontSize: 12,
    color: '#fbbf24',
    marginBottom: 14,
  },
  alreadyConnected: {
    marginTop: 12,
    padding: '8px 12px',
    background: 'rgba(34,197,94,0.08)',
    border: '1px solid rgba(34,197,94,0.2)',
    borderRadius: 8,
    fontSize: 12,
    color: '#4ade80',
  },
}
