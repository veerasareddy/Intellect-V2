/**
 * Main layout matching legacy trading console.
 * - 72px fixed sidebar
 * - System controls top-right
 * - Dense content area
 */

import { ReactNode } from 'react'
import { ToastContainer } from '../core/Toast'

interface NavItem {
  key: string
  label: string
  icon?: string
}

interface Props {
  navItems: NavItem[]
  activePage: string
  onNavigate: (key: string) => void
  systemControls?: ReactNode
  children: ReactNode
}

export function TradingConsoleLayout({ navItems, activePage, onNavigate, systemControls, children }: Props) {
  return (
    <div style={{ minHeight: '100vh', display: 'grid', gridTemplateColumns: '72px 1fr' }}>
      {/* Sidebar */}
      <aside
        style={{
          background: 'linear-gradient(180deg, var(--bg-body-start, #0b1120) 0%, var(--bg-panel-alt, #0a0f1a) 100%)',
          borderRight: '1px solid var(--border-panel, #1e293b)',
          padding: '14px 10px',
          display: 'flex',
          flexDirection: 'column',
          position: 'fixed',
          top: 0,
          left: 0,
          bottom: 0,
          width: 72,
          zIndex: 50,
        }}
      >
        {/* Brand */}
        <div
          style={{
            textAlign: 'center',
            border: '1px solid var(--border-panel, #2b3647)',
            borderRadius: 12,
            padding: '10px 2px',
            marginBottom: 16,
          }}
        >
          <div style={{ fontSize: 9, letterSpacing: '1.8px', color: 'var(--accent-gold, #c9a84c)', fontWeight: 800 }}>INTELLECT</div>
          <div style={{ fontSize: 8, letterSpacing: '1px', color: 'var(--text-muted, #8ea0b8)', marginTop: 4 }}>FIN LAB</div>
        </div>

        {/* Nav */}
        <nav style={{ display: 'flex', flexDirection: 'column', gap: 8, flex: 1 }}>
          {navItems.map((item) => {
            const isActive = activePage === item.key
            return (
              <button
                key={item.key}
                onClick={() => onNavigate(item.key)}
                style={{
                  writingMode: 'vertical-rl',
                  transform: 'rotate(180deg)',
                  textAlign: 'center',
                  padding: '10px 0',
                  borderRadius: 10,
                  color: isActive ? 'var(--accent-gold, #c9a84c)' : 'var(--text-muted, #8ea0b8)',
                  fontSize: 11,
                  fontWeight: isActive ? 600 : 400,
                  background: isActive ? 'color-mix(in srgb, var(--accent-gold) 14%, transparent)' : 'transparent',
                  border: isActive ? '1px solid color-mix(in srgb, var(--accent-gold) 20%, transparent)' : '1px solid transparent',
                  cursor: 'pointer',
                  fontFamily: 'inherit',
                }}
              >
                {item.label}
              </button>
            )
          })}
        </nav>
      </aside>

      {/* Main */}
      <main style={{ marginLeft: 72, minHeight: '100vh', background: 'var(--bg-app, #0f172a)' }}>
        {/* System controls bar */}
        {systemControls && (
          <div
            style={{
              position: 'fixed',
              top: 0,
              right: 0,
              left: 72,
              height: 40,
              background: 'var(--bg-panel-alt, #0b1120)',
              borderBottom: '1px solid var(--border-panel, #1e293b)',
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'flex-end',
              padding: '0 16px',
              zIndex: 40,
              gap: 12,
            }}
          >
            {systemControls}
          </div>
        )}

        {/* Content */}
        <div style={{ padding: systemControls ? '52px 14px 14px' : '14px' }}>{children}</div>
      </main>

      <ToastContainer />
    </div>
  )
}
