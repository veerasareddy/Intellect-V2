/**
 * MyProfileSection — visible to ALL users (superuser + trader + viewer)
 *
 * Lets any logged-in user manage their own account:
 *   • View their username, role, last login
 *   • Update display name, phone, Telegram chat ID, email
 *   • Change their own password (requires current password)
 *
 * Cannot: see other users, change role, manage anyone else.
 */

import { useEffect, useState } from 'react'
import { apiUrl } from '../../../config'
import type { ConfigSectionProps } from './types'

// ── Session helpers ───────────────────────────────────────────────────────────
function getSession() {
  try {
    const token = localStorage.getItem('intellect_auth_token') ?? ''
    if (!token) return { username: '', role: '', token: '' }
    const p = JSON.parse(atob(token))
    return { username: p.sub ?? '', role: p.role ?? '', token }
  } catch { return { username: '', role: '', token: '' } }
}

// ── Design tokens (match Config page) ────────────────────────────────────────
const S = {
  bg:     '#0d1525',
  bgDeep: '#080f1a',
  border: '#1e293b',
  gold:   '#c9a84c',
  green:  '#4ade80',
  red:    '#f87171',
  amber:  '#f59e0b',
  blue:   '#7dd3fc',
  muted:  '#94a3b8',
  dim:    '#64748b',
  txt:    '#e2e8f0',
  font:   "'SF Mono','Fira Code','Consolas',monospace",
}

function roleColor(role: string) {
  if (role === 'superuser') return S.gold
  if (role === 'trader')    return S.green
  return S.muted
}

function formatDate(s: string | null) {
  if (!s) return 'Never'
  try { return new Date(s).toLocaleString('en-US', { month: 'short', day: 'numeric', year: 'numeric', hour: '2-digit', minute: '2-digit' }) }
  catch { return s }
}

function SH({ label, icon }: { label: string; icon?: string }) {
  return (
    <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 16 }}>
      {icon && <span>{icon}</span>}
      <span style={{ fontSize: 10, fontWeight: 800, color: S.gold, letterSpacing: '2px', textTransform: 'uppercase' as const }}>
        {label}
      </span>
      <div style={{ flex: 1, height: 1, background: `linear-gradient(90deg,${S.gold}44,transparent)` }} />
    </div>
  )
}

function Field({ label, value, onChange, type = 'text', placeholder, hint }: {
  label: string; value: string; onChange: (v: string) => void
  type?: string; placeholder?: string; hint?: string
}) {
  return (
    <div style={{ marginBottom: 14 }}>
      <label style={{
        display: 'block', fontSize: 9, fontWeight: 700,
        letterSpacing: '1.5px', color: S.dim,
        textTransform: 'uppercase' as const, marginBottom: 6,
      }}>
        {label}
      </label>
      <input type={type} value={value} onChange={e => onChange(e.target.value)}
        placeholder={placeholder}
        style={{
          width: '100%', padding: '9px 12px', borderRadius: 7, fontSize: 12,
          background: S.bgDeep, border: `1px solid ${S.border}`,
          color: S.txt, fontFamily: S.font, outline: 'none',
          boxSizing: 'border-box' as const,
        }}
      />
      {hint && <div style={{ fontSize: 9, color: S.dim, marginTop: 4 }}>{hint}</div>}
    </div>
  )
}

function Btn({ children, onClick, disabled, tone = 'gold', small }: {
  children: React.ReactNode; onClick?: () => void; disabled?: boolean
  tone?: 'gold' | 'neutral' | 'red'; small?: boolean
}) {
  const c = {
    gold:    { bg: 'rgba(201,168,76,0.12)', border: 'rgba(201,168,76,0.3)', color: S.gold },
    neutral: { bg: S.bgDeep,               border: S.border,               color: S.muted },
    red:     { bg: 'rgba(248,113,113,0.1)', border: 'rgba(248,113,113,0.3)',color: S.red  },
  }[tone]
  return (
    <button type="button" onClick={onClick} disabled={disabled} style={{
      padding: small ? '4px 10px' : '8px 16px',
      borderRadius: 7, fontSize: small ? 10 : 11, fontWeight: 700,
      cursor: disabled ? 'not-allowed' : 'pointer', fontFamily: S.font,
      background: c.bg, border: `1px solid ${c.border}`, color: c.color,
      opacity: disabled ? 0.4 : 1, transition: 'all 0.15s',
      whiteSpace: 'nowrap' as const,
    }}>{children}</button>
  )
}

