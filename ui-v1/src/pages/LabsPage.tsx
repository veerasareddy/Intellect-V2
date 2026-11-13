/**
 * LabsPage — Unified Labs hub
 *
 * Groups all simulation / testing tools under one sidebar entry:
 *   • Backtest        — strategy back-testing simulator
 *   • Real Live Sim   — full production pipeline against historical bars
 *   • Wealth Sim      — wealth model simulator
 *   • Tests           — integration test runner
 *
 * Route: #labs
 */

import { useState } from 'react'
import { BacktestSimulatorPage } from './BacktestSimulatorPage'
import { PaperSimPage } from './PaperSimPage'
import { WealthSimulatorPage } from './WealthSimulatorPage'
import { IntegrationTestsPage } from './IntegrationTestsPage'
import { HistoricalDataPage } from './HistoricalDataPage'
import { DiscoveryTab } from './DiscoveryTab'

// ─── Design tokens ────────────────────────────────────────────────────────────
const T = {
  bgDeep:  '#0b1120',
  border:  '#1e293b',
  gold:    '#c9a84c',
  goldDim: '#c9a84c22',
  cyan:    '#22d3ee',
  green:   '#4ade80',
  purple:  '#a78bfa',
  muted:   '#94a3b8',
  dim:     '#64748b',
  font:    "'SF Mono','Fira Code','Consolas',monospace",
}

type LabTab = 'backtest' | 'paper-sim' | 'wealth-sim' | 'tests' | 'history' | 'discovery'

interface TabDef {
  key: LabTab
  label: string
  icon: string
  color: string
}

const TABS: TabDef[] = [
  { key: 'backtest',   label: 'Backtest',      icon: '⬛', color: T.gold },
  { key: 'paper-sim',  label: 'Real Live Sim',  icon: '▶',  color: T.gold },
  { key: 'wealth-sim', label: 'Wealth Sim',     icon: '💰', color: T.cyan },
  { key: 'history',    label: 'History Data',   icon: '📜', color: T.cyan },
  { key: 'discovery',  label: 'Discovery',     icon: '🔬', color: T.green },
  { key: 'tests',      label: 'Tests',          icon: '✏',  color: T.purple },
]

export function LabsPage() {
  const [activeTab, setActiveTab] = useState<LabTab>(() => {
    // Allow external navigation to a specific sub-tab (e.g. from WealthPage)
    const stored = sessionStorage.getItem('labs_tab') as LabTab | null
    if (stored && TABS.some(t => t.key === stored)) {
      sessionStorage.removeItem('labs_tab')
      return stored
    }
    return 'backtest'
  })

  return (
    <div style={{ minHeight: '100vh', background: '#0f172a', fontFamily: T.font }}>
      {/* ── Labs header — matches the standard AppPageHeader style ─────── */}
      <div style={{
        borderBottom: `1px solid ${T.border}`,
        background: 'linear-gradient(140deg,#091422 0%,#0d1a2e 60%,#0b1320 100%)',
        padding: '8px 20px 0',
      }}>
        {/* Page title row */}
        <div style={{ display: 'flex', alignItems: 'center', gap: 10, marginBottom: 6 }}>
          <svg width={14} height={14} viewBox="0 0 24 24" fill="none" stroke={T.gold} strokeWidth={2}>
            <path d="M9 3H15"/>
            <path d="M10 3v6l-4 8a1 1 0 0 0 .9 1.5h10.2a1 1 0 0 0 .9-1.5L14 9V3"/>
            <line x1="8.5" y1="13" x2="15.5" y2="13"/>
          </svg>
          <span style={{ fontSize: 13, fontWeight: 800, color: T.gold, letterSpacing: '1.5px' }}>
            LABS
          </span>
          <span style={{ fontSize: 12, color: '#475569', marginLeft: 4 }}>
            Strategy Research &amp; Simulation
          </span>
        </div>

        {/* Sub-tabs row — same styling as the main top nav */}
        <div style={{ display: 'flex', gap: 2, alignItems: 'center' }}>
          {TABS.map((tab) => {
            const isActive = activeTab === tab.key
            return (
              <button
                key={tab.key}
                type="button"
                onClick={() => setActiveTab(tab.key)}
                style={{
                  display: 'flex', alignItems: 'center', gap: 5,
                  padding: '6px 14px',
                  borderRadius: '6px 6px 0 0',
                  fontSize: 11, fontWeight: isActive ? 700 : 500,
                  cursor: 'pointer', fontFamily: T.font,
                  border: `1px solid ${isActive ? tab.color + '44' : 'transparent'}`,
                  borderBottom: isActive ? `1px solid ${T.bgDeep}` : '1px solid transparent',
                  background: isActive ? `${tab.color}18` : 'transparent',
                  color: isActive ? tab.color : '#64748b',
                  transition: 'all 0.15s ease',
                  marginBottom: isActive ? -1 : 0,
                  position: 'relative' as const,
                }}
              >
                <span style={{ fontSize: 12 }}>{tab.icon}</span>
                {tab.label}
              </button>
            )
          })}
        </div>
      </div>

      {/* ── Tab content ──────────────────────────────────────────────────── */}
      {activeTab === 'backtest'   && <BacktestSimulatorPage />}
      {activeTab === 'paper-sim'  && <PaperSimPage />}
      {activeTab === 'wealth-sim' && <WealthSimulatorPage />}
      {activeTab === 'history'    && <HistoricalDataPage />}
      {activeTab === 'discovery'  && <DiscoveryTab />}
      {activeTab === 'tests'      && <IntegrationTestsPage />}
    </div>
  )
}
