import { useEffect, useState, useCallback, type ReactNode, Suspense, lazy } from 'react'
import React from 'react'

import { AppNavigationContext, LEGACY_REDIRECTS, VALID_PAGE_KEYS, type PageKey } from './navigation'
import { ToastContainer } from '../components/core/Toast'
import { ModeProvider } from '../hooks/useModeContext'
import { PageActiveContext } from '../hooks/usePageActive'
import { extractPageKey } from '../utils/navigation'
import { LoginPage, type Environment } from '../pages/LoginPage'
import { useSystemEventsChannel } from '../live/useSystemEventsChannel'
import { useTradeSoundChannel } from '../live/useTradeSoundChannel'
import { TelegramConnect } from '../components/TelegramConnect'
import { useVersionWatch } from '../hooks/useVersionWatch'
import { useServerReachable } from '../live/serverReachability'
import { SetupChecklist } from '../components/SetupChecklist'

// ── Lazy-loaded pages (code-split per route) ──────────────────────────────────
// Chunks are preloaded eagerly so they're ready before the user clicks.
const ConfigPage = lazy(() => import('../components/config/ConfigPage'))
const HealthPage = lazy(() => import('../pages/HealthPage').then(m => ({ default: m.HealthPage })))
const PortfolioRiskPage = lazy(() => import('../pages/PortfolioRiskPage').then(m => ({ default: m.PortfolioRiskPage })))
const ReviewPage = lazy(() => import('../pages/ReviewPage').then(m => ({ default: m.ReviewPage })))
const PositionsPage = lazy(() => import('../pages/PositionsPage').then(m => ({ default: m.PositionsPage })))
const ChartsPage = lazy(() => import('../pages/ChartsPage').then(m => ({ default: m.ChartsPage })))
const WealthPage = lazy(() => import('../pages/WealthPage').then(m => ({ default: m.WealthPage })))
const TradeCenterPage = lazy(() => import('../pages/TradeCenterPage').then(m => ({ default: m.TradeCenterPage })))
const LiveFeedPage = lazy(() => import('../pages/LiveFeedPage').then(m => ({ default: m.LiveFeedPage })))
const ManualOrdersPage = lazy(() => import('../pages/ManualOrdersPage').then(m => ({ default: m.ManualOrdersPage })))
const LabsPage = lazy(() => import('../pages/LabsPage').then(m => ({ default: m.LabsPage })))
const SpreadManagerPage = lazy(() => import('../pages/SpreadManagerPage'))
const OptionsIntelligencePage = lazy(() => import('../pages/OptionsIntelligencePage').then(m => ({ default: m.OptionsIntelligencePage })))

// ── Preload all page chunks after initial render ──────────────────────────────
// This fires in the background so by the time the user clicks a nav link,
// the JS chunk is already cached and Suspense resolves instantly.
function preloadAllPages() {
  import('../pages/HealthPage')
  import('../pages/ChartsPage')
  import('../pages/OptionsIntelligencePage')
  import('../pages/LiveFeedPage')
  import('../pages/TradeCenterPage')
  import('../pages/PortfolioRiskPage')
  import('../pages/PositionsPage')
  import('../pages/WealthPage')
  import('../pages/ReviewPage')
  import('../pages/ManualOrdersPage')
  import('../pages/SpreadManagerPage')
  import('../pages/LabsPage')
  import('../components/config/ConfigPage')
}
// Kick off preloads after first paint (non-blocking)
if (typeof window !== 'undefined') {
  if ('requestIdleCallback' in window) {
    (window as any).requestIdleCallback(preloadAllPages, { timeout: 3000 })
  } else {
    setTimeout(preloadAllPages, 1500)
  }
}

// ── Auth session helpers ──────────────────────────────────────────────────────

/** Minimal loading indicator — only shown on very first load of a lazy chunk. */
function PageSkeleton() {
  return (
    <div style={{ padding: 24, minHeight: 200 }} />
  )
}

const AUTH_KEY   = 'intellect_auth_token'
const USER_KEY   = 'intellect_auth_user'
const ENV_KEY    = 'intellect_auth_env'
const EXPIRY_KEY = 'intellect_auth_expiry'

// Session duration: 12 hours — covers full trading day + after-hours
const SESSION_HOURS = 12
const SESSION_MS    = SESSION_HOURS * 60 * 60 * 1000

function getStoredToken(): string | null {
  try {
    const token  = localStorage.getItem(AUTH_KEY)
    const expiry = localStorage.getItem(EXPIRY_KEY)
    if (!token) return null
    // Check expiry
    if (expiry && Date.now() > parseInt(expiry, 10)) {
      // Session expired — clear everything silently
      localStorage.removeItem(AUTH_KEY)
      localStorage.removeItem(USER_KEY)
      localStorage.removeItem(ENV_KEY)
      localStorage.removeItem(EXPIRY_KEY)
      return null
    }
    return token
  } catch { return null }
}

function storeSession(token: string, username: string, env: string) {
  try {
    localStorage.setItem(AUTH_KEY,   token)
    localStorage.setItem(USER_KEY,   username)
    localStorage.setItem(ENV_KEY,    env)
    localStorage.setItem(EXPIRY_KEY, String(Date.now() + SESSION_MS))
  } catch { /* ignore */ }
}

function clearSession() {
  try {
    localStorage.removeItem(AUTH_KEY)
    localStorage.removeItem(USER_KEY)
    localStorage.removeItem(ENV_KEY)
    localStorage.removeItem(EXPIRY_KEY)
  } catch { /* ignore */ }
}

