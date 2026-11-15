/**
 * DecisionPanel — Elite-grade micro-dissection panels for each pipeline stage.
 *
 * RULES:
 *   • Never show empty/null fields — if data doesn't exist, hide the row entirely
 *   • Every visible field must provide actionable insight
 *   • Merge redundant panels (buy_submitted + buy_filled = one Order panel)
 */
import { useState } from 'react'
import type { DecisionPanel as DecisionPanelData } from '../../types/tradeStory'
import { RuleChecklist, buildRulesFromArrays } from './RuleChecklist'

const MONO = "'SF Mono', 'Fira Code', Consolas, monospace"

// ── Only renders if value is present ──

function KV({ label, value, color, highlight, mono = true }: {
  label: string; value: string | number | null | undefined; color?: string; highlight?: boolean; mono?: boolean
}) {
  // NEVER render empty/null — this is the key rule
  if (value == null || value === '' || value === '—') return null

  return (
    <div style={{
      display: 'flex', justifyContent: 'space-between', alignItems: 'center',
      padding: '4px 8px', borderRadius: 4,
      background: highlight ? 'rgba(201,168,76,0.04)' : 'transparent',
    }}>
      <span style={{ color: '#7b8ba8', fontSize: 10, fontWeight: 700, letterSpacing: '0.2px' }}>{label}</span>
      <span style={{
        color: color || '#e2e8f0', fontWeight: 700, fontSize: 11,
        fontFamily: mono ? MONO : 'inherit',
      }}>
        {String(value)}
      </span>
    </div>
  )
}

// ── Section Divider ──

function SectionDivider({ label, icon, accent }: { label: string; icon: string; accent: string }) {
  return (
    <div style={{
      display: 'flex', alignItems: 'center', gap: 6,
      marginTop: 8, marginBottom: 6, paddingBottom: 4,
      borderBottom: `1px solid ${accent}22`,
    }}>
      <span style={{ fontSize: 11 }}>{icon}</span>
      <span style={{ fontSize: 9, fontWeight: 800, color: accent, letterSpacing: '1px', textTransform: 'uppercase' }}>
        {label}
      </span>
    </div>
  )
}

// ── Status Badge ──

function StatusBadge({ label, tone }: { label: string; tone: 'pass' | 'fail' | 'warn' | 'info' }) {
  const styles = {
    pass: { bg: 'rgba(34,197,94,0.10)', border: 'rgba(34,197,94,0.30)', color: '#4ade80' },
    fail: { bg: 'rgba(239,68,68,0.10)', border: 'rgba(239,68,68,0.30)', color: '#f87171' },
    warn: { bg: 'rgba(251,191,36,0.10)', border: 'rgba(251,191,36,0.30)', color: '#fbbf24' },
    info: { bg: 'rgba(96,165,250,0.10)', border: 'rgba(96,165,250,0.30)', color: '#60a5fa' },
  }
  const s = styles[tone]
  return (
    <span style={{
      display: 'inline-flex', alignItems: 'center',
      padding: '2px 8px', borderRadius: 5,
      background: s.bg, border: `1px solid ${s.border}`,
      fontSize: 10, fontWeight: 800, color: s.color, letterSpacing: '0.3px',
    }}>
      {label}
    </span>
  )
}

// ══════════════════════════════════════════════════════════════════════════
// ── STRATEGY PANEL
// ══════════════════════════════════════════════════════════════════════════

/** Parse a Veera rule entry — passed entries are plain labels, failed carry "(reason)". */
function parseMoxyEntry(entry: string): { label: string; detail: string } {
  const paren = entry.indexOf('(')
  if (paren === -1) return { label: entry, detail: '' }
  return {
    label: entry.slice(0, paren).trim().replace('MOXY_5M', 'Moxy 5m').replace('MOXY_2M', 'Moxy 2m'),
    detail: entry.slice(paren + 1, entry.lastIndexOf(')') > paren ? entry.lastIndexOf(')') : undefined),
  }
}

