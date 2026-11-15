/**
 * UserManagementSection — Superuser-only panel in Config
 *
 * Features:
 *   • List all users with status, role, last login
 *   • Create new user
 *   • Reset password for any user
 *   • Enable / disable users
 *   • Change own password
 *   • Delete users (cannot delete self)
 */

import { useEffect, useState } from 'react'
import { apiUrl } from '../../../config'
import type { ConfigSectionProps } from './types'

// ── Decode session token to get caller info ───────────────────────────────────
function getSession(): { username: string; role: string; token: string } {
  try {
    const token = localStorage.getItem('intellect_auth_token') ?? ''
    if (!token) return { username: '', role: '', token: '' }
    const p = JSON.parse(atob(token))
    return { username: p.sub ?? '', role: p.role ?? '', token }
  } catch { return { username: '', role: '', token: '' } }
}

// ── Types ─────────────────────────────────────────────────────────────────────
interface User {
  id: number
  username: string
  display_name: string
  role: string
  is_active: boolean
  force_password_change: boolean
  created_at: string
  updated_at: string
  last_login: string | null
}

// ── Design tokens (match Config page exactly) ─────────────────────────────────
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
  if (!s) return '—'
  try {
    return new Date(s).toLocaleString('en-US', {
      month: 'short', day: 'numeric', year: 'numeric',
      hour: '2-digit', minute: '2-digit',
    })
  } catch { return s }
}

// ── Sub-components ────────────────────────────────────────────────────────────
function SH({ label }: { label: string }) {
  return (
    <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 16 }}>
      <span style={{ fontSize: 10, fontWeight: 800, color: S.gold, letterSpacing: '2px', textTransform: 'uppercase' }}>
        {label}
      </span>
      <div style={{ flex: 1, height: 1, background: `linear-gradient(90deg,${S.gold}44,transparent)` }} />
    </div>
  )
}

function Btn({ children, onClick, disabled, tone = 'neutral', small }: {
  children: React.ReactNode; onClick?: () => void; disabled?: boolean
  tone?: 'gold' | 'green' | 'red' | 'neutral'; small?: boolean
}) {
  const c = {
    gold:    { bg: 'rgba(201,168,76,0.12)',  border: 'rgba(201,168,76,0.3)',  color: S.gold  },
    green:   { bg: 'rgba(74,222,128,0.1)',   border: 'rgba(74,222,128,0.3)', color: S.green },
    red:     { bg: 'rgba(248,113,113,0.1)',  border: 'rgba(248,113,113,0.3)',color: S.red   },
    neutral: { bg: S.bgDeep,                 border: S.border,               color: S.muted },
  }[tone]
  return (
    <button type="button" onClick={onClick} disabled={disabled} style={{
      padding: small ? '4px 10px' : '8px 16px',
      borderRadius: 7, fontSize: small ? 10 : 11, fontWeight: 700,
      cursor: disabled ? 'not-allowed' : 'pointer',
      fontFamily: S.font, background: c.bg, border: `1px solid ${c.border}`,
      color: c.color, opacity: disabled ? 0.4 : 1, transition: 'all 0.15s',
      whiteSpace: 'nowrap' as const,
    }}>{children}</button>
  )
}

function Field({ label, value, onChange, type = 'text', placeholder }: {
  label: string; value: string; onChange: (v: string) => void
  type?: string; placeholder?: string
}) {
  return (
    <div style={{ marginBottom: 14 }}>
      <label style={{ display: 'block', fontSize: 9, fontWeight: 700, letterSpacing: '1.5px', color: S.dim, textTransform: 'uppercase' as const, marginBottom: 6 }}>
        {label}
      </label>
      <input type={type} value={value} onChange={e => onChange(e.target.value)} placeholder={placeholder}
        style={{
          width: '100%', padding: '9px 12px', borderRadius: 7, fontSize: 12,
          background: S.bgDeep, border: `1px solid ${S.border}`, color: S.txt,
          fontFamily: S.font, outline: 'none', boxSizing: 'border-box' as const,
        }}
      />
    </div>
  )
}