function NavIcon({ page }: { page: PageKey }) {
  const common = { width: 20, height: 20, viewBox: '0 0 24 24', fill: 'none', stroke: 'currentColor', strokeWidth: 2 } as const

  switch (page) {
    case 'trade-center':
      return <svg {...common}><path d="M18 8A6 6 0 0 0 6 8c0 7-3 9-3 9h18s-3-2-3-9" /><path d="M13.73 21a2 2 0 0 1-3.46 0" /></svg>
    case 'live-feed':
      return <svg {...common}><path d="M22 12h-4l-3 9L9 3l-3 9H2" /></svg>
    case 'portfolio-risk':
      return <svg {...common}><rect x="2" y="7" width="20" height="14" rx="2" ry="2" /><path d="M16 21V5a2 2 0 0 0-2-2h-4a2 2 0 0 0-2 2v16" /></svg>
    case 'review':
      return <svg {...common}><line x1="12" y1="20" x2="12" y2="10" /><line x1="18" y1="20" x2="18" y2="4" /><line x1="6" y1="20" x2="6" y2="16" /></svg>
    case 'health':
      return <svg {...common}><path d="M3 9l9-7 9 7v11a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" /><polyline points="9 22 9 12 15 12 15 22" /></svg>
    case 'positions':
      return <svg {...common}><line x1="18" y1="20" x2="18" y2="10" /><line x1="12" y1="20" x2="12" y2="4" /><line x1="6" y1="20" x2="6" y2="14" /></svg>
    case 'wealth':
      return <svg {...common}><line x1="12" y1="1" x2="12" y2="23" /><path d="M17 5H9.5a3.5 3.5 0 0 0 0 7h5a3.5 3.5 0 0 1 0 7H6" /></svg>
    case 'config':
      return <svg {...common}><circle cx="12" cy="12" r="3" /><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 0 1 0 2.83 2 2 0 0 1-2.83 0l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-2 2 2 2 0 0 1-2-2v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 0 1-2.83 0 2 2 0 0 1 0-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1-2-2 2 2 0 0 1 2-2h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 0 1 0-2.83 2 2 0 0 1 2.83 0l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 2-2 2 2 0 0 1 2 2v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 0 1 2.83 0 2 2 0 0 1 0 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 2 2 2 2 0 0 1-2 2h-.09a1.65 1.65 0 0 0-1.51 1z" /></svg>
    case 'manual-orders':
      return <svg {...common}><path d="M18 11V6a2 2 0 0 0-2-2H8a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h4" /><path d="M15 18l2 2 4-4" /><line x1="10" y1="8" x2="14" y2="8" /><line x1="10" y1="12" x2="13" y2="12" /></svg>
    case 'spread-manager':
      // Spread/multi-leg icon — two overlapping horizontal bars
      return <svg {...common} strokeWidth={2.5}><path d="M4 9h16M4 15h16" /><circle cx="8" cy="9" r="2" fill="currentColor" /><circle cx="16" cy="15" r="2" fill="currentColor" /></svg>
    case 'charts':
      return <svg {...common}><path d="M3 3v18h18" /><path d="M7 16l4-4 4 2 5-6" /></svg>
    case 'options-intelligence':
      // Option chain icon — call line rising, put line falling, underlying dot in center
      return (
        <svg {...common}>
          <circle cx="12" cy="12" r="2.5" fill="currentColor" opacity={0.8} />
          <line x1="12" y1="12" x2="20" y2="5" strokeLinecap="round" />
          <line x1="12" y1="12" x2="20" y2="19" strokeLinecap="round" />
          <circle cx="20" cy="5"  r="1.5" fill="currentColor" />
          <circle cx="20" cy="19" r="1.5" fill="currentColor" />
          <line x1="4" y1="12" x2="9.5" y2="12" strokeWidth={1.5} strokeLinecap="round" opacity={0.6} />
        </svg>
      )
    case 'labs':
      // Flask / beaker — Labs hub
      return (
        <svg {...common}>
          <path d="M9 3H15" />
          <path d="M10 3v6l-4 8a1 1 0 0 0 .9 1.5h10.2a1 1 0 0 0 .9-1.5L14 9V3" />
          <line x1="8.5" y1="13" x2="15.5" y2="13" />
        </svg>
      )
    default:
      return null
  }
}