function StrategySection({ panel }: { panel: DecisionPanelData }) {
  const rules = buildRulesFromArrays(panel.strategy_rules_passed, panel.strategy_rules_failed)
  const hasRules = rules.length > 0
  const passedCount = rules.filter(r => r.passed).length
  const failedCount = rules.filter(r => !r.passed).length

  const hasMoxy = (panel.veera_moxy_passed && panel.veera_moxy_passed.length > 0)
               || (panel.veera_moxy_failed && panel.veera_moxy_failed.length > 0)

  return (
    <div>
      {panel.strategy_selected && (
        <div style={{ marginBottom: 8 }}>
          <StatusBadge label={`Strategy: ${panel.strategy_selected}`} tone="info" />
        </div>
      )}

      {hasRules ? (
        <>
          <SectionDivider label={`Rules Evaluated (${passedCount}✓ ${failedCount > 0 ? ` ${failedCount}✗` : ''})`} icon="📋" accent="#8b5cf6" />
          <RuleChecklist rules={rules} />
        </>
      ) : (
        <div style={{
          padding: '6px 10px', borderRadius: 6,
          background: 'rgba(34,197,94,0.04)',
          border: '1px solid rgba(34,197,94,0.12)',
          fontSize: 10, color: '#4ade80', fontWeight: 600,
        }}>
          ✓ All strategy conditions satisfied — rapid pass
        </div>
      )}

      {/* Veera Moxy equity decision — shows actual direction readings */}
      {hasMoxy && (
        <>
          <SectionDivider label="Veera Moxy (equity)" icon="〰️" accent="#a78bfa" />
          {(panel.veera_moxy_passed || []).map((entry, i) => {
            const { label } = parseMoxyEntry(entry)
            return (
              <div key={`mp-${i}`} style={{ display: 'flex', alignItems: 'center', gap: 6, padding: '3px 8px' }}>
                <span style={{ color: '#4ade80', fontSize: 12 }}>✓</span>
                <span style={{ color: '#4ade80', fontSize: 10, fontWeight: 700 }}>{label || entry}</span>
                <span style={{ color: '#64748b', fontSize: 10 }}>direction confirmed</span>
              </div>
            )
          })}
          {(panel.veera_moxy_failed || []).map((entry, i) => {
            const { label, detail } = parseMoxyEntry(entry)
            return (
              <div key={`mf-${i}`} style={{ padding: '4px 8px', borderRadius: 4, background: 'rgba(239,68,68,0.06)', marginBottom: 2 }}>
                <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                  <span style={{ color: '#f87171', fontSize: 12 }}>✗</span>
                  <span style={{ color: '#f87171', fontSize: 10, fontWeight: 700 }}>{label || entry}</span>
                  <span style={{ color: '#f87171', fontSize: 9, opacity: 0.8 }}>blocked entry</span>
                </div>
                {detail && (
                  <div style={{ color: '#94a3b8', fontSize: 9, paddingLeft: 18, fontFamily: "'SF Mono', monospace", marginTop: 2 }}>
                    {detail}
                  </div>
                )}
              </div>
            )
          })}
        </>
      )}

      {/* Prefilter results — only show if has real data */}
      {panel.prefilter_results && Object.keys(panel.prefilter_results).length > 0 && (
        <>
          <SectionDivider label="Prefilter Checks" icon="🔍" accent="#60a5fa" />
          {Object.entries(panel.prefilter_results).map(([k, v]) => {
            if (v == null || v === '') return null
            return (
              <KV key={k} label={k.replace(/_/g, ' ').replace(/\b\w/g, c => c.toUpperCase())} value={String(v)} color={String(v).includes('pass') || v === true ? '#4ade80' : '#e2e8f0'} />
            )
          })}
        </>
      )}

      {/* Cooling status — only if has data */}
      {panel.cooling_status && Object.keys(panel.cooling_status).length > 0 && (
        <>
          <SectionDivider label="Cooldown Status" icon="❄️" accent="#22d3ee" />
          {Object.entries(panel.cooling_status).map(([k, v]) => {
            if (v == null || v === '') return null
            return <KV key={k} label={k.replace(/_/g, ' ').replace(/\b\w/g, c => c.toUpperCase())} value={String(v)} />
          })}
        </>
      )}
    </div>
  )
}

