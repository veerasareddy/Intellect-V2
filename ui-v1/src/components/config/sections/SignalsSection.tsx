/**
 * Signals Section — Tabbed wrapper for Signal Cooling + Signal Pool.
 *
 * This is the single entry point rendered when the user navigates to
 * "Signals" in the sidebar. It owns the internal sub-tab state so
 * both the cooling page and pool page share the same left-nav slot.
 */

import { useState } from 'react'
import { SignalCoolingSection } from './SignalCoolingSection'
import { SignalPoolSection } from './SignalPoolSection'
import type { ConfigSectionProps } from './types'

type SignalTab = 'cooling' | 'pool'

export function SignalsSection({
  env,
  showToast,
}: Omit<ConfigSectionProps, 'onConfigChanged'> & Partial<Pick<ConfigSectionProps, 'onConfigChanged'>>) {
  const [tab, setTab] = useState<SignalTab>('cooling')

  return (
    <div className="sigs-root">
      {/* ── Sub-tab bar ─────────────────────────────────────── */}
      <div className="sigs-tabs">
        <button
          className={`sigs-tab ${tab === 'cooling' ? 'sigs-tab-on' : ''}`}
          onClick={() => setTab('cooling')}
        >
          <span className="sigs-tab-icon">❄️</span>
          <span className="sigs-tab-label">Signal Cooling</span>
          <span className="sigs-tab-desc">Post-trade locks preventing re-entry</span>
        </button>
        <button
          className={`sigs-tab ${tab === 'pool' ? 'sigs-tab-on' : ''}`}
          onClick={() => setTab('pool')}
        >
          <span className="sigs-tab-icon">📶</span>
          <span className="sigs-tab-label">Signal Pool</span>
          <span className="sigs-tab-desc">Live scanner output feeding the engine</span>
        </button>
      </div>

      {/* ── Tab content ─────────────────────────────────────── */}
      <div className="sigs-body">
        {tab === 'cooling' && (
          <SignalCoolingSection env={env} showToast={showToast} />
        )}
        {tab === 'pool' && (
          <SignalPoolSection />
        )}
      </div>
    </div>
  )
}