// ── Version chip — sits at bottom of sidebar ─────────────────────────────────
// • Invisible when up to date (just a tiny dim version number)
// • Glows gold + pulses when a new version is available on Docker Hub
// • Click opens a modal with the exact update commands
function VersionChip() {
  const [updateInfo, setUpdateInfo] = useState<{
    update_available: boolean
    current_version: string
    latest_version: string | null
    in_docker: boolean
  } | null>(null)
  const [showModal, setShowModal] = useState(false)

  useEffect(() => {
    // Poll once after 5s — non-blocking, only meaningful in Docker mode
    const t = setTimeout(() => {
      fetch('/api/system/update-status')
        .then(r => r.json())
        .then(d => setUpdateInfo(d.data ?? d))
        .catch(() => {})
    }, 5000)
    return () => clearTimeout(t)
  }, [])

  const hasUpdate = updateInfo?.update_available === true
  const currentVersion = updateInfo?.current_version || ''
  const latestVersion = updateInfo?.latest_version || ''

  if (!currentVersion) return null  // Don't render until we know the version
  if (currentVersion === 'dev') return null  // Hide in dev mode — not useful

  return (
    <>
      {/* The chip itself */}
      <button
        type="button"
        onClick={() => hasUpdate && setShowModal(true)}
        title={hasUpdate ? `Update available: ${latestVersion}` : `Intellect FinLab ${currentVersion}`}
        style={{
          display: 'flex', flexDirection: 'column', alignItems: 'center', gap: 2,
          padding: '5px 8px', borderRadius: 7, marginBottom: 6,
          cursor: hasUpdate ? 'pointer' : 'default',
          background: hasUpdate ? 'rgba(201,168,76,0.1)' : 'transparent',
          border: `1px solid ${hasUpdate ? 'rgba(201,168,76,0.35)' : 'rgba(255,255,255,0.05)'}`,
          transition: 'all 0.3s ease',
          animation: hasUpdate ? 'signout-pulse 2.5s ease-in-out infinite' : 'none',
          minWidth: 52,
        }}
      >
        {hasUpdate ? (
          <>
            <svg width={10} height={10} viewBox="0 0 24 24" fill="none" stroke="#c9a84c" strokeWidth={2.5}>
              <polyline points="23 4 23 10 17 10"/>
              <polyline points="1 20 1 14 7 14"/>
              <path d="M3.51 9a9 9 0 0 1 14.85-3.36L23 10M1 14l4.64 4.36A9 9 0 0 0 20.49 15"/>
            </svg>
            <span style={{ fontSize: 7, fontWeight: 800, color: '#c9a84c', letterSpacing: '0.5px' }}>UPDATE</span>
            <span style={{ fontSize: 6, color: '#e2c87a', fontFamily: 'monospace' }}>{latestVersion}</span>
          </>
        ) : (
          <span style={{ fontSize: 7, color: '#334155', letterSpacing: '0.3px', fontFamily: 'monospace' }}>
            {currentVersion}
          </span>
        )}
      </button>

      {/* Update modal */}
      {showModal && hasUpdate && (
        <div
          onClick={() => setShowModal(false)}
          style={{
            position: 'fixed', inset: 0, zIndex: 99999,
            background: 'rgba(0,0,0,0.75)',
            display: 'flex', alignItems: 'center', justifyContent: 'center',
          }}
        >
          <div
            onClick={e => e.stopPropagation()}
            style={{
              background: 'linear-gradient(145deg, #0d1525 0%, #0b1120 100%)',
              border: '1px solid rgba(201,168,76,0.3)',
              borderRadius: 14,
              padding: '28px 30px',
              width: 520,
              maxWidth: '92vw',
              boxShadow: '0 32px 64px rgba(0,0,0,0.7)',
            }}
          >
            {/* Header */}
            <div style={{ display: 'flex', alignItems: 'center', gap: 12, marginBottom: 20 }}>
              <div style={{
                width: 36, height: 36, borderRadius: 9,
                background: 'rgba(201,168,76,0.12)',
                border: '1px solid rgba(201,168,76,0.3)',
                display: 'flex', alignItems: 'center', justifyContent: 'center',
              }}>
                <svg width={16} height={16} viewBox="0 0 24 24" fill="none" stroke="#c9a84c" strokeWidth={2.2}>
                  <polyline points="23 4 23 10 17 10"/>
                  <polyline points="1 20 1 14 7 14"/>
                  <path d="M3.51 9a9 9 0 0 1 14.85-3.36L23 10M1 14l4.64 4.36A9 9 0 0 0 20.49 15"/>
                </svg>
              </div>
              <div>
                <div style={{ fontSize: 14, fontWeight: 800, color: '#e2e8f0' }}>Update Available</div>
                <div style={{ fontSize: 11, color: '#475569', marginTop: 2 }}>
                  {currentVersion} → <span style={{ color: '#c9a84c', fontWeight: 700 }}>{latestVersion}</span>
                </div>
              </div>
              <button onClick={() => setShowModal(false)}
                style={{ marginLeft: 'auto', background: 'none', border: 'none', color: '#334155', cursor: 'pointer', fontSize: 18, lineHeight: 1, padding: '0 4px' }}>
                ×
              </button>
            </div>

            <div style={{ fontSize: 12, color: '#64748b', marginBottom: 18, lineHeight: 1.6 }}>
              Your data is completely safe during updates — all trades, settings, and history stay intact.
              Run these commands in your terminal:
            </div>

            {/* Mac commands */}
            <div style={{ marginBottom: 14 }}>
              <div style={{ fontSize: 9, fontWeight: 700, color: '#475569', letterSpacing: '1.5px', textTransform: 'uppercase', marginBottom: 8 }}>🍎 Mac</div>
              {[
                'docker pull intellectfinlab/intellect-finlab:latest',
                'docker stop intellect && docker rm intellect',
                `docker run -d --name intellect --restart unless-stopped -p 8000:8000 -v ~/intellect-data/config:/app/backend/data -v ~/intellect-data/runtime:/app/backend/runtime -v ~/intellect-data/wealth:/app/runtime -v ~/intellect-data/history:/app/data/history -v ~/intellect-data/logs:/app/logs -e INTELLECT_IN_DOCKER=1 -e INTELLECT_SERVE_STATIC=1 -e TZ=America/New_York --add-host host.docker.internal:host-gateway intellectfinlab/intellect-finlab:latest`,
              ].map((cmd, i) => (
                <div key={i} style={{ marginBottom: 6 }}>
                  <div style={{ display: 'flex', alignItems: 'flex-start', gap: 8 }}>
                    <code style={{
                      flex: 1, background: '#020810', border: '1px solid #1e293b',
                      borderRadius: 6, padding: '7px 10px',
                      fontSize: 10, color: '#94a3b8', fontFamily: 'monospace',
                      wordBreak: 'break-all', display: 'block', lineHeight: 1.5,
                    }}>{cmd}</code>
                    <button
                      onClick={() => navigator.clipboard.writeText(cmd)}
                      style={{
                        flexShrink: 0, padding: '7px 10px', borderRadius: 6,
                        background: 'rgba(201,168,76,0.08)', border: '1px solid rgba(201,168,76,0.2)',
                        color: '#c9a84c', fontSize: 10, fontWeight: 700, cursor: 'pointer',
                        fontFamily: 'inherit',
                      }}
                    >
                      Copy
                    </button>
                  </div>
                </div>
              ))}
            </div>

            {/* Windows commands */}
            <div style={{ marginBottom: 20 }}>
              <div style={{ fontSize: 9, fontWeight: 700, color: '#475569', letterSpacing: '1.5px', textTransform: 'uppercase', marginBottom: 8 }}>🪟 Windows (PowerShell)</div>
              {[
                'docker pull intellectfinlab/intellect-finlab:latest',
                'docker stop intellect; docker rm intellect',
                `docker run -d --name intellect --restart unless-stopped -p 8000:8000 -v C:\\intellect-data\\config:/app/backend/data -v C:\\intellect-data\\runtime:/app/backend/runtime -v C:\\intellect-data\\wealth:/app/runtime -v C:\\intellect-data\\history:/app/data/history -v C:\\intellect-data\\logs:/app/logs -e INTELLECT_IN_DOCKER=1 -e INTELLECT_SERVE_STATIC=1 -e TZ=America/New_York --add-host host.docker.internal:host-gateway intellectfinlab/intellect-finlab:latest`,
              ].map((cmd, i) => (
                <div key={i} style={{ marginBottom: 6 }}>
                  <div style={{ display: 'flex', alignItems: 'flex-start', gap: 8 }}>
                    <code style={{
                      flex: 1, background: '#020810', border: '1px solid #1e293b',
                      borderRadius: 6, padding: '7px 10px',
                      fontSize: 10, color: '#94a3b8', fontFamily: 'monospace',
                      wordBreak: 'break-all', display: 'block', lineHeight: 1.5,
                    }}>{cmd}</code>
                    <button
                      onClick={() => navigator.clipboard.writeText(cmd)}
                      style={{
                        flexShrink: 0, padding: '7px 10px', borderRadius: 6,
                        background: 'rgba(201,168,76,0.08)', border: '1px solid rgba(201,168,76,0.2)',
                        color: '#c9a84c', fontSize: 10, fontWeight: 700, cursor: 'pointer',
                        fontFamily: 'inherit',
                      }}
                    >
                      Copy
                    </button>
                  </div>
                </div>
              ))}
            </div>

            <div style={{
              padding: '10px 12px', borderRadius: 8,
              background: 'rgba(34,197,94,0.06)', border: '1px solid rgba(34,197,94,0.15)',
              fontSize: 11, color: '#4ade80', lineHeight: 1.6,
            }}>
              After running the commands, wait ~15 seconds then refresh this page.
              Your login, data, and settings are exactly as you left them.
            </div>
          </div>
        </div>
      )}
    </>
  )
}