// ══════════════════════════════════════════════════════════════════════════
// ── STRATEGY CONFIRMATION PANEL (formerly Hunter Panel — HunterLoop retired)
// ══════════════════════════════════════════════════════════════════════════

function HunterSection({ panel }: { panel: DecisionPanelData }) {
  const hasBadges = panel.hunter_profile || panel.hunter_engine || panel.hunter_mode
  const hasIndicators = panel.hunter_indicators && Object.keys(panel.hunter_indicators).length > 0
  const hasSections = panel.hunter_sections && Object.keys(panel.hunter_sections).length > 0

  return (
    <div>
      {/* Post-HunterLoop: show "Instant Confirmation" unless legacy data present */}
      {!hasBadges && !hasIndicators && !hasSections && (
        <div style={{ fontSize: 11, color: '#22c55e', marginBottom: 6 }}>
          ✅ Strategy confirmed instantly
        </div>
      )}
      {hasBadges && (
        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 8, marginBottom: 8 }}>
          {panel.hunter_engine && <StatusBadge label={`Engine: ${panel.hunter_engine}`} tone="info" />}
          {panel.hunter_profile && <StatusBadge label={`Profile (Legacy): ${panel.hunter_profile}`} tone="info" />}
          {panel.hunter_mode && <StatusBadge label={`Mode (Legacy): ${panel.hunter_mode}`} tone="info" />}
        </div>
      )}

      {panel.hunter_pattern && <KV label="Pattern" value={panel.hunter_pattern} color="#c4b5fd" />}
      {panel.hunter_score != null && (
        <KV label="Confidence Score" value={panel.hunter_score.toFixed(3)} color="#fbbf24" highlight />
      )}

      {hasIndicators && (
        <>
          <SectionDivider label="Indicators" icon="📊" accent="#fbbf24" />
          {Object.entries(panel.hunter_indicators!).map(([k, v]) => {
            if (v == null || v === '') return null
            const label = k.replace(/_/g, ' ').replace(/\b\w/g, c => c.toUpperCase())
            if (typeof v === 'boolean') {
              return <KV key={k} label={label} value={v ? '✓ Passed' : '✗ Failed'} color={v ? '#4ade80' : '#f87171'} />
            }
            return <KV key={k} label={label} value={String(v)} />
          })}
        </>
      )}

      {hasSections && (
        <>
          <SectionDivider label="Section Breakdown" icon="🔬" accent="#c084fc" />
          {Object.entries(panel.hunter_sections!).map(([section, data]) => {
            if (!data || (typeof data === 'object' && Object.keys(data as object).length === 0)) return null
            return (
              <div key={section} style={{ marginBottom: 4 }}>
                <div style={{ fontSize: 9, color: '#8b5cf6', fontWeight: 700, marginBottom: 2, paddingLeft: 4 }}>
                  {section.replace(/_/g, ' ').toUpperCase()}
                </div>
                {typeof data === 'object' && data !== null && Object.entries(data as Record<string, unknown>).map(([k, v]) => {
                  if (v == null || v === '') return null
                  return <KV key={k} label={`  ${k.replace(/_/g, ' ')}`} value={String(v)} />
                })}
              </div>
            )
          })}
        </>
      )}

      {/* If hunter has no badges, no indicators, no sections — show bypass message */}
      {!hasBadges && !hasIndicators && !hasSections && !panel.hunter_pattern && panel.hunter_score == null && (
        <div style={{
          padding: '6px 10px', borderRadius: 6,
          background: 'rgba(251,191,36,0.04)',
          border: '1px solid rgba(251,191,36,0.12)',
          fontSize: 10, color: '#fbbf24', fontWeight: 600,
        }}>
          ⚡ Bypass — HunterLoop skipped, direct entry via rapid flow
        </div>
      )}
    </div>
  )
}

// ══════════════════════════════════════════════════════════════════════════
// ── VOG — VEERA OPTION GATE PANEL
// ══════════════════════════════════════════════════════════════════════════