// ── Main component ────────────────────────────────────────────────────────────
export function MyProfileSection({ showToast, onNavigateSection }: ConfigSectionProps) {
  const session = getSession()

  // Profile state
  const [profile, setProfile]       = useState<Record<string, any> | null>(null)
  const [loading, setLoading]       = useState(true)
  const [contactData, setContactData] = useState({
    display_name: '', phone: '', telegram_chat_id: '', email: '',
  })
  const [savingContact, setSavingContact] = useState(false)
  const [contactDirty, setContactDirty]   = useState(false)
  const [reEnrolling, setReEnrolling]     = useState(false)
  const [enrollResult, setEnrollResult]   = useState<{ ok: boolean; message: string } | null>(null)
  const [connecting, setConnecting]       = useState(false)

  // Password change state
  const [pwdData, setPwdData]       = useState({ current: '', next: '', confirm: '' })
  const [savingPwd, setSavingPwd]   = useState(false)

  // Load profile
  async function loadProfile() {
    setLoading(true)
    try {
      const r = await fetch(apiUrl(`/api/auth/profile?token=${encodeURIComponent(session.token)}`))
      const d = await r.json()
      if (!r.ok) throw new Error(d.detail || 'Failed to load profile')
      const p = d.data ?? d
      setProfile(p)
      setContactData({
        display_name:     p.display_name || '',
        phone:            p.phone || '',
        telegram_chat_id: p.telegram_chat_id || '',
        email:            p.email || '',
      })
    } catch (e) { showToast('err', (e as Error).message) }
    finally { setLoading(false) }
  }

  useEffect(() => { if (session.token) loadProfile() }, [])

  function updateContact(field: string, value: string) {
    setContactData(p => ({ ...p, [field]: value }))
    setContactDirty(true)
  }

  async function saveContact() {
    setSavingContact(true)
    try {
      const r = await fetch(apiUrl('/api/auth/profile'), {
        method: 'PUT', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ ...contactData, token: session.token }),
      })
      const d = await r.json()
      if (!r.ok) throw new Error(d.detail || 'Save failed')
      showToast('ok', 'Profile updated')
      setContactDirty(false)
      setEnrollResult(null)
      loadProfile()
    } catch (e) { showToast('err', (e as Error).message) }
    finally { setSavingContact(false) }
  }

  async function reEnrollTelegram() {
    setReEnrolling(true)
    setEnrollResult(null)
    try {
      const r = await fetch(apiUrl(`/api/auth/re-enroll-telegram?token=${encodeURIComponent(session.token)}`), {
        method: 'POST',
      })
      const d = await r.json()
      if (!r.ok) throw new Error(d.detail || 'Re-enrollment failed')
      const data = d.data ?? d
      setEnrollResult({ ok: true, message: data.message || 'Re-enrolled successfully. Check your Telegram.' })
    } catch (e) {
      setEnrollResult({ ok: false, message: (e as Error).message })
    }
    finally { setReEnrolling(false) }
  }

  async function connectTelegram() {
    setConnecting(true)
    setEnrollResult(null)
    try {
      const r = await fetch(apiUrl('/api/auth/connect-telegram'), {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ token: session.token, bot: 'both' }),
      })
      const d = await r.json()
      if (!r.ok) {
        const detail = d?.detail || d?.message || 'Connection failed'
        throw new Error(typeof detail === 'string' ? detail : JSON.stringify(detail))
      }
      const data = d.data ?? d
      setEnrollResult({ ok: true, message: data.message || '✅ Telegram connected! Check your Telegram for welcome messages.' })
      // Clear the setup banner
      try { localStorage.removeItem('intellect_telegram_setup_needed') } catch { /* ignore */ }
      // Reload profile to show the new chat_id
      loadProfile()
    } catch (e) {
      setEnrollResult({ ok: false, message: (e as Error).message })
    }
    finally { setConnecting(false) }
  }

  async function changePassword() {
    if (!pwdData.current) { showToast('err', 'Enter your current password'); return }
    if (!pwdData.next)    { showToast('err', 'Enter a new password'); return }
    if (pwdData.next !== pwdData.confirm) { showToast('err', 'New passwords do not match'); return }
    if (pwdData.next.length < 8) { showToast('err', 'Password must be at least 8 characters'); return }
    setSavingPwd(true)
    try {
      const r = await fetch(apiUrl('/api/auth/change-password'), {
        method: 'POST', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          current_password: pwdData.current,
          new_password: pwdData.next,
          token: session.token,
        }),
      })
      const d = await r.json()
      if (!r.ok) throw new Error(d.detail || 'Password change failed')
      showToast('ok', 'Password changed — use your new password next time you log in')
      setPwdData({ current: '', next: '', confirm: '' })
    } catch (e) { showToast('err', (e as Error).message) }
    finally { setSavingPwd(false) }
  }

  if (!session.token) {
    return <div style={{ padding: 24, color: S.dim, fontSize: 13 }}>Not logged in.</div>
  }

  if (loading) {
    return <div style={{ padding: 24, color: S.dim, fontSize: 12 }}>Loading profile...</div>
  }

  return (
    <div style={{ fontFamily: S.font, color: S.txt, maxWidth: 700 }}>

      {/* ── Identity card ─────────────────────────────────────── */}
      <SH label="My Account" icon="👤" />
      <div style={{
        background: S.bgDeep, border: `1px solid ${S.border}`, borderRadius: 12,
        padding: '18px 20px', marginBottom: 28,
        display: 'flex', alignItems: 'center', gap: 18,
      }}>
        {/* Avatar */}
        <div style={{
          width: 48, height: 48, borderRadius: '50%', flexShrink: 0,
          background: 'rgba(201,168,76,0.12)',
          border: '1px solid rgba(201,168,76,0.3)',
          display: 'flex', alignItems: 'center', justifyContent: 'center',
          fontSize: 20, fontWeight: 900, color: S.gold,
        }}>
          {session.username[0]?.toUpperCase()}
        </div>

        <div style={{ flex: 1 }}>
          <div style={{ fontSize: 16, fontWeight: 800, color: S.txt, marginBottom: 2 }}>
            {contactData.display_name || session.username}
          </div>
          <div style={{ fontSize: 10, color: S.dim, fontFamily: S.font }}>
            @{session.username}
          </div>
        </div>

        <div style={{ display: 'flex', flexDirection: 'column', gap: 4, alignItems: 'flex-end' }}>
          <span style={{
            fontSize: 9, fontWeight: 800, letterSpacing: '2px',
            color: roleColor(session.role),
            padding: '3px 8px', borderRadius: 4,
            background: session.role === 'superuser' ? 'rgba(201,168,76,0.1)' : 'rgba(74,222,128,0.08)',
            border: `1px solid ${session.role === 'superuser' ? 'rgba(201,168,76,0.25)' : 'rgba(74,222,128,0.2)'}`,
          }}>
            {session.role.toUpperCase()}
          </span>
          {profile?.last_login && (
            <span style={{ fontSize: 9, color: S.dim }}>
              Last login: {formatDate(profile.last_login)}
            </span>
          )}
        </div>
      </div>

      {/* ── Contact details ───────────────────────────────────── */}
      <SH label="Contact & Alerts" icon="📡" />
      <div style={{
        background: S.bgDeep, border: `1px solid ${S.border}`, borderRadius: 12,
        padding: '18px 20px', marginBottom: 28,
      }}>
        <div style={{ fontSize: 11, color: S.dim, marginBottom: 16, lineHeight: 1.6 }}>
          Telegram and email alerts from the trading engine will be sent to the contacts below.
          Keep your Telegram Chat ID up to date for real-time trade notifications.
        </div>

        <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 12 }}>
          <Field
            label="Display Name"
            value={contactData.display_name}
            onChange={v => updateContact('display_name', v)}
            placeholder="Your full name (shown in the app)"
          />
          <Field
            label="Phone"
            value={contactData.phone}
            onChange={v => updateContact('phone', v)}
            placeholder="+1 555 000 0000"
          />
        </div>
        <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 12 }}>
          <div>
            <Field
              label="Telegram Chat ID"
              value={contactData.telegram_chat_id}
              onChange={v => updateContact('telegram_chat_id', v)}
              placeholder="e.g. 123456789"
              hint={contactData.telegram_chat_id ? 'Connected ✓' : 'Click "Connect Telegram" below — no manual entry needed'}
            />
          </div>
          <Field
            label="Email"
            value={contactData.email}
            onChange={v => updateContact('email', v)}
            placeholder="your@email.com"
            hint="For trade confirmation and alert emails"
          />
        </div>

        {/* ── Connect Telegram (one-click auto-discovery) ─── */}
        {!contactData.telegram_chat_id && (
          <div style={{
            marginBottom: 16, padding: '14px 16px', borderRadius: 10,
            background: 'linear-gradient(135deg, rgba(210,177,95,0.08) 0%, rgba(210,177,95,0.03) 100%)',
            border: '1px solid rgba(210,177,95,0.2)',
          }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 10, marginBottom: 8 }}>
              <span style={{ fontSize: 18 }}>📱</span>
              <span style={{ fontSize: 12, fontWeight: 700, color: S.gold }}>One-Click Telegram Setup</span>
            </div>
            <div style={{ fontSize: 11, color: S.muted, lineHeight: 1.6, marginBottom: 12 }}>
              <strong style={{ color: S.txt }}>Step 1:</strong> Open Telegram → search <strong>@IntellectAlertBot</strong> → tap <strong>Start</strong><br/>
              <strong style={{ color: S.txt }}>Step 2:</strong> Also search <strong>@IntellectScanBot</strong> → tap <strong>Start</strong><br/>
              <strong style={{ color: S.txt }}>Step 3:</strong> Come back here and click the button below
            </div>
            <Btn tone="gold" onClick={connectTelegram} disabled={connecting}>
              {connecting ? '🔍 Searching for your message...' : '✅ I\'ve messaged the bots — Connect Now'}
            </Btn>
          </div>
        )}

        <div style={{ marginTop: 4, display: 'flex', gap: 12, alignItems: 'center', flexWrap: 'wrap' }}>
          <Btn
            tone="gold"
            onClick={saveContact}
            disabled={savingContact || !contactDirty}
          >
            {savingContact ? 'Saving...' : contactDirty ? '✓ Save Contact Info' : 'No changes'}
          </Btn>
          {contactData.telegram_chat_id && !contactDirty && (
            <Btn
              tone="neutral"
              onClick={reEnrollTelegram}
              disabled={reEnrolling}
            >
              {reEnrolling ? 'Re-enrolling...' : '🔄 Re-enroll Telegram'}
            </Btn>
          )}
          {contactData.telegram_chat_id && !contactDirty && (
            <Btn
              tone="neutral"
              onClick={connectTelegram}
              disabled={connecting}
              small
            >
              {connecting ? 'Connecting...' : '🔗 Reconnect'}
            </Btn>
          )}
        </div>
        {enrollResult && (
          <div style={{
            marginTop: 10, fontSize: 11, padding: '8px 12px', borderRadius: 8,
            background: enrollResult.ok
              ? 'rgba(74,222,128,0.06)'
              : enrollResult.message?.includes('bot token not configured')
                ? 'rgba(148,163,184,0.06)'
                : 'rgba(239,68,68,0.06)',
            border: `1px solid ${
              enrollResult.ok
                ? 'rgba(74,222,128,0.2)'
                : enrollResult.message?.includes('bot token not configured')
                  ? 'rgba(148,163,184,0.15)'
                  : 'rgba(239,68,68,0.2)'
            }`,
            color: enrollResult.ok
              ? '#4ade80'
              : enrollResult.message?.includes('bot token not configured')
                ? '#94a3b8'
                : '#ef4444',
            lineHeight: 1.5,
          }}>
            {enrollResult.message?.includes('bot token not configured')
              ? 'Telegram bots are not configured on this server. Ask your administrator to set up the bot tokens.'
              : enrollResult.message}
          </div>
        )}
      </div>

      {/* ── Change password ───────────────────────────────────── */}
      <SH label="Change Password" icon="🔑" />
      <div style={{
        background: S.bgDeep, border: `1px solid ${S.border}`, borderRadius: 12,
        padding: '18px 20px',
      }}>
        <div style={{ fontSize: 11, color: S.dim, marginBottom: 16, lineHeight: 1.6 }}>
          Choose a strong password (min 8 characters). You'll need your current password to confirm.
        </div>

        <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr 1fr', gap: 12 }}>
          <Field
            label="Current Password"
            value={pwdData.current}
            onChange={v => setPwdData(p => ({ ...p, current: v }))}
            type="password"
            placeholder="current password"
          />
          <Field
            label="New Password"
            value={pwdData.next}
            onChange={v => setPwdData(p => ({ ...p, next: v }))}
            type="password"
            placeholder="min 8 characters"
          />
          <Field
            label="Confirm New Password"
            value={pwdData.confirm}
            onChange={v => setPwdData(p => ({ ...p, confirm: v }))}
            type="password"
            placeholder="repeat new password"
          />
        </div>

        {/* Inline validation */}
        {pwdData.next && pwdData.confirm && pwdData.next !== pwdData.confirm && (
          <div style={{ fontSize: 10, color: S.red, marginBottom: 8 }}>
            ⚠ Passwords do not match
          </div>
        )}
        {pwdData.next && pwdData.next.length > 0 && pwdData.next.length < 8 && (
          <div style={{ fontSize: 10, color: S.amber, marginBottom: 8 }}>
            ⚠ Password must be at least 8 characters
          </div>
        )}

        <div style={{ marginTop: 4 }}>
          <Btn
            tone="gold"
            onClick={changePassword}
            disabled={
              savingPwd ||
              !pwdData.current ||
              !pwdData.next ||
              pwdData.next !== pwdData.confirm ||
              pwdData.next.length < 8
            }
          >
            {savingPwd ? 'Changing...' : '🔑 Change Password'}
          </Btn>
        </div>
      </div>

      {/* Broker accounts live on the Brokers page — one place to connect them. */}
      <div data-testid="profile-brokers-link" style={{
        marginTop: 20, padding: '16px 18px', borderRadius: 12, background: S.bg,
        border: `1px solid ${S.border}`, display: 'flex', alignItems: 'center', gap: 14,
      }}>
        <div style={{ flex: 1 }}>
          <div style={{ fontSize: 14, fontWeight: 700, color: S.txt }}>Broker accounts</div>
          <div style={{ fontSize: 12, color: S.muted, marginTop: 3 }}>
            Connect Interactive Brokers, Tastytrade, Tradier and Schwab, and see each account's status and balance.
          </div>
        </div>
        <Btn onClick={() => onNavigateSection?.('broker_connections')}>Open Brokers →</Btn>
      </div>

    </div>
  )
}