type NavItem = { key: PageKey; label: string; render: () => ReactNode; hiddenFromNav?: boolean }

const NAV_ITEMS: NavItem[] = [
  { key: 'health', label: 'Health', render: () => <HealthPage /> },
  { key: 'charts', label: 'Charts', render: () => <ChartsPage /> },
  { key: 'options-intelligence', label: 'Options', render: () => <OptionsIntelligencePage /> },
  { key: 'live-feed', label: 'Live Feed', render: () => <LiveFeedPage /> },
  { key: 'trade-center', label: 'Trade Story', render: () => <TradeCenterPage /> },
  { key: 'portfolio-risk', label: 'Portfolio', render: () => <PortfolioRiskPage /> },
  { key: 'positions', label: 'Positions', render: () => <PositionsPage /> },
  { key: 'wealth', label: 'Wealth', render: () => <WealthPage /> },
  { key: 'review', label: 'Analytics', render: () => <ReviewPage /> },
  { key: 'manual-orders', label: 'Manual', render: () => <ManualOrdersPage /> },
  { key: 'spread-manager', label: 'Spreads', render: () => <SpreadManagerPage /> },
  // ⭐ Labs — unified hub for Backtest, Real Live Sim, Wealth Sim, and Tests
  { key: 'labs', label: 'Labs', render: () => <LabsPage /> },
  { key: 'config', label: 'Config', render: () => <ConfigPage /> },
]

const LAST_PAGE_KEY = 'intellect_last_page'

// ── PageErrorBoundary ─────────────────────────────────────────────────────────
// If any page renders throws (uncaught error inside a useEffect or render),
// React unmounts the subtree and renders nothing. The sidebar still works
// but the user sees a blank pane and assumes "icons aren't responding"
// (because clicking them produces no visible change). This boundary catches
// page-level errors and renders a recovery panel that keeps the user in
// control — the sidebar remains usable to navigate elsewhere, and a Reload
// button gives a clean recovery without manually refreshing the tab.
class PageErrorBoundary extends React.Component<
  { children: React.ReactNode; pageKey: string },
  { hasError: boolean; error: string }
> {
  constructor(props: { children: React.ReactNode; pageKey: string }) {
    super(props)
    this.state = { hasError: false, error: '' }
  }
  static getDerivedStateFromError(error: Error) {
    return { hasError: true, error: error.message || String(error) }
  }
  componentDidUpdate(prevProps: { pageKey: string }) {
    // Reset on page change so navigating to a healthy page recovers.
    if (prevProps.pageKey !== this.props.pageKey && this.state.hasError) {
      this.setState({ hasError: false, error: '' })
    }
  }
  componentDidCatch(error: Error, info: React.ErrorInfo) {
    // Log so the user / dev console has the stack
    // eslint-disable-next-line no-console
    console.error(`[PageErrorBoundary:${this.props.pageKey}]`, error, info)
  }
  render() {
    if (!this.state.hasError) return this.props.children
    return (
      <div style={{ padding: 32, color: '#e2e8f0', fontFamily: "'SF Mono','Fira Code','Consolas',monospace" }}>
        <div style={{
          background: 'linear-gradient(135deg,#1a0f0f 0%,#0f172a 100%)',
          border: '1px solid #ef444466', borderRadius: 14,
          padding: '24px 28px', maxWidth: 720, margin: '40px auto',
          boxShadow: '0 0 24px rgba(239,68,68,0.15)',
        }}>
          <div style={{ fontSize: 22, fontWeight: 800, color: '#ef4444', marginBottom: 10 }}>
            ⚠ Page error
          </div>
          <div style={{ fontSize: 13, color: '#94a3b8', marginBottom: 16, lineHeight: 1.5 }}>
            The <b style={{ color: '#c9a84c' }}>{this.props.pageKey}</b> page crashed while rendering.
            The sidebar still works — pick another page below, or reload this one.
          </div>
          <div style={{
            background: '#0b1120', border: '1px solid #1e293b', borderRadius: 8,
            padding: '10px 14px', fontSize: 11, color: '#fca5a5',
            marginBottom: 16, overflowX: 'auto', whiteSpace: 'pre-wrap',
          }}>
            {this.state.error}
          </div>
          <button type="button"
            onClick={() => this.setState({ hasError: false, error: '' })}
            style={{
              padding: '8px 16px', borderRadius: 8,
              background: '#c9a84c22', border: '1px solid #c9a84c66',
              color: '#c9a84c', fontWeight: 700, cursor: 'pointer',
              fontFamily: 'inherit', fontSize: 12,
            }}>
            ↻ Try Again
          </button>
        </div>
      </div>
    )
  }
}