function VogCheckRow({ label, value, passed }: { label: string; value?: string | number | null; passed: boolean | null }) {
  const color = passed === null ? '#64748b' : passed ? '#4ade80' : '#f87171'
  const icon  = passed === null ? '—' : passed ? '✓' : '✗'
  return (
    <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', padding: '3px 8px' }}>
      <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
        <span style={{ color, fontSize: 11, width: 14, textAlign: 'center' }}>{icon}</span>
        <span style={{ color: '#94a3b8', fontSize: 10, fontWeight: 600 }}>{label}</span>
      </div>
      {value != null && (
        <span style={{ color, fontSize: 10, fontWeight: 700, fontFamily: "'SF Mono', monospace" }}>
          {String(value)}
        </span>
      )}
    </div>
  )
}

function VogSection({ panel }: { panel: DecisionPanelData }) {
  const outcome = panel.vog_outcome
  const isGo    = outcome === 'GO'
  const isNoGo  = outcome === 'NO_GO'
  const isInsuf = outcome === 'INSUFFICIENT_DATA'

  const outcomeColor = isGo ? '#4ade80' : isNoGo ? '#f87171' : '#fbbf24'
  const outcomeLabel = isGo ? '✅ APPROVED — GO' : isNoGo ? '🚫 REJECTED — NO GO' : outcome === 'BYPASSED' ? '⏭ BYPASSED' : '⚠️ INSUFFICIENT DATA'

  const hasEma  = panel.vog_ema8 != null || panel.vog_ema21 != null
  const hasMoxy = panel.vog_moxy_mom_bull != null
  const hasHA   = panel.vog_ha_direction != null
  const hasSma  = panel.vog_sma18_value != null

  return (
    <div>
      {/* Outcome badge */}
      <div style={{
        padding: '6px 10px', borderRadius: 6, marginBottom: 8,
        background: `${outcomeColor}0d`,
        border: `1px solid ${outcomeColor}33`,
        display: 'flex', justifyContent: 'space-between', alignItems: 'center',
      }}>
        <span style={{ color: outcomeColor, fontSize: 11, fontWeight: 800 }}>{outcomeLabel}</span>
        {panel.vog_bar_count != null && (
          <span style={{ color: '#64748b', fontSize: 9 }}>{panel.vog_bar_count} bars evaluated</span>
        )}
      </div>

      {/* Rejection reason */}
      {isNoGo && panel.vog_reason && (
        <div style={{
          padding: '4px 10px', borderRadius: 4, marginBottom: 6,
          background: 'rgba(239,68,68,0.06)', border: '1px solid rgba(239,68,68,0.15)',
          color: '#fca5a5', fontSize: 9, fontFamily: "'SF Mono', monospace",
        }}>
          {panel.vog_reason}
        </div>
      )}

      {/* Moxy on option chart */}
      {hasMoxy && (
        <>
          <SectionDivider label="Option Moxy (price momentum)" icon="〰️" accent="#a78bfa" />
          <div style={{ background: 'rgba(167,139,250,0.04)', borderRadius: 6, padding: '4px 0', marginBottom: 4 }}>
            <VogCheckRow label="Fast > Slow (blue > yellow)" value={panel.vog_moxy_mom_bull ? 'BULL' : 'BEAR'} passed={panel.vog_moxy_mom_bull ?? null} />
            {panel.vog_moxy_accel_up != null && (
              <VogCheckRow label="Histogram growing (accel)" value={panel.vog_moxy_accel_up ? 'UP' : 'DOWN'} passed={panel.vog_moxy_accel_up} />
            )}
          </div>
        </>
      )}

      {/* EMA fan on option chart */}
      {(hasEma || panel.vog_ema_fan_aligned != null) && (
        <>
          <SectionDivider label="EMA Fan (option chart)" icon="📐" accent="#22d3ee" />
          <div style={{ background: 'rgba(34,211,238,0.03)', borderRadius: 6, padding: '4px 0', marginBottom: 4 }}>
            {panel.vog_ema_fan_aligned != null && (
              <VogCheckRow label="8 > 21 > 50 aligned" passed={panel.vog_ema_fan_aligned} />
            )}
            {panel.vog_ema8 != null  && <VogCheckRow label="EMA 8"  value={panel.vog_ema8.toFixed(2)}  passed={null} />}
            {panel.vog_ema21 != null && <VogCheckRow label="EMA 21" value={panel.vog_ema21.toFixed(2)} passed={null} />}
            {panel.vog_ema50 != null && <VogCheckRow label="EMA 50" value={panel.vog_ema50.toFixed(2)} passed={null} />}
          </div>
        </>
      )}

      {/* HA + SMA */}
      {(hasHA || hasSma) && (
        <>
          <SectionDivider label="HA + SMA18 (option chart)" icon="🕯" accent="#60a5fa" />
          <div style={{ background: 'rgba(96,165,250,0.03)', borderRadius: 6, padding: '4px 0' }}>
            {hasHA  && <VogCheckRow label="HA candle direction" value={panel.vog_ha_direction || '—'} passed={isGo ? true : isNoGo ? null : null} />}
            {hasSma && <VogCheckRow label="SMA 18" value={panel.vog_sma18_value!.toFixed(2)} passed={null} />}
          </div>
        </>
      )}

      {/* Pass with no detail — approve message */}
      {isGo && !hasMoxy && !hasEma && !hasHA && (
        <div style={{ padding: '6px 10px', borderRadius: 6, background: 'rgba(34,197,94,0.04)', border: '1px solid rgba(34,197,94,0.12)', fontSize: 10, color: '#4ade80', fontWeight: 600 }}>
          ✓ Option chart conditions met
        </div>
      )}
    </div>
  )
}

