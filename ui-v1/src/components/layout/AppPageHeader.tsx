import type { CSSProperties, ReactNode } from 'react'
import { useEffect, useState } from 'react'
import { useAppNavigation, type PageKey } from '../../app/navigation'
import { apiUrl } from '../../config'

const TOP_NAV_ITEMS: Array<{ key: PageKey; label: string }> = [
  { key: 'trade-center', label: '📊 Trade Center' },
  { key: 'portfolio-risk', label: '💼 Portfolio' },
  { key: 'review', label: '📈 Review' },
  { key: 'health', label: '🏠 Health' },
  { key: 'labs', label: '⚗ Labs' },
  { key: 'config', label: '⚙️ Config' },
]

function envBadgeStyle(environment?: string | null): CSSProperties {
  const env = (environment || 'paper').toLowerCase()
  if (env.startsWith('live')) {
    return { background: '#c9a84c', boxShadow: '0 0 20px #c9a84c22', color: '#0f172a' }
  }
  return { background: '#22c55e', boxShadow: '0 0 20px #22c55e22', color: '#0f172a' }
}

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

export function PageHeaderChip({
  tone = 'neutral',
  children,
}: {
  tone?: 'neutral' | 'live' | 'warn' | 'offline'
  children: ReactNode
}) {
  return <span className={`app-page-header__chip app-page-header__chip--${tone}`}>{children}</span>
}

/**
 * Build identity of the backend serving this page.
 *
 * Deliberately quieter than a PageHeaderChip: no border, no background, and a
 * dimmer grey than the chips beside it. The chips report whether the system is
 * healthy and should draw the eye; this reports which build is answering, which
 * matters only when you go looking for it.
 *
 * The visible string is just the version. Everything needed to actually pin the
 * build down — commit sha, boot id, docker vs local — is in the tooltip, so
 * confirming "did this user get the latest?" costs a hover instead of a row of
 * header clutter.
 *
 * Renders nothing until the fetch resolves, and nothing at all if it fails. A
 * version tag is never worth a layout shift or an error state.
 */
export function BuildTag() {
  const [build, setBuild] = useState<
    { version: string; git_sha?: string; boot_id?: string; in_docker?: boolean; seed_date?: string } | null
  >(null)

  useEffect(() => {
    let alive = true
    fetch(apiUrl('/api/system/app-version'))
      .then(r => r.json())
      .then(d => {
        const data = d?.data ?? d
        if (alive && data?.version) setBuild(data)
      })
      .catch(() => { /* silent — absence of a version tag is not an error state */ })
    return () => { alive = false }
  }, [])

  if (!build) return null

  const sha = (build.git_sha && build.git_sha !== 'unknown')
    ? build.git_sha.slice(0, 7)
    : null

  // Format seed_date as "Aug 28, 2026" for readability
  const seedLabel = (() => {
    if (!build.seed_date || build.seed_date === 'unknown') return null
    try {
      const d = new Date(build.seed_date)
      return d.toLocaleDateString('en-US', { month: 'short', day: 'numeric', year: 'numeric', timeZone: 'UTC' })
    } catch { return null }
  })()

  const tooltip = [
    `Release ${build.version}`,
    sha ? `Commit ${sha}` : null,
    seedLabel ? `Seed built ${seedLabel}` : null,
    build.in_docker ? 'Running in Docker' : 'Running locally (dev)',
    build.boot_id ? `Boot ${build.boot_id}` : null,
  ].filter(Boolean).join('\n')

  return (
    <span
      title={tooltip}
      style={{
        alignSelf: 'center',
        display: 'inline-flex',
        alignItems: 'center',
        gap: 4,
        fontSize: 9,
        color: '#475569',
        letterSpacing: '0.4px',
        fontVariantNumeric: 'tabular-nums',
        cursor: 'help',
        whiteSpace: 'nowrap',
        background: 'rgba(15,23,42,0.6)',
        border: '1px solid #1e293b',
        borderRadius: 4,
        padding: '2px 6px',
      }}
    >
      <span style={{ color: '#22c55e', fontSize: 7, lineHeight: 1 }}>▸</span>
      {build.version}
      {seedLabel && (
        <span style={{ color: '#334155', fontSize: 8 }}>· seed {seedLabel}</span>
      )}
    </span>
  )
}