// ── Main section ──────────────────────────────────────────────────────────────
export function UserManagementSection({ showToast }: ConfigSectionProps) {
  const session = getSession()
  const [users, setUsers]           = useState<User[]>([])
  const [loading, setLoading]       = useState(false)
  const [error, setError]           = useState('')

  // Create form
  const [showCreate, setShowCreate] = useState(false)
  const [newUser, setNewUser]       = useState({
    username: '', display_name: '', role: 'trader', password: '',
    phone: '', telegram_chat_id: '', email: '', force_change: true,
  })
  const [creating, setCreating]     = useState(false)

  // Edit profile modal (contact details + optional password)
  const [editFor, setEditFor]       = useState<User | null>(null)
  const [editData, setEditData]     = useState({
    display_name: '', phone: '', telegram_chat_id: '', email: '',
    new_password: '', confirm_password: '', force_change: false,
    role: '' as string,
  })
  const [saving, setSaving]         = useState(false)
  const [testingAlert, setTestingAlert] = useState<string | null>(null)

  // Change own password
  const [showChangePwd, setShowChangePwd] = useState(false)
  const [changePwd, setChangePwd]   = useState({ current: '', next: '', confirm: '' })
  const [changingPwd, setChangingPwd] = useState(false)

  async function loadUsers() {
    setLoading(true); setError('')
    try {
      const r = await fetch(apiUrl(`/api/auth/users?token=${encodeURIComponent(session.token)}`))
      const d = await r.json()
      if (!r.ok) throw new Error(d.detail || 'Failed to load users')
      setUsers(d.data?.users ?? [])
    } catch (e) { setError((e as Error).message) }
    finally { setLoading(false) }
  }

  useEffect(() => { loadUsers() }, [])

  async function createUser() {
    if (!newUser.username.trim() || !newUser.password) return
    setCreating(true)
    try {
      const r = await fetch(apiUrl('/api/auth/users'), {
        method: 'POST', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ ...newUser, token: session.token }),
      })
      const d = await r.json()
      if (!r.ok) throw new Error(d.detail || 'Create failed')
      showToast('ok', `User '${newUser.username}' created`)
      setShowCreate(false)
      setNewUser({ username: '', display_name: '', role: 'trader', password: '', phone: '', telegram_chat_id: '', email: '', force_change: true })
      loadUsers()
    } catch (e) { showToast('err', (e as Error).message) }
    finally { setCreating(false) }
  }

  async function toggleActive(u: User) {
    try {
      const r = await fetch(apiUrl(`/api/auth/users/${u.id}`), {
        method: 'PUT', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ is_active: !u.is_active, token: session.token }),
      })
      const d = await r.json()
      if (!r.ok) throw new Error(d.detail || 'Update failed')
      showToast('ok', `${u.username} ${!u.is_active ? 'enabled' : 'disabled'}`)
      loadUsers()
    } catch (e) { showToast('err', (e as Error).message) }
  }

  async function deleteUser(u: User) {
    if (!window.confirm(`Delete user '${u.username}'? This cannot be undone.`)) return
    try {
      const r = await fetch(apiUrl(`/api/auth/users/${u.id}?token=${encodeURIComponent(session.token)}`), { method: 'DELETE' })
      const d = await r.json()
      if (!r.ok) throw new Error(d.detail || 'Delete failed')
      showToast('ok', `User '${u.username}' deleted`)
      loadUsers()
    } catch (e) { showToast('err', (e as Error).message) }
  }

  function openEdit(u: User) {
    setEditFor(u)
    setEditData({
      display_name:     u.display_name || '',
      phone:            (u as any).phone || '',
      telegram_chat_id: (u as any).telegram_chat_id || '',
      email:            (u as any).email || '',
      new_password:     '',
      confirm_password: '',
      force_change:     false,
      role:             u.role || 'trader',
    })
  }

  async function saveEdit() {
    if (!editFor) return
    if (editData.new_password && editData.new_password !== editData.confirm_password) {
      showToast('err', 'Passwords do not match'); return
    }
    if (editData.new_password && editData.new_password.length < 6) {
      showToast('err', 'Password must be at least 6 characters'); return
    }
    setSaving(true)
    try {
      const payload: Record<string, unknown> = {
        display_name:     editData.display_name,
        phone:            editData.phone,
        telegram_chat_id: editData.telegram_chat_id,
        email:            editData.email,
        force_change:     editData.force_change,
        role:             editData.role,
        token:            session.token,
      }
      if (editData.new_password) {
        payload.password = editData.new_password
      }
      const r = await fetch(apiUrl(`/api/auth/users/${editFor.id}`), {
        method: 'PUT', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(payload),
      })
      const d = await r.json()
      if (!r.ok) throw new Error(d.detail || 'Save failed')
      showToast('ok', `${editFor.username} updated${editData.new_password ? ' (password changed)' : ''}`)
      setEditFor(null); loadUsers()
    } catch (e) { showToast('err', (e as Error).message) }
    finally { setSaving(false) }
  }

  async function sendTestAlert(u: User, channel: 'telegram' | 'email') {
    setTestingAlert(`${u.id}-${channel}`)
    try {
      const r = await fetch(apiUrl(`/api/auth/users/${u.id}/test-alert`), {
        method: 'POST', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ token: session.token, channel }),
      })
      const d = await r.json()
      if (!r.ok) throw new Error(d.detail || 'Test failed')
      showToast('ok', `Test ${channel} sent to ${u.username}`)
    } catch (e) { showToast('err', (e as Error).message) }
    finally { setTestingAlert(null) }
  }

  async function changeOwnPassword() {
    if (!changePwd.current || !changePwd.next) return
    if (changePwd.next !== changePwd.confirm) { showToast('err', 'New passwords do not match'); return }
    if (changePwd.next.length < 8) { showToast('err', 'Password must be at least 8 characters'); return }
    setChangingPwd(true)
    try {
      const r = await fetch(apiUrl('/api/auth/change-password'), {
        method: 'POST', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ current_password: changePwd.current, new_password: changePwd.next, token: session.token }),
      })
      const d = await r.json()
      if (!r.ok) throw new Error(d.detail || 'Password change failed')
      showToast('ok', 'Password changed successfully')
      setShowChangePwd(false); setChangePwd({ current: '', next: '', confirm: '' })
    } catch (e) { showToast('err', (e as Error).message) }
    finally { setChangingPwd(false) }
  }

  if (session.role !== 'superuser') {
    return (
      <div style={{ padding: 24, color: S.dim, fontSize: 13 }}>
        <span style={{ color: S.red }}>⚠</span> Access denied — superuser only.
      </div>
    )
  }

  return (
    <div style={{ fontFamily: S.font, color: S.txt, maxWidth: 860 }}>

      {/* ── Your account ────────────────────────────────────────── */}
      <SH label="Your Account" />
      <div style={{
        background: S.bgDeep, border: `1px solid ${S.border}`, borderRadius: 10,
        padding: '14px 18px', marginBottom: 24,
        display: 'flex', alignItems: 'center', justifyContent: 'space-between', flexWrap: 'wrap', gap: 12,
      }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 14 }}>
          <div style={{
            width: 38, height: 38, borderRadius: '50%',
            background: 'rgba(201,168,76,0.15)', border: `1px solid rgba(201,168,76,0.3)`,
            display: 'flex', alignItems: 'center', justifyContent: 'center',
            fontSize: 16, color: S.gold, fontWeight: 800,
          }}>
            {session.username[0]?.toUpperCase()}
          </div>
          <div>
            <div style={{ fontWeight: 700, fontSize: 13, color: S.txt }}>{session.username}</div>
            <div style={{ fontSize: 10, color: S.gold, fontWeight: 700, letterSpacing: '1px', marginTop: 2 }}>SUPERUSER</div>
          </div>
        </div>
        <Btn tone="neutral" onClick={() => setShowChangePwd(s => !s)}>
          {showChangePwd ? '↑ Cancel' : '🔑 Change My Password'}
        </Btn>
      </div>

      {/* Change own password form */}
      {showChangePwd && (
        <div style={{ background: S.bgDeep, border: `1px solid ${S.border}`, borderRadius: 10, padding: '18px 20px', marginBottom: 24 }}>
          <div style={{ fontSize: 11, fontWeight: 700, color: S.gold, marginBottom: 14 }}>Change Password</div>
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr 1fr', gap: 12, marginBottom: 14 }}>
            <Field label="Current Password" value={changePwd.current} onChange={v => setChangePwd(p => ({...p, current: v}))} type="password" placeholder="current password" />
            <Field label="New Password" value={changePwd.next} onChange={v => setChangePwd(p => ({...p, next: v}))} type="password" placeholder="min 8 characters" />
            <Field label="Confirm New" value={changePwd.confirm} onChange={v => setChangePwd(p => ({...p, confirm: v}))} type="password" placeholder="repeat new password" />
          </div>
          <Btn tone="gold" onClick={changeOwnPassword} disabled={changingPwd || !changePwd.current || !changePwd.next}>
            {changingPwd ? 'Saving...' : 'Save New Password'}
          </Btn>
        </div>
      )}

      {/* ── Users table ─────────────────────────────────────────── */}
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 14 }}>
        <div style={{ fontSize: 10, fontWeight: 800, color: S.gold, letterSpacing: '2px', textTransform: 'uppercase' }}>
          All Users <span style={{ color: S.dim, fontWeight: 400 }}>({users.length})</span>
        </div>
        <div style={{ display: 'flex', gap: 8 }}>
          <Btn tone="neutral" small onClick={loadUsers} disabled={loading}>↻ Refresh</Btn>
          <Btn tone="green" onClick={() => setShowCreate(s => !s)}>
            {showCreate ? '✕ Cancel' : '+ Add User'}
          </Btn>
        </div>
      </div>

      {error && (
        <div style={{ padding: '10px 14px', borderRadius: 8, background: 'rgba(248,113,113,0.08)', border: '1px solid rgba(248,113,113,0.25)', color: S.red, fontSize: 12, marginBottom: 16 }}>
          {error}
        </div>
      )}

      {/* Create user form */}
      {showCreate && (
        <div style={{ background: S.bgDeep, border: `1px solid rgba(74,222,128,0.25)`, borderRadius: 10, padding: '18px 20px', marginBottom: 16 }}>
          <div style={{ fontSize: 11, fontWeight: 700, color: S.green, marginBottom: 14 }}>New User</div>
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr 1fr', gap: 12 }}>
            <Field label="Username" value={newUser.username} onChange={v => setNewUser(p => ({...p, username: v}))} placeholder="e.g. john_doe" />
            <Field label="Display Name" value={newUser.display_name} onChange={v => setNewUser(p => ({...p, display_name: v}))} placeholder="e.g. John Doe" />
            <div style={{ marginBottom: 14 }}>
              <label style={{ display: 'block', fontSize: 9, fontWeight: 700, letterSpacing: '1.5px', color: S.dim, textTransform: 'uppercase' as const, marginBottom: 6 }}>Role</label>
              <select value={newUser.role} onChange={e => setNewUser(p => ({...p, role: e.target.value}))}
                style={{ width: '100%', padding: '9px 12px', borderRadius: 7, fontSize: 12, background: S.bgDeep, border: `1px solid ${S.border}`, color: S.txt, fontFamily: S.font }}>
                <option value="trader">Trader</option>
                <option value="viewer">Viewer (read-only)</option>
                <option value="superuser">Superuser</option>
              </select>
            </div>
          </div>
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr 1fr', gap: 12 }}>
            <Field label="Phone" value={newUser.phone} onChange={v => setNewUser(p => ({...p, phone: v}))} placeholder="+1 555 000 0000" />
            <Field label="Telegram Chat ID" value={newUser.telegram_chat_id} onChange={v => setNewUser(p => ({...p, telegram_chat_id: v}))} placeholder="e.g. 123456789" />
            <Field label="Email" value={newUser.email} onChange={v => setNewUser(p => ({...p, email: v}))} placeholder="trader@example.com" />
          </div>
          <div style={{ fontSize: 10, color: S.dim, marginBottom: 12, padding: '8px 10px', background: '#060d18', borderRadius: 6, border: `1px solid #0c1a28` }}>
            💡 <b style={{ color: S.muted }}>Telegram Chat ID:</b> User messages <code style={{ color: S.gold }}>@your_bot</code> with <code style={{ color: S.gold }}>/start</code> — the bot replies with their chat ID.
          </div>
          <div style={{ display: 'grid', gridTemplateColumns: '1fr auto', gap: 12, alignItems: 'flex-end' }}>
            <Field label="Temporary Password" value={newUser.password} onChange={v => setNewUser(p => ({...p, password: v}))} type="password" placeholder="min 6 characters" />
            <div style={{ marginBottom: 14 }}>
              <label style={{ display: 'flex', alignItems: 'center', gap: 7, cursor: 'pointer', fontSize: 11, color: S.muted }}>
                <input type="checkbox" checked={newUser.force_change} onChange={e => setNewUser(p => ({...p, force_change: e.target.checked}))}
                  style={{ accentColor: S.gold, width: 14, height: 14 }} />
                Force password change on first login
              </label>
            </div>
          </div>
          <Btn tone="green" onClick={createUser} disabled={creating || !newUser.username.trim() || !newUser.password}>
            {creating ? 'Creating...' : '✓ Create User'}
          </Btn>
        </div>
      )}

      {/* Users table */}
      {loading ? (
        <div style={{ color: S.dim, fontSize: 12, padding: '16px 0' }}>Loading users...</div>
      ) : (
        <div style={{ background: S.bgDeep, border: `1px solid ${S.border}`, borderRadius: 10, overflow: 'hidden' }}>
          {/* Header */}
          <div style={{
            display: 'grid', gridTemplateColumns: '160px 80px 80px 1fr 180px',
            padding: '8px 16px', background: 'rgba(0,0,0,0.2)',
            borderBottom: `1px solid ${S.border}`,
            fontSize: 9, fontWeight: 700, color: S.dim, letterSpacing: '1.5px', textTransform: 'uppercase' as const,
          }}>
            <span>User</span>
            <span>Role</span>
            <span>Status</span>
            <span>Contact</span>
            <span style={{ textAlign: 'right' }}>Actions</span>
          </div>

          {users.length === 0 && (
            <div style={{ padding: '20px 16px', color: S.dim, fontSize: 12 }}>No users found.</div>
          )}

          {users.map((u, i) => {
            const isSelf = u.username === session.username
            const tgId   = (u as any).telegram_chat_id || ''
            const email  = (u as any).email || ''
            const phone  = (u as any).phone || ''
            return (
              <div key={u.id} style={{
                display: 'grid', gridTemplateColumns: '160px 80px 80px 1fr 180px',
                padding: '12px 16px', alignItems: 'center',
                borderBottom: i < users.length - 1 ? `1px solid #0c1a28` : 'none',
                background: isSelf ? 'rgba(201,168,76,0.03)' : 'transparent',
              }}>
                {/* User info */}
                <div>
                  <div style={{ fontSize: 12, fontWeight: 700, color: S.txt, display: 'flex', alignItems: 'center', gap: 5, flexWrap: 'wrap' }}>
                    {u.username}
                    {isSelf && <span style={{ fontSize: 8, color: S.gold, fontWeight: 700, padding: '1px 5px', background: 'rgba(201,168,76,0.1)', borderRadius: 3 }}>YOU</span>}
                    {u.force_password_change && <span style={{ fontSize: 8, color: S.amber, fontWeight: 700, padding: '1px 5px', background: 'rgba(245,158,11,0.1)', borderRadius: 3 }}>MUST CHANGE PWD</span>}
                  </div>
                  {u.display_name && <div style={{ fontSize: 10, color: S.dim, marginTop: 2 }}>{u.display_name}</div>}
                </div>

                {/* Role */}
                <span style={{ fontSize: 10, fontWeight: 700, color: roleColor(u.role), letterSpacing: '0.5px' }}>
                  {u.role.toUpperCase()}
                </span>

                {/* Status */}
                <div style={{ display: 'flex', alignItems: 'center', gap: 5 }}>
                  <span style={{ width: 6, height: 6, borderRadius: '50%', background: u.is_active ? S.green : '#374151', flexShrink: 0 }} />
                  <span style={{ fontSize: 10, color: u.is_active ? S.green : S.dim }}>
                    {u.is_active ? 'Active' : 'Off'}
                  </span>
                </div>

                {/* Contact details */}
                <div style={{ fontSize: 10, color: S.dim, display: 'flex', flexDirection: 'column', gap: 2 }}>
                  {tgId && (
                    <span style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
                      <span style={{ color: S.blue ?? '#7dd3fc' }}>✈</span>
                      <span style={{ fontFamily: S.font }}>{tgId}</span>
                      <Btn small tone="neutral" disabled={testingAlert === `${u.id}-telegram`}
                        onClick={() => sendTestAlert(u, 'telegram')}>
                        {testingAlert === `${u.id}-telegram` ? '...' : 'Test'}
                      </Btn>
                    </span>
                  )}
                  {email && (
                    <span style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
                      <span>✉</span>
                      <span>{email}</span>
                      <Btn small tone="neutral" disabled={testingAlert === `${u.id}-email`}
                        onClick={() => sendTestAlert(u, 'email')}>
                        {testingAlert === `${u.id}-email` ? '...' : 'Test'}
                      </Btn>
                    </span>
                  )}
                  {phone && <span>📱 {phone}</span>}
                  {!tgId && !email && !phone && <span style={{ color: '#1e3a52' }}>No contact info</span>}
                </div>

                {/* Actions */}
                <div style={{ display: 'flex', gap: 5, justifyContent: 'flex-end', flexWrap: 'wrap' }}>
                  <Btn small tone="neutral" onClick={() => openEdit(u)}>✏ Edit</Btn>
                  {!isSelf && (
                    <Btn small tone={u.is_active ? 'red' : 'green'} onClick={() => toggleActive(u)}>
                      {u.is_active ? 'Disable' : 'Enable'}
                    </Btn>
                  )}
                  {!isSelf && (
                    <Btn small tone="red" onClick={() => deleteUser(u)}>🗑</Btn>
                  )}
                </div>
              </div>
            )
          })}
        </div>
      )}

      {/* Edit profile modal */}
      {editFor && (
        <div style={{ position:'fixed', inset:0, zIndex:1000, background:'rgba(0,0,0,0.75)', display:'flex', alignItems:'center', justifyContent:'center' }}
          onClick={() => setEditFor(null)}>
          <div style={{ background: S.bg, border:`1px solid ${S.border}`, borderRadius:12, padding:'28px 32px', width:520, maxHeight:'90vh', overflowY:'auto' }}
            onClick={e => e.stopPropagation()}>
            <div style={{ fontSize:13, fontWeight:800, color:S.txt, marginBottom:4 }}>Edit User</div>
            <div style={{ fontSize:11, color:S.dim, marginBottom:20 }}>
              Editing <b style={{ color:S.gold }}>{editFor.username}</b>
              {editFor.display_name && ` · ${editFor.display_name}`}
            </div>

            {/* Profile fields */}
            <div style={{ fontSize:10, color:S.gold, fontWeight:700, letterSpacing:'1.5px', marginBottom:10, textTransform:'uppercase' as const }}>Profile</div>
            <div style={{ display:'grid', gridTemplateColumns:'1fr 1fr', gap:12 }}>
              <Field label="Display Name" value={editData.display_name} onChange={v => setEditData(p => ({...p, display_name: v}))} placeholder="Full name shown in UI" />
              <Field label="Phone" value={editData.phone} onChange={v => setEditData(p => ({...p, phone: v}))} placeholder="+1 555 000 0000" />
            </div>
            <div style={{ display:'grid', gridTemplateColumns:'1fr 1fr', gap:12 }}>
              <Field label="Telegram Chat ID" value={editData.telegram_chat_id} onChange={v => setEditData(p => ({...p, telegram_chat_id: v}))} placeholder="e.g. 123456789" />
              <Field label="Email" value={editData.email} onChange={v => setEditData(p => ({...p, email: v}))} placeholder="trader@example.com" />
            </div>

            {/* Role section */}
            <div style={{ height:1, background:S.border, margin:'16px 0' }} />
            <div style={{ fontSize:10, color:S.gold, fontWeight:700, letterSpacing:'1.5px', marginBottom:10, textTransform:'uppercase' as const }}>Role</div>
            <div style={{ marginBottom: 14 }}>
              <select
                value={editData.role}
                onChange={e => setEditData(p => ({...p, role: e.target.value}))}
                style={{ width:'100%', padding:'8px 12px', background:'#0f172a', border:`1px solid ${S.border}`, borderRadius:6, color:S.txt, fontSize:12, fontFamily:'inherit' }}
              >
                <option value="trader">Trader</option>
                <option value="superuser">Superuser (Admin)</option>
              </select>
              <div style={{ fontSize:10, color:S.dim, marginTop:4 }}>Traders can trade but cannot manage users or system config. Superusers have full access.</div>
            </div>

            {/* Password section */}
            <div style={{ height:1, background:S.border, margin:'16px 0' }} />
            <div style={{ fontSize:10, color:S.gold, fontWeight:700, letterSpacing:'1.5px', marginBottom:4, textTransform:'uppercase' as const }}>Change Password</div>
            <div style={{ fontSize:10, color:S.dim, marginBottom:10 }}>Leave blank to keep current password</div>
            <div style={{ display:'grid', gridTemplateColumns:'1fr 1fr', gap:12 }}>
              <Field label="New Password" value={editData.new_password} onChange={v => setEditData(p => ({...p, new_password: v}))} type="password" placeholder="min 6 characters" />
              <Field label="Confirm Password" value={editData.confirm_password} onChange={v => setEditData(p => ({...p, confirm_password: v}))} type="password" placeholder="repeat new password" />
            </div>
            {editData.new_password && editData.confirm_password && editData.new_password !== editData.confirm_password && (
              <div style={{ fontSize:10, color:S.red, marginBottom:8 }}>⚠ Passwords do not match</div>
            )}
            {editData.new_password && editData.new_password.length > 0 && editData.new_password.length < 6 && (
              <div style={{ fontSize:10, color:S.amber, marginBottom:8 }}>⚠ Password must be at least 6 characters</div>
            )}

            {/* Force password change toggle */}
            <div style={{ marginTop: 14, marginBottom: 16, padding: '10px 12px', background: 'rgba(245,158,11,0.06)', border: '1px solid rgba(245,158,11,0.2)', borderRadius: 8 }}>
              <label style={{ display:'flex', alignItems:'center', gap:10, cursor:'pointer', fontSize:12, color: S.muted }}>
                <input
                  type="checkbox"
                  checked={editData.force_change}
                  onChange={e => setEditData(p => ({...p, force_change: e.target.checked}))}
                  style={{ accentColor: S.gold, width:15, height:15 }}
                />
                <div>
                  <span style={{ fontWeight: 700, color: editData.force_change ? S.amber : S.muted }}>Force password change on next login</span>
                  <div style={{ fontSize:10, color:S.dim, marginTop:2 }}>User will be required to set a new password when they next log in</div>
                </div>
              </label>
            </div>

            <div style={{ fontSize:10, color:S.dim, padding:'8px 10px', background:'#060d18', borderRadius:6, border:`1px solid #0c1a28`, marginBottom:16 }}>
              💡 <b style={{ color:S.muted }}>Telegram Chat ID:</b> User messages your bot with <code style={{ color:S.gold }}>/start</code> to get their ID.
            </div>
            <div style={{ display:'flex', gap:10 }}>
              <Btn tone="gold" onClick={saveEdit} disabled={saving ||
                (editData.new_password !== '' && editData.new_password !== editData.confirm_password) ||
                (editData.new_password !== '' && editData.new_password.length < 6)
              }>
                {saving ? 'Saving...' : '✓ Save Changes'}
              </Btn>
              <Btn tone="neutral" onClick={() => setEditFor(null)}>Cancel</Btn>
            </div>
          </div>
        </div>
      )}

      {/* Info footer */}
      <div style={{
        marginTop: 24, padding: '12px 16px', borderRadius: 8,
        background: S.bgDeep, border: `1px solid #0c1a28`,
        fontSize: 11, color: S.dim, lineHeight: 1.7,
      }}>
        <b style={{ color: S.muted }}>Roles:</b>
        {' '}<b style={{ color: S.gold }}>Superuser</b> — full access including User Management.
        {' '}<b style={{ color: S.green }}>Trader</b> — access to trading system, config, labs.
        {' '}<b style={{ color: S.muted }}>Viewer</b> — read-only dashboard (future).
      </div>
    </div>
  )
}