// ══════════════════════════════════════════════════════════════════════════
// ── OPTION SELECTION PANEL
// ══════════════════════════════════════════════════════════════════════════

function OptionSection({ panel }: { panel: DecisionPanelData }) {
  const hasStrikeData = panel.strike_price != null || panel.actual_delta != null
  const hasQuality = panel.data_freshness_ms != null || (panel.recenter_attempts != null && panel.recenter_attempts > 0)

  if (!hasStrikeData && !hasQuality) {
    return (
      <div style={{ padding: '6px 10px', borderRadius: 6, background: 'rgba(34,211,238,0.04)', border: '1px solid rgba(34,211,238,0.12)', fontSize: 10, color: '#22d3ee', fontWeight: 600 }}>
        ✓ Option selected via delta strike picker
      </div>
    )
  }

  return (
    <div>
      {hasStrikeData && (
        <>
          <SectionDivider label="Strike Selection" icon="🎯" accent="#22d3ee" />
          <div style={{
            display: 'grid', gridTemplateColumns: '1fr 1fr', gap: '2px 16px',
            padding: '6px 8px', borderRadius: 6,
            background: 'rgba(34,211,238,0.03)',
            border: '1px solid rgba(34,211,238,0.08)',
            marginBottom: 8,
          }}>
            {panel.strike_price != null && <KV label="Strike" value={panel.strike_price.toFixed(1)} color="#22d3ee" />}
            {panel.strike_distance_from_atm != null && <KV label="ATM Distance" value={`${panel.strike_distance_from_atm.toFixed(1)} pts`} />}
            {panel.target_delta != null && <KV label="Target Δ" value={panel.target_delta.toFixed(3)} color="#fbbf24" />}
            {panel.actual_delta != null && (
              <KV label="Actual Δ" value={panel.actual_delta.toFixed(4)} color={
                panel.target_delta
                  ? Math.abs(panel.actual_delta - panel.target_delta) < 0.05 ? '#4ade80' : '#f87171'
                  : '#e2e8f0'
              } />
            )}
          </div>
        </>
      )}

      {hasQuality && (
        <>
          <SectionDivider label="Data Quality" icon="📡" accent="#60a5fa" />
          {panel.data_freshness_ms != null && (
            <KV label="Data Freshness" value={`${panel.data_freshness_ms.toFixed(0)}ms`} color={
              panel.data_freshness_ms < 500 ? '#4ade80' : panel.data_freshness_ms < 2000 ? '#fbbf24' : '#f87171'
            } />
          )}
          {panel.recenter_attempts != null && panel.recenter_attempts > 0 && (
            <KV label="Recenter Attempts" value={panel.recenter_attempts} color="#fbbf24" />
          )}
        </>
      )}
    </div>
  )
}