// ── KeepAlivePage ─────────────────────────────────────────────────────────────
// One mounted page. Memoised on (item, isActive): NAV_ITEMS entries are module
// constants, so an App re-render (every navigation) re-renders only the pages
// whose isActive flips. Rendering item.render() inline in App re-rendered every
// visited page on each click (KIRO-06: 174–179 ms per nav in a long-lived tab).
// Pages still update from their own state, sockets and queries.
const KeepAlivePage = React.memo(function KeepAlivePage({ item, isActive }: { item: NavItem; isActive: boolean }) {
  return (
    <div style={{ display: isActive ? 'block' : 'none' }}>
      <PageActiveContext.Provider value={isActive}>
        <PageErrorBoundary pageKey={item.key}>
          <Suspense fallback={<PageSkeleton />}>
            {item.render()}
          </Suspense>
        </PageErrorBoundary>
      </PageActiveContext.Provider>
    </div>
  )
})

/**
 * Normalize external query params (?trade=, ?candidate=) into hash form on load.
 * After normalization, removes the query param via history.replaceState.
 */
function normalizeExternalQueryParams(): void {
  if (typeof window === 'undefined') return
  const url = new URL(window.location.href)
  const tradeParam = url.searchParams.get('trade')
  const candidateParam = url.searchParams.get('candidate')

  if (tradeParam) {
    url.searchParams.delete('trade')
    url.hash = `#trade-center?tab=story&trade=${encodeURIComponent(tradeParam)}`
    window.history.replaceState(null, '', `${url.pathname}${url.search}${url.hash}`)
  } else if (candidateParam) {
    url.searchParams.delete('candidate')
    url.hash = `#trade-center?tab=story&candidate=${encodeURIComponent(candidateParam)}`
    window.history.replaceState(null, '', `${url.pathname}${url.search}${url.hash}`)
  }
}