export function AppPageHeader({
  title,
  subtitle,
  environment,
  children,
}: {
  title: string
  subtitle?: string | null
  environment?: string | null
  children?: ReactNode
}) {
  const navigation  = useAppNavigation()
  const currentPage = navigation?.page

  // ── Update check — polls once shortly after mount ────────────────────
  const [updateAvailable, setUpdateAvailable] = useState(false)
  const [latestVersion, setLatestVersion]     = useState('')

  useEffect(() => {
    // Check after 3s — fast enough to be useful, not blocking initial render
    const t = setTimeout(() => {
      fetch(apiUrl('/api/system/update-status'))
        .then(r => r.json())
        .then(d => {
          const data = d.data ?? d
          if (data?.update_available === true) {
            setUpdateAvailable(true)
            setLatestVersion(data.latest_version || '')
          }
        })
        .catch(() => { /* silent */ })
    }, 3_000)
    return () => clearTimeout(t)
  }, [])

  return (
    <div className="app-page-header" style={{ position: 'relative' }}>

      {/* ── Brand ─────────────────────────────────────────────── */}
      <div className="app-page-header__brand">
        <div style={{ display: 'flex', alignItems: 'flex-end', gap: 2 }}>
          <div>
            <div style={{ width: 5, height: 14, background: '#22c55e', borderRadius: 1 }}></div>
            <div style={{ width: 2, height: 4, background: '#22c55e', margin: '0 auto' }}></div>
          </div>
          <div>
            <div style={{ width: 2, height: 4, background: '#ef4444', margin: '0 auto' }}></div>
            <div style={{ width: 5, height: 14, background: '#ef4444', borderRadius: 1 }}></div>
          </div>
        </div>
        <div>
          <div className="app-page-header__brand-name">INTELLECT</div>
          <div className="app-page-header__brand-subtitle">FINANCE LAB</div>
        </div>
      </div>

      <h1 className="app-page-header__title">
        {title}
        {environment ? (
          <span className="app-page-header__env-badge" style={envBadgeStyle(environment)}>
            {(environment || 'paper').toUpperCase()}
          </span>
        ) : null}
      </h1>

      {subtitle ? <div className="app-page-header__subtitle">{subtitle}</div> : null}
      {children ? <div className="app-page-header__chips">{children}</div> : null}

      <div className="app-page-header__nav">
        {TOP_NAV_ITEMS.map((item) => {
          const isActive = currentPage === item.key
          return (
            <button
              key={item.key}
              type="button"
              className={isActive ? 'is-active' : ''}
              onClick={() => navigation?.setPage(item.key)}
              disabled={!navigation}
            >
              {item.label}
            </button>
          )
        })}
      </div>

      {/* ── Update available banner ────────────────────────────────
           Fixed across the full top bar. Gold, non-intrusive.
           Only appears when Docker Hub has a newer version.            */}
      {updateAvailable && (
        <div style={{
          position: 'fixed', top: 0, left: 80, right: 0,
          zIndex: 9998,
          background: 'linear-gradient(90deg, #0c1a10 0%, #0a1220 100%)',
          borderBottom: '1px solid rgba(201,168,76,0.35)',
          display: 'flex', alignItems: 'center', justifyContent: 'center',
          gap: 14, padding: '0 16px', height: 30,
          boxShadow: '0 2px 10px rgba(201,168,76,0.12)',
        }}>
          <span style={{ fontSize: 10, color: '#c9a84c', fontWeight: 700, letterSpacing: '0.3px' }}>
            🔄 Update available{latestVersion ? ` — ${latestVersion}` : ''}
          </span>
          <span style={{ fontSize: 10, color: '#475569' }}>
            Run in terminal:
          </span>
          <code style={{
            fontSize: 10, color: '#94a3b8',
            background: '#060d18', padding: '2px 8px', borderRadius: 4,
            border: '1px solid #1e293b', letterSpacing: '0.2px',
          }}>
            ~/.intellect/update.sh
          </code>
          <span style={{ fontSize: 10, color: '#475569' }}>(Mac) · Windows: <code style={{ fontSize: 10, color: '#94a3b8', background: '#060d18', padding: '1px 6px', borderRadius: 3, border: '1px solid #1e293b' }}>~\.intellect\update.ps1</code></span>
          <button
            type="button"
            onClick={() => setUpdateAvailable(false)}
            title="Dismiss"
            style={{
              position: 'absolute', right: 10,
              background: 'none', border: 'none', cursor: 'pointer',
              color: '#334155', fontSize: 16, lineHeight: 1, padding: '0 4px',
              transition: 'color 0.15s',
            }}
            onMouseEnter={e => (e.currentTarget.style.color = '#64748b')}
            onMouseLeave={e => (e.currentTarget.style.color = '#334155')}
          >
            ×
          </button>
        </div>
      )}
    </div>
  )
}