// ══════════════════════════════════════════════════════════════════════════
// ── WEALTH / SIZING PANEL
// ══════════════════════════════════════════════════════════════════════════

function WealthSection({ panel }: { panel: DecisionPanelData }) {
  const hasCapital = panel.wealth_model || panel.available_capital != null || panel.contracts != null || panel.allocation_pct != null
  const hasExit = panel.target_price != null || panel.stop_price != null

  if (!hasCapital && !hasExit) {
    return (
      <div style={{ padding: '6px 10px', borderRadius: 6, background: 'rgba(201,168,76,0.04)', border: '1px solid rgba(201,168,76,0.12)', fontSize: 10, color: '#c9a84c', fontWeight: 600 }}>
        ✓ Position sized by wealth model
      </div>
    )
  }

  return (
    <div>
      {hasCapital && (
        <>
          <SectionDivider label="Capital & Sizing" icon="💰" accent="#c9a84c" />
          <div style={{
            padding: '6px 8px', borderRadius: 6,
            background: 'rgba(201,168,76,0.03)',
            border: '1px solid rgba(201,168,76,0.10)',
            marginBottom: 8,
          }}>
            <KV label="Wealth Model" value={panel.wealth_model} color="#c084fc" />
            {panel.available_capital != null && (
              <KV label="Available Capital" value={`$${panel.available_capital.toLocaleString('en-US', { maximumFractionDigits: 0 })}`} color="#60a5fa" />
            )}
            {panel.contracts != null && (
              <KV label="Contracts Sized" value={panel.contracts} color="#22d3ee" highlight />
            )}
            {panel.allocation_pct != null && panel.allocation_pct > 0 && (
              <KV label="Allocation" value={`${panel.allocation_pct.toFixed(1)}%`} color="#c9a84c" />
            )}
          </div>
        </>
      )}

      {hasExit && (
        <>
          <SectionDivider label="Exit Plan" icon="🎯" accent="#4ade80" />
          {panel.target_price != null && <KV label="Target Price" value={`$${panel.target_price.toFixed(2)}`} color="#4ade80" />}
          {panel.stop_price != null && <KV label="Stop Price" value={`$${panel.stop_price.toFixed(2)}`} color="#f87171" />}
          {panel.target_price != null && panel.stop_price != null && panel.stop_price > 0 && (
            <KV label="Risk:Reward" value={`1:${((panel.target_price - panel.stop_price) / panel.stop_price).toFixed(1)}`} color="#fbbf24" />
          )}
        </>
      )}
    </div>
  )
}

// ══════════════════════════════════════════════════════════════════════════
// ── ORDER EXECUTION PANEL
// ══════════════════════════════════════════════════════════════════════════