function initialPageFromHash(): PageKey {
  if (typeof window === 'undefined') return 'health'

  // Normalize external query params first
  normalizeExternalQueryParams()

  const rawHash = window.location.hash.replace(/^#/, '')
  const pageKey = extractPageKey(rawHash) as string

  // Check for legacy redirects
  if (pageKey in LEGACY_REDIRECTS) {
    const redirectTarget = LEGACY_REDIRECTS[pageKey]
    window.history.replaceState(null, '', `#${redirectTarget}`)
    // Extract the page key from the redirect target
    const redirectPageKey = extractPageKey(redirectTarget) as PageKey
    return VALID_PAGE_KEYS.has(redirectPageKey) ? redirectPageKey : 'health'
  }

  // Check if it's a valid new page key
  if (VALID_PAGE_KEYS.has(pageKey as PageKey)) return pageKey as PageKey

  // Always default to Health on fresh load
  return 'health'
}

export default function App() {
  const [page, setPageRaw] = useState<PageKey>(() => initialPageFromHash())

  // ── Keep-alive: track which pages have been visited ─────────────────────
  // Pages are mounted on first visit and kept alive (hidden via CSS).
  // This eliminates remount lag and skeleton flashes on navigation.
  const [visitedPages, setVisitedPages] = useState<Set<PageKey>>(() => new Set([initialPageFromHash()]))
  // Wrap setPage to also track visited pages
  const setPage = useCallback((nextOrFn: PageKey | ((current: PageKey) => PageKey)) => {
    if (typeof nextOrFn === 'function') {
      setPageRaw(prev => {
        const next = nextOrFn(prev)
        if (next !== prev) {
          setVisitedPages(s => {
            if (s.has(next)) return s
            const updated = new Set(s)
            updated.add(next)
            return updated
          })
        }
        return next
      })
    } else {
      setPageRaw(nextOrFn)
      setVisitedPages(prev => {
        if (prev.has(nextOrFn)) return prev
        const updated = new Set(prev)
        updated.add(nextOrFn)
        return updated
      })
    }
  }, [])

  // ── Theme initialization (load from localStorage on mount) ──────────────
  useEffect(() => {
    try {
      const savedTheme = localStorage.getItem('intellect_theme') || 'default'
      if (savedTheme && savedTheme !== 'default') {
        document.documentElement.setAttribute('data-theme', savedTheme)
      } else {
        document.documentElement.removeAttribute('data-theme')
      }
    } catch { /* ignore */ }
  }, [])

  // ── Global WebSocket channels (must be mounted at app root) ─────────────
  useSystemEventsChannel()
  useTradeSoundChannel()
  // Notice when the backend has been replaced by an update and refresh, so a
  // long-open tab never keeps running a previous build against a new server.
  const { updated: versionUpdated, reload: reloadForVersion, currentVersion } = useVersionWatch()
  // Fed by the version probe above; drives the "connection lost" banner.
  const serverReach = useServerReachable()

  // ── Auth gate ────────────────────────────────────────────────────────────
  const [token, setToken] = useState<string | null>(() => getStoredToken())
  // Restore display name from localStorage on load (persists across refreshes)
  const [authUser, setAuthUser] = useState<string>(() => {
    try {
      const stored = localStorage.getItem('intellect_auth_user') ?? ''
      if (stored) return stored
      // Fallback: decode from token
      const t = localStorage.getItem('intellect_auth_token') ?? ''
      if (!t) return ''
      const p = JSON.parse(atob(t))
      return p.display_name || p.sub || ''
    } catch { return '' }
  })
  const [showTelegramBanner, setShowTelegramBanner] = useState<boolean>(() => {
    try { return localStorage.getItem('intellect_telegram_setup_needed') === '1' } catch { return false }
  })

  function handleLogin(newToken: string, username: string, env: Environment, telegramSetupNeeded?: boolean) {
    storeSession(newToken, username, env)
    setToken(newToken)
    setAuthUser(username)
    // Store telegram setup flag so banner persists across page nav
    if (telegramSetupNeeded) {
      try { localStorage.setItem('intellect_telegram_setup_needed', '1') } catch { /* ignore */ }
    } else {
      try { localStorage.removeItem('intellect_telegram_setup_needed') } catch { /* ignore */ }
    }
    // Navigate to health dashboard after login
    if (typeof window !== 'undefined') {
      window.history.replaceState(null, '', '#health')
    }
  }

  function handleLogout() {
    clearSession()
    setToken(null)
    setAuthUser('')
    if (typeof window !== 'undefined') {
      window.history.replaceState(null, '', '/login')
    }
  }

  // ── Hash sync ─────────────────────────────────────────────────────────────
  useEffect(() => {
    if (typeof window === 'undefined') return
    const currentHash = window.location.hash
    const currentPageKey = extractPageKey(currentHash)
    if (currentPageKey !== page) {
      window.history.replaceState(null, '', `#${page}`)
    }
    window.localStorage.setItem(LAST_PAGE_KEY, page)
  }, [page])

  useEffect(() => {
    if (typeof window === 'undefined') return undefined
    const onHashChange = () => {
      const rawHash = window.location.hash.replace(/^#/, '')
      const hashPageKey = extractPageKey(rawHash) as string

      // Handle legacy redirects on hash change
      if (hashPageKey in LEGACY_REDIRECTS) {
        const redirectTarget = LEGACY_REDIRECTS[hashPageKey]
        window.history.replaceState(null, '', `#${redirectTarget}`)
        const redirectPageKey = extractPageKey(redirectTarget) as PageKey
        if (VALID_PAGE_KEYS.has(redirectPageKey)) {
          setPage((current) => (current === redirectPageKey ? current : redirectPageKey))
        }
        return
      }

      if (VALID_PAGE_KEYS.has(hashPageKey as PageKey)) {
        const next = hashPageKey as PageKey
        setPage((current) => (current === next ? current : next))
      }
    }
    window.addEventListener('hashchange', onHashChange)
    return () => window.removeEventListener('hashchange', onHashChange)
  }, [])

  // No login-time "cache warm" here (KIRO-06). The old one fetched
  // portfolio-risk/positions/health with plain fetch + no-store and dropped
  // the bodies, so nothing was cached. A real prefetch would show a
  // login-time snapshot on the first Portfolio visit; the page fetches its
  // own data on mount (~10-35 ms) and polls every 2 s.

  // ── Auth gate — AFTER all hooks (React rules of hooks) ───────────────────
  if (!token) {
    return <LoginPage onLogin={handleLogin} version={currentVersion ?? undefined} />
  }

  return (
    <ModeProvider>
      <AppNavigationContext.Provider value={{ page, setPage }}>
        <div style={{ minHeight: '100vh', background: 'var(--bg-app, #0f172a)' }}>
          <aside
            style={{
              position: 'fixed',
              top: 0,
              left: 0,
              width: 80,
              height: '100vh',
              background: 'linear-gradient(180deg, var(--bg-body-start, #0b1120) 0%, var(--bg-panel-alt, #0a0f1a) 100%)',
              borderRight: '1px solid var(--border-panel, #1e293b)',
              display: 'flex',
              flexDirection: 'column',
              alignItems: 'center',
              padding: '12px 0',
              gap: 4,
              zIndex: 9999,
              overflowY: 'auto',
              fontFamily: "-apple-system, BlinkMacSystemFont, 'Segoe UI', sans-serif",
            }}
          >
            <button
              type="button"
              onClick={() => setPage('health')}
              style={{
                textDecoration: 'none',
                marginBottom: 16,
                textAlign: 'center',
                padding: 8,
                background: 'var(--bg-panel-alt, #0d1525)',
                borderRadius: 10,
                border: '1px solid var(--border-panel, #1e293b)',
                color: 'inherit',
                width: 52,
                cursor: 'pointer',
                opacity: 0.8,
              }}
            >
              <div style={{ display: 'flex', justifyContent: 'center', alignItems: 'center', gap: 2 }}>
                <span style={{ width: 4, height: 14, borderRadius: 2, display: 'inline-block', background: 'var(--accent-green, #22c55e)' }}></span>
                <span style={{ width: 4, height: 14, borderRadius: 2, display: 'inline-block', background: 'var(--accent-red, #ef4444)' }}></span>
              </div>
              <div style={{ fontSize: 7, color: 'var(--text-muted, #64748b)', letterSpacing: 1, marginTop: 4, fontWeight: 600 }}>INTELLECT</div>
            </button>

            {/* Nav items */}
            {NAV_ITEMS.filter(item => !item.hiddenFromNav).map((item) => {
              const isActive = page === item.key
              const isLabs = item.key === 'labs'
              return (
                <button
                  key={item.key}
                  type="button"
                  onClick={() => setPage(item.key)}
                  style={{
                    display: 'flex',
                    flexDirection: 'column',
                    alignItems: 'center',
                    justifyContent: 'center',
                    width: 52,
                    height: isLabs ? 58 : 52,
                    borderRadius: 12,
                    color: isActive ? 'var(--accent-gold, #c9a84c)' : isLabs ? 'var(--accent-gold, #c9a84c)' : 'var(--text-muted, #64748b)',
                    textDecoration: 'none',
                    fontSize: 20,
                    transition: 'all .2s ease',
                    position: 'relative',
                    margin: isLabs ? '4px 0' : '2px 0',
                    background: isActive
                      ? 'color-mix(in srgb, var(--accent-gold, #c9a84c) 12%, transparent)'
                      : isLabs
                        ? 'color-mix(in srgb, var(--accent-gold, #c9a84c) 7%, transparent)'
                        : item.key === 'config'
                          ? 'var(--bg-panel-alt, #151b28)'
                          : 'transparent',
                    border: isActive
                      ? '1px solid color-mix(in srgb, var(--accent-gold, #c9a84c) 25%, transparent)'
                      : isLabs
                        ? '1px solid color-mix(in srgb, var(--accent-gold, #c9a84c) 18%, transparent)'
                        : item.key === 'config'
                          ? '1px solid var(--border-panel, #2d3748)'
                          : '1px solid transparent',
                    boxShadow: isActive
                      ? '0 0 20px color-mix(in srgb, var(--accent-gold, #c9a84c) 8%, transparent)'
                      : 'none',
                    cursor: 'pointer',
                    opacity: isLabs && !isActive ? 0.7 : 1,
                  }}
                >
                  <NavIcon page={item.key} />
                  <span style={{
                    fontSize: 8, marginTop: 2, letterSpacing: '0.3px', opacity: 1,
                    fontWeight: isLabs ? 700 : 500,
                    fontFamily: "-apple-system, BlinkMacSystemFont, 'Segoe UI', sans-serif",
                    color: isActive ? 'var(--accent-gold, #c9a84c)' : isLabs ? 'var(--accent-gold, #c9a84c)' : 'var(--text-muted, #64748b)',
                    lineHeight: 1,
                    maxWidth: 44,
                    overflow: 'hidden',
                    textOverflow: 'ellipsis',
                    whiteSpace: 'nowrap',
                    display: 'block',
                  }}>
                    {item.label}
                  </span>
                  {/* Gold dot badge on Labs to draw attention */}
                  {isLabs && !isActive && (
                    <span style={{
                      position: 'absolute', top: 6, right: 6,
                      width: 6, height: 6, borderRadius: '50%',
                      background: 'var(--accent-gold, #c9a84c)',
                      boxShadow: '0 0 6px var(--accent-gold, #c9a84c)',
                    }} />
                  )}
                </button>
              )
            })}

            {/* System Controls moved to top header */}

            {/* ── Version chip — glows gold when update available ───── */}
            <VersionChip />

            {/* Intellect Stamp — collapsed to tiny dot by default, expands on hover */}
            <div
              title="Product Crafted by Veera · Intellect Finance Lab"
              style={{
                marginTop: 'auto',
                marginBottom: 12,
                flexShrink: 0,
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
                width: 76,
                position: 'relative',
              }}
            >
              <style>{`
                @import url('https://fonts.googleapis.com/css2?family=Dancing+Script:wght@700&display=swap');
                .veera-stamp-dot {
                  width: 10px;
                  height: 10px;
                  border-radius: 50%;
                  background: #c9a84c44;
                  border: 1.5px solid #c9a84c66;
                  cursor: pointer;
                  transition: all 0.25s ease;
                  display: flex;
                  align-items: center;
                  justify-content: center;
                  overflow: hidden;
                }
                .veera-stamp-dot svg {
                  opacity: 0;
                  transform: scale(0.3);
                  transition: opacity 0.3s ease, transform 0.3s ease;
                }
                .veera-stamp-dot:hover {
                  width: 76px;
                  height: 76px;
                  background: transparent;
                  border: none;
                }
                .veera-stamp-dot:hover svg {
                  opacity: 1;
                  transform: scale(1);
                }
              `}</style>
              <div className="veera-stamp-dot">
                <svg viewBox="0 0 200 200" width="76" height="76" xmlns="http://www.w3.org/2000/svg">
                  <defs>
                    <path id="st-top" d="M 18,100 A 82,82 0 0,1 182,100" fill="none" />
                    <path id="st-bot" d="M 26,100 A 74,74 0 0,0 174,100" fill="none" />
                    <filter id="sig-glow" x="-40%" y="-40%" width="180%" height="180%">
                      <feGaussianBlur stdDeviation="2" result="blur" />
                      <feMerge><feMergeNode in="blur" /><feMergeNode in="SourceGraphic" /></feMerge>
                    </filter>
                  </defs>
                  <circle cx="100" cy="100" r="95" fill="none" stroke="#c9a84c" strokeWidth="2" strokeDasharray="4 3" opacity="0.8" />
                  <circle cx="100" cy="100" r="83" fill="none" stroke="#d4af5a" strokeWidth="1.8" opacity="0.9" />
                  <text fontFamily="'Arial Narrow','Arial',sans-serif" fontWeight="800" fontSize="13.5" letterSpacing="3" fill="#e8c96a">
                    <textPath href="#st-top" startOffset="50%" textAnchor="middle">PRODUCT CRAFTED BY</textPath>
                  </text>
                  <text fontFamily="'Arial Narrow','Arial',sans-serif" fontWeight="800" fontSize="12.5" letterSpacing="2.8" fill="#e8c96a">
                    <textPath href="#st-bot" startOffset="50%" textAnchor="middle">INTELLECT FINANCE LAB</textPath>
                  </text>
                  <text x="18"  y="103" fontSize="11" textAnchor="middle" dominantBaseline="central" fill="#e8c96a">★</text>
                  <text x="182" y="103" fontSize="11" textAnchor="middle" dominantBaseline="central" fill="#e8c96a">★</text>
                  <text x="43"  y="47"  fontSize="10" textAnchor="middle" dominantBaseline="central" fill="#e8c96a">★</text>
                  <text x="157" y="47"  fontSize="10" textAnchor="middle" dominantBaseline="central" fill="#e8c96a">★</text>
                  <text x="100" y="23"  fontSize="10" textAnchor="middle" dominantBaseline="central" fill="#e8c96a">★</text>
                  <line x1="70" y1="29" x2="84" y2="29" stroke="#e8c96a" strokeWidth="1.5" opacity="0.7" />
                  <line x1="116" y1="29" x2="130" y2="29" stroke="#e8c96a" strokeWidth="1.5" opacity="0.7" />
                  <text x="100" y="160" fontSize="10" textAnchor="middle" dominantBaseline="central" fill="#e8c96a">★</text>
                  <line x1="70"  y1="160" x2="84"  y2="160" stroke="#e8c96a" strokeWidth="1.5" opacity="0.7" />
                  <line x1="116" y1="160" x2="130" y2="160" stroke="#e8c96a" strokeWidth="1.5" opacity="0.7" />
                  <g filter="url(#sig-glow)">
                    <text
                      x="100" y="108"
                      fontFamily="'Dancing Script', cursive"
                      fontWeight="700"
                      fontSize="46"
                      textAnchor="middle"
                      dominantBaseline="central"
                      fill="#dc2626"
                      transform="rotate(-8, 100, 108)"
                    >Veera</text>
                    <path
                      d="M 42,132 C 70,138 110,136 155,126 C 162,124 165,120 162,117"
                      stroke="#dc2626" strokeWidth="2" fill="none"
                      strokeLinecap="round" opacity="0.85"
                    />
                    <circle cx="162" cy="117" r="2" fill="#dc2626" opacity="0.7" />
                  </g>
                </svg>
              </div>
            </div>
          </aside>

          <main style={{ marginLeft: 80, minHeight: '100vh' }}>
            {/* First-login setup checklist.
                A fresh install has no broker session, so every page is legitimately
                empty — and a user cannot tell that apart from a broken product.
                This states what remains and the exact next action for each item,
                and disappears once setup is complete. It supersedes the
                Telegram-only banner, which covered just one of the steps. */}
            {token && <SetupChecklist onNavigateConfig={() => setPage('config')} />}

            {/* Telegram quick-connect stays available while unenrolled, so the
                user can finish that step without leaving the current page. */}
            {showTelegramBanner && token && (
              <div style={{
                position: 'fixed', top: 0, left: 80, right: 0, zIndex: 100,
                padding: '8px 12px',
                background: 'linear-gradient(180deg, #0b1a2e 0%, #0a1520 100%)',
                borderBottom: '1px solid rgba(34,211,238,0.2)',
              }}>
                <TelegramConnect
                  token={token}
                  compact={true}
                  onConnected={() => {
                    try { localStorage.removeItem('intellect_telegram_setup_needed') } catch { /* ignore */ }
                    setShowTelegramBanner(false)
                  }}
                />
              </div>
            )}
            {/* ── Keep-Alive Pages ──────────────────────────────────────
                 Pages are mounted on first visit and then hidden with CSS
                 (display:none) when inactive. This prevents re-mount lag,
                 re-fetching data, and skeleton flashes on navigation.
                 React Query + WebSockets keep data fresh in background.
                 Pages that have never been visited are not mounted at all
                 (saves memory for pages the user never opens). */}
            {NAV_ITEMS.map((item) => {
              const isActive = item.key === page
              const wasVisited = visitedPages.has(item.key)
              if (!isActive && !wasVisited) return null
              return <KeepAlivePage key={item.key} item={item} isActive={isActive} />
            })}
          </main>
          {/* The container was replaced by an update while this tab stayed open.
              A hidden tab reloads itself; a visible one reloads after a short
              grace period. This banner covers the window in between so the user
              is never silently looking at a previous build's UI. */}
          {!serverReach.reachable && (
            <div
              role="alert"
              style={{
                position: 'fixed', top: 0, left: 96, right: 0, zIndex: 10001,
                padding: '8px 16px',
                background: 'rgba(30, 22, 6, 0.96)',
                borderBottom: '1px solid rgba(245, 158, 11, 0.5)',
                color: '#fbbf24',
                fontSize: '0.8rem',
                fontWeight: 600,
              }}
            >
              ⟳ Connection to Intellect lost — reconnecting…
              {' '}Prices, positions and order status on this page are frozen
              {serverReach.lastOkAt
                ? ` since ${new Date(serverReach.lastOkAt).toLocaleTimeString()}`
                : ''}.
              {' '}This is the page's link to the Intellect server, not the broker.
            </div>
          )}
          {versionUpdated && (
            <div
              role="status"
              aria-live="polite"
              style={{
                position: 'fixed', bottom: 16, left: 96, zIndex: 10000,
                display: 'flex', alignItems: 'center', gap: 12,
                padding: '10px 14px', borderRadius: 10,
                background: 'linear-gradient(135deg, rgba(34,197,94,0.14), rgba(16,185,129,0.10))',
                border: '1px solid rgba(34,197,94,0.4)',
                boxShadow: '0 8px 28px rgba(0,0,0,0.45)',
                fontSize: 12, color: '#e2e8f0',
              }}
            >
              <span aria-hidden="true">⬆</span>
              <span>
                <strong style={{ color: '#4ade80' }}>Updated version running.</strong>{' '}
                Refreshing to load it.
              </span>
              <button
                type="button"
                onClick={reloadForVersion}
                style={{
                  padding: '5px 12px', borderRadius: 6, fontSize: 11, fontWeight: 700,
                  background: 'rgba(34,197,94,0.18)', color: '#4ade80',
                  border: '1px solid rgba(34,197,94,0.45)', cursor: 'pointer',
                }}
              >
                Refresh now
              </button>
            </div>
          )}
          <ToastContainer />
        </div>
      </AppNavigationContext.Provider>
    </ModeProvider>
  )
}