function OrderSection({ panel }: { panel: DecisionPanelData }) {
  const hasPrice = panel.limit_price != null || panel.fill_price != null
  const hasMarket = panel.market_snapshot && Object.keys(panel.market_snapshot).filter(k => panel.market_snapshot![k] != null && panel.market_snapshot![k] !== '').length > 0

  if (!hasPrice && !hasMarket) {
    return (
      <div style={{ padding: '6px 10px', borderRadius: 6, background: 'rgba(74,222,128,0.04)', border: '1px solid rgba(74,222,128,0.12)', fontSize: 10, color: '#4ade80', fontWeight: 600 }}>
        ✓ Order executed
      </div>
    )
  }

  const slippageColor = panel.slippage != null
    ? (Math.abs(panel.slippage) < 0.005 ? '#4ade80' : Math.abs(panel.slippage) < 0.05 ? '#fbbf24' : '#f87171')
    : undefined

  return (
    <div>
      {hasPrice && (
        <>
          <SectionDivider label="Order Execution" icon="⚡" accent="#c9a84c" />
          <div style={{
            display: 'grid', gridTemplateColumns: '1fr 1fr', gap: '2px 16px',
            padding: '6px 8px', borderRadius: 6,
            background: 'rgba(201,168,76,0.03)',
            border: '1px solid rgba(201,168,76,0.10)',
            marginBottom: 8,
          }}>
            {panel.limit_price != null && <KV label="Limit Price" value={`$${panel.limit_price.toFixed(2)}`} color="#e2e8f0" />}
            {panel.fill_price != null && <KV label="Fill Price" value={`$${panel.fill_price.toFixed(2)}`} color="#4ade80" />}
            {panel.limit_price != null && panel.fill_price != null && panel.slippage != null && (
              <KV label="Slippage" value={`${panel.slippage >= 0 ? '+' : ''}$${panel.slippage.toFixed(4)}`} color={slippageColor} />
            )}
            {panel.retry_count != null && panel.retry_count > 0 && (
              <KV label="Retries" value={panel.retry_count} color="#fbbf24" />
            )}
          </div>
        </>
      )}

      {hasMarket && (
        <>
          <SectionDivider label="Market Snapshot at Order" icon="📊" accent="#60a5fa" />
          {Object.entries(panel.market_snapshot!).map(([k, v]) => {
            if (v == null || v === '') return null
            const label = k.replace(/_/g, ' ').replace(/\b\w/g, c => c.toUpperCase())
            const isPrice = k.includes('price') || k.includes('bid') || k.includes('ask')
            return <KV key={k} label={label} value={isPrice && typeof v === 'number' ? `$${v.toFixed(2)}` : String(v)} />
          })}
        </>
      )}
    </div>
  )
}

// ══════════════════════════════════════════════════════════════════════════
// ── PANEL CONTENT ROUTER
// ══════════════════════════════════════════════════════════════════════════

function PanelContent({ panel }: { panel: DecisionPanelData }) {
  if (panel.no_data_message) {
    return (
      <div style={{ color: '#475569', fontSize: 10, fontStyle: 'italic', padding: '4px 0' }}>
        {panel.no_data_message}
      </div>
    )
  }

  const stage = panel.stage.toLowerCase()
  if (stage.includes('strategy')) return <StrategySection panel={panel} />
  if (stage.includes('hunter')) return <HunterSection panel={panel} />
  if (stage.includes('gateway')) return <VogSection panel={panel} />
  if (stage.includes('option')) return <OptionSection panel={panel} />
  if (stage.includes('wealth') || stage.includes('sizing')) return <WealthSection panel={panel} />
  if (stage.includes('buy') || stage.includes('order') || stage.includes('submit') || stage.includes('fill')) return <OrderSection panel={panel} />

  return <div style={{ color: '#475569', fontSize: 10, fontStyle: 'italic' }}>No detailed analytics for this stage</div>
}

// ══════════════════════════════════════════════════════════════════════════
// ── PANEL CARD
// ══════════════════════════════════════════════════════════════════════════

const STAGE_COLORS: Record<string, string> = {
  strategy: '#8b5cf6',
  hunter: '#fbbf24',
  gateway: '#a78bfa',   // VOG — purple/violet to distinguish from option selection
  option: '#22d3ee',
  wealth: '#c9a84c',
  sizing: '#c9a84c',
  buy: '#4ade80',
  order: '#4ade80',
  submit: '#4ade80',
  fill: '#4ade80',
}

function getStageColor(stage: string): string {
  const s = stage.toLowerCase()
  for (const [key, color] of Object.entries(STAGE_COLORS)) {
    if (s.includes(key)) return color
  }
  return '#94a3b8'
}

const STAGE_ICONS: Record<string, string> = {
  strategy: '🧠',
  hunter: '🏹',
  gateway: '🔬',  // VOG
  option: '🎯',
  wealth: '💰',
  sizing: '💰',
  buy: '⚡',
  order: '⚡',
  submit: '📤',
  fill: '✅',
}

function getStageIcon(stage: string): string {
  const s = stage.toLowerCase()
  for (const [key, icon] of Object.entries(STAGE_ICONS)) {
    if (s.includes(key)) return icon
  }
  return '📋'
}

/** Check if a panel has any meaningful data to display */
function panelHasData(panel: DecisionPanelData): boolean {
  // Strategy always has value (even if just "rapid pass")
  const stage = panel.stage.toLowerCase()
  if (stage.includes('strategy')) return true
  if (stage.includes('hunter')) return true

  // VOG — always has meaningful content
  if (stage.includes('gateway')) return true

  // Option — need at least strike or delta
  if (stage.includes('option')) {
    return panel.strike_price != null || panel.actual_delta != null || panel.data_freshness_ms != null
  }

  // Wealth — need at least one sizing field
  if (stage.includes('wealth') || stage.includes('sizing')) {
    return panel.wealth_model != null || panel.available_capital != null || panel.contracts != null || panel.target_price != null || panel.stop_price != null
  }

  // Order — need limit or fill
  if (stage.includes('buy') || stage.includes('order') || stage.includes('submit') || stage.includes('fill')) {
    return panel.limit_price != null || panel.fill_price != null || (panel.market_snapshot != null && Object.keys(panel.market_snapshot).length > 0)
  }

  return !panel.no_data_message
}

export function DecisionPanelCard({ panel, defaultOpen = true }: { panel: DecisionPanelData; defaultOpen?: boolean }) {
  const [open, setOpen] = useState(defaultOpen)
  const stageColor = getStageColor(panel.stage)
  const stageIcon = getStageIcon(panel.stage)

  return (
    <div style={{
      borderRadius: 10, overflow: 'hidden',
      border: `1px solid ${stageColor}20`,
      background: 'rgba(15,23,42,0.5)',
      marginBottom: 8,
      borderLeft: `3px solid ${stageColor}66`,
    }}>
      <button
        type="button"
        onClick={() => setOpen(!open)}
        style={{
          width: '100%', display: 'flex', justifyContent: 'space-between',
          alignItems: 'center', padding: '8px 12px', cursor: 'pointer',
          background: `linear-gradient(90deg, ${stageColor}08, transparent)`,
          border: 'none', color: '#cbd5e1',
          fontSize: 11, fontWeight: 700, fontFamily: MONO,
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
          <span style={{ fontSize: 13 }}>{stageIcon}</span>
          <span style={{ color: stageColor, fontWeight: 800, letterSpacing: '0.3px' }}>{panel.stage_label}</span>
        </div>
        <span style={{ color: '#475569', fontSize: 11, fontWeight: 800 }}>{open ? '▾' : '▸'}</span>
      </button>
      {open && (
        <div style={{ padding: '6px 12px 12px', borderTop: `1px solid ${stageColor}15` }}>
          <PanelContent panel={panel} />
        </div>
      )}
    </div>
  )
}

export function DecisionPanelList({ panels }: { panels: DecisionPanelData[] }) {
  if (!panels.length) return null

  // Filter out panels with no meaningful data (e.g. buy_filled that just repeats buy_submitted)
  const meaningful = panels.filter(p => panelHasData(p))

  // Deduplicate: if buy_submitted and buy_filled both exist with same fill_price,
  // keep only the one with more data
  const deduped: DecisionPanelData[] = []
  const seen = new Set<string>()

  for (const p of meaningful) {
    const stage = p.stage.toLowerCase()
    // Merge buy_submitted + buy_filled into one
    if (stage.includes('buy') && stage.includes('fill')) {
      const existing = deduped.find(d => d.stage.toLowerCase().includes('buy') && d.stage.toLowerCase().includes('submit'))
      if (existing) {
        // Merge fill data into submitted panel
        if (p.fill_price != null && existing.fill_price == null) {
          existing.fill_price = p.fill_price
        }
        if (p.slippage != null && existing.slippage == null) {
          existing.slippage = p.slippage
        }
        continue // skip adding separate buy_filled
      }
    }

    const key = `${stage}-${p.limit_price}-${p.fill_price}`
    if (seen.has(key)) continue
    seen.add(key)
    deduped.push(p)
  }

  return (
    <div>
      {deduped.map((p, i) => (
        <DecisionPanelCard
          key={`${p.stage}-${i}`}
          panel={p}
          defaultOpen={true}
        />
      ))}
    </div>
  )
}
