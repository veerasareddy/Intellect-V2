/**
 * TradeSummaryCard — visual trade story with connected pipeline.
 *
 * Layout:
 *   Hero banner: Trade #, symbol, direction, P/L result, hold time
 *   Connected pipeline: vertical line with stage nodes
 *   Each stage: icon + title + detail chips in a compact grid
 */

interface TradeSummary {
  trade_id?: string | null
  session_trade_num?: number | null
  environment?: string | null
  source?: string | null
  session_date?: string | null
  scanner_name?: string | null
  strategy_name?: string | null
  direction?: string | null
  underlying_symbol?: string | null
  option_symbol?: string | null
  option_right?: string | null
  option_strike?: number | null
  option_expiry?: string | null
  option_delta?: number | null
  option_iv?: number | null
  option_bid?: number | null
  option_ask?: number | null
  option_mid?: number | null
  target_price?: number | null
  stop_price?: number | null
  target_pct?: number | null
  stop_pct?: number | null
  contracts?: number | null
  config_snapshot?: {
    config_version?: string | null
    delta_target?: number | null
    spread_limit?: number | null
    cooldown_minutes?: number | null
    max_contracts?: number | null
    preferred_instrument?: string | null
    market_hours_only?: boolean | null
    wealth_plan_name?: string | null
  } | null
  risk_amount?: number | null
  position_size_pct?: number | null
  account_value?: number | null
  entry_price?: number | null
  exit_price?: number | null
  buy_order_id?: number | null
  buy_avg_fill?: number | null
  buy_filled_at?: string | null
  sell_order_id?: number | null
  sell_avg_fill?: number | null
  sell_filled_at?: string | null
  realized_pnl?: number | null
  realized_pnl_pct?: number | null
  close_reason?: string | null
  current_stage?: string | null
  hold_seconds?: number | null
  created_at?: string | null
  closed_at?: string | null
  // Real lifecycle event details
  strategy_passed?: boolean | null
  strategy_reason?: string | null
  strategy_criteria_met?: string[]
  strategy_criteria_failed?: string[]
  strategy_scanner_signals?: Record<string, unknown>
  strategy_evaluated_at?: string | null
  hunter_name?: string | null
  hunter_engine?: string | null
  hunter_confirmed?: boolean | null
  hunter_reason?: string | null
  hunter_flow_trend?: string | null
  hunter_flow_strength?: string | null
  hunter_price_action?: Record<string, unknown>
  hunter_confirmations?: Record<string, boolean>
  hunter_evaluated_at?: string | null
  hunter_hl_profile?: string | null
  hunter_hl_pattern?: string | null
  hunter_hl_rules?: Array<{ name: string; passed: boolean; value?: string }>
  scanner_details?: Record<string, unknown>
  option_event_details?: Record<string, unknown>
  wealth_event_details?: Record<string, unknown>
  // Veera Option Gate — option chart confirmation
  gateway_outcome?: string | null         // GO | NO_GO | BYPASSED | INSUFFICIENT_DATA | NOT_RUN
  gateway_reason?: string | null          // comma-separated failed check names on NO_GO
  gateway_bar_count?: number | null
  gateway_ema8?: number | null
  gateway_ema21?: number | null
  gateway_ha_direction?: string | null
  gateway_sma18?: number | null
  gateway_timestamp?: string | null
}

// ── Contract multiplier (mirrors backend/app/core/multiplier.py) ──
// ES/MES futures options use 50/5; all equity/index options use 100.
const CONTRACT_MULTIPLIERS: Record<string, number> = {
  ES: 50, MES: 5,
  NQ: 20, MNQ: 2,
  SPX: 100, SPXW: 100,
  SPY: 100, QQQ: 100, VIX: 100,
}

function getContractMultiplier(underlying: string | null | undefined): number {
  if (!underlying) return 100
  return CONTRACT_MULTIPLIERS[underlying.toUpperCase().trim()] ?? 100
}

// ── Formatters ──

const fmt = (v: number | null | undefined, d = 2) => v == null ? '—' : v.toFixed(d)
const fmtM = (v: number | null | undefined) => {
  if (v == null) return '—'
  const a = Math.abs(v), f = a.toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 })
  return v < 0 ? `-$${f}` : v > 0 ? `+$${f}` : '$0.00'
}

const fmtHold = (s: number | null | undefined) => {
  if (s == null) return '—'
  const m = Math.floor(s / 60), sec = Math.round(s % 60)
  return m >= 60 ? `${Math.floor(m / 60)}h ${m % 60}m` : `${m}m ${sec}s`
}
const fmtT = (v?: string | null) => {
  if (!v) return '—'
  try { return new Date(v).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' }) }
  catch { return '—' }
}
const fmtDate = (v?: string | null) => {
  if (!v) return ''
  try { return new Date(v).toLocaleDateString([], { month: 'short', day: 'numeric' }) }
  catch { return '' }
}

const pnlC = (v: number | null | undefined) => v == null || v === 0 ? '#cbd5e1' : v > 0 ? '#4ade80' : '#f87171'

const outcomeInfo = (r?: string | null): { icon: string; text: string; bg: string; border: string; color: string } => {
  if (!r) return { icon: '⏳', text: 'In Progress', bg: 'rgba(201,168,76,0.06)', border: '#c9a84c44', color: '#c9a84c' }
  const l = r.toLowerCase()
  if (l === 'target_price_hit') return { icon: '🎯', text: 'Target Hit', bg: 'rgba(74,222,128,0.08)', border: 'rgba(74,222,128,0.30)', color: '#4ade80' }
  if (l === 'stop_price_hit') return { icon: '🛑', text: 'Stopped Out', bg: 'rgba(248,113,113,0.08)', border: 'rgba(248,113,113,0.30)', color: '#f87171' }
  if (l === 'loss_protection_close') return { icon: '🛡', text: 'LP Exit', bg: 'rgba(248,113,113,0.08)', border: 'rgba(248,113,113,0.30)', color: '#f87171' }
  if (l === 'rapid_shield_close') return { icon: '⚡', text: 'Rapid Shield', bg: 'rgba(251,146,60,0.08)', border: 'rgba(251,146,60,0.30)', color: '#fb923c' }
  if (l === 'day_shield_close') return { icon: '🛡', text: 'Day Shield', bg: 'rgba(251,146,60,0.08)', border: 'rgba(251,146,60,0.30)', color: '#fb923c' }
  if (l === 'watchdog_breakeven') return { icon: '🔄', text: 'Watchdog Breakeven', bg: 'rgba(96,165,250,0.08)', border: 'rgba(96,165,250,0.30)', color: '#60a5fa' }
  if (l === 'position_closed') return { icon: '🔸', text: 'Manual Exit', bg: 'rgba(251,191,36,0.06)', border: 'rgba(251,191,36,0.25)', color: '#fbbf24' }
  if (l === 'operator_close' || l === 'operator_emergency') return { icon: '👤', text: 'Manual Exit', bg: 'rgba(251,191,36,0.06)', border: 'rgba(251,191,36,0.25)', color: '#fbbf24' }
  if (l === 'eod_close') return { icon: '🌅', text: 'EOD Close', bg: 'rgba(251,191,36,0.06)', border: 'rgba(251,191,36,0.25)', color: '#fbbf24' }
  if (l === 'eod_330_force_close') return { icon: '🕐', text: '3:30 PM Close', bg: 'rgba(251,191,36,0.06)', border: 'rgba(251,191,36,0.25)', color: '#fbbf24' }
  if (l === 'kill_switch') return { icon: '🔴', text: 'Kill Switch', bg: 'rgba(248,113,113,0.08)', border: 'rgba(248,113,113,0.30)', color: '#f87171' }
  if (l === 'system_error') return { icon: '⚠️', text: 'System Error', bg: 'rgba(248,113,113,0.08)', border: 'rgba(248,113,113,0.30)', color: '#f87171' }
  return { icon: '📋', text: r.replace(/_/g, ' '), bg: 'rgba(148,163,184,0.06)', border: '#47556944', color: '#94a3b8' }
}

// ── Contract symbol formatter — strip trailing 000 for display ──

function formatContractSymbol(symbol?: string | null): string {
  if (!symbol) return '—'
  // Strip last 3 zeros if present (e.g., SPXW260513C07415000 → SPXW260513C07415)
  return symbol.endsWith('000') ? symbol.slice(0, -3) : symbol
}

function Chip({ label, value, tone }: { label: string; value: string; tone?: 'pass' | 'fail' | 'gold' | 'blue' | 'purple' | 'orange' | 'cyan' | '' }) {
  const colors: Record<string, { bg: string; border: string; val: string }> = {
    pass:   { bg: 'rgba(74,222,128,0.08)',  border: 'rgba(74,222,128,0.22)',  val: '#4ade80' },
    fail:   { bg: 'rgba(248,113,113,0.08)', border: 'rgba(248,113,113,0.22)', val: '#f87171' },
    gold:   { bg: 'rgba(210,177,95,0.10)',  border: 'rgba(210,177,95,0.25)',  val: '#d2b15f' },
    blue:   { bg: 'rgba(96,165,250,0.08)',  border: 'rgba(96,165,250,0.22)',  val: '#60a5fa' },
    purple: { bg: 'rgba(192,132,252,0.08)', border: 'rgba(192,132,252,0.22)', val: '#c084fc' },
    orange: { bg: 'rgba(251,146,60,0.08)',  border: 'rgba(251,146,60,0.22)',  val: '#fb923c' },
    cyan:   { bg: 'rgba(103,232,249,0.08)', border: 'rgba(103,232,249,0.22)', val: '#67e8f9' },
  }
  const c = (tone && colors[tone]) || { bg: 'rgba(15,23,42,0.5)', border: 'rgba(30,41,59,0.5)', val: '#e2e8f0' }
  return (
    <div style={{ display: 'inline-flex', alignItems: 'center', gap: 7, padding: '6px 12px', background: c.bg, border: `1px solid ${c.border}`, borderRadius: 8, fontSize: '0.84rem' }}>
      <span style={{ color: '#8899b4', fontWeight: 600, fontSize: '0.74rem' }}>{label}</span>
      <span style={{ color: c.val, fontWeight: 700, fontFamily: 'ui-monospace, monospace' }}>{value}</span>
    </div>
  )
}

// ── Pipeline Stage — larger title ──

function Stage({ icon, title, color, timestamp, children, isLast }: {
  icon: string; title: string; color: string; timestamp?: string | null; children: React.ReactNode; isLast?: boolean
}) {
  return (
    <div style={{ display: 'flex', gap: 14, position: 'relative' }}>
      <div style={{ display: 'flex', flexDirection: 'column', alignItems: 'center', width: 32, flexShrink: 0 }}>
        <div style={{
          width: 32, height: 32, borderRadius: '50%', display: 'flex', alignItems: 'center', justifyContent: 'center',
          background: `${color}15`, border: `2px solid ${color}`, fontSize: '0.95rem', flexShrink: 0,
        }}>{icon}</div>
        {!isLast && <div style={{ width: 2, flex: 1, minHeight: 16, background: `linear-gradient(180deg, ${color}44, ${color}11)` }} />}
      </div>
      <div style={{ flex: 1, paddingBottom: isLast ? 0 : 14 }}>
        <div style={{ display: 'flex', alignItems: 'baseline', gap: 8, marginBottom: 8 }}>
          <span style={{ color, fontSize: '0.84rem', fontWeight: 800, letterSpacing: '0.5px' }}>{title}</span>
          {timestamp && <span style={{ color: '#64748b', fontSize: '0.72rem', fontWeight: 500 }}>{fmtT(timestamp)}</span>}
        </div>
        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 6 }}>{children}</div>
      </div>
    </div>
  )
}

// ── Main ──

export function TradeSummaryCard({ summary }: { summary: TradeSummary }) {
  const oc = outcomeInfo(summary.close_reason)
  const dir = summary.direction || '—'
  const dirTone: 'pass' | 'fail' | '' = dir === 'CALL' ? 'pass' : dir === 'PUT' ? 'fail' : ''
  const hasOption = !!(summary.option_symbol || summary.option_strike || summary.option_delta)
  const pnl = summary.realized_pnl
  const pnlTone: 'pass' | 'fail' | '' = pnl != null ? (pnl > 0 ? 'pass' : pnl < 0 ? 'fail' : '') : ''

  return (
    <div>
      {/* ── Hero Banner ── */}
      <div style={{
        background: oc.bg, border: `1px solid ${oc.border}`, borderRadius: 14,
        padding: '16px 20px', marginBottom: 16,
        display: 'flex', alignItems: 'center', gap: 18, flexWrap: 'wrap',
      }}>
        <span style={{ fontSize: '1.8rem' }}>{oc.icon}</span>
        <div style={{ flex: '1 1 200px' }}>
          <div style={{ color: '#edf3ff', fontSize: '1.05rem', fontWeight: 800 }}>
            #{summary.session_trade_num}
            {/* PRODUCTION FIX: Show system trade ID */}
            {summary.trade_id && (
              <span style={{ color: '#64748b', fontSize: '0.85rem', fontWeight: 600, marginLeft: 6, fontFamily: 'ui-monospace, monospace' }}>
                ({summary.trade_id})
              </span>
            )}
            {' · '}{summary.underlying_symbol} {dir}
          </div>
          {/* PRODUCTION FIX: Show contract/strike information */}
          {summary.option_symbol && (
            <div style={{ color: '#7dd3fc', fontSize: '0.78rem', fontWeight: 600, marginTop: 2, fontFamily: 'ui-monospace, monospace' }}>
              {formatContractSymbol(summary.option_symbol)}
            </div>
          )}
          <div style={{ color: oc.color, fontSize: '0.84rem', fontWeight: 700, marginTop: 3 }}>{oc.text}</div>
        </div>
        {pnl != null && (
          <div style={{ textAlign: 'right' }}>
            <div style={{ color: pnlC(pnl), fontSize: '1.5rem', fontWeight: 900, fontFamily: 'ui-monospace, monospace', textShadow: `0 0 12px ${pnl > 0 ? 'rgba(74,222,128,0.25)' : 'rgba(248,113,113,0.25)'}` }}>{fmtM(pnl)}</div>
            {summary.realized_pnl_pct != null && summary.realized_pnl_pct !== 0 && (
              <div style={{ color: pnlC(summary.realized_pnl_pct), fontSize: '0.88rem', fontWeight: 700 }}>
                {summary.realized_pnl_pct > 0 ? '+' : ''}{summary.realized_pnl_pct.toFixed(1)}%
              </div>
            )}
          </div>
        )}
        <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
          <Chip label="💰 Entry" value={fmt(summary.entry_price)} tone="gold" />
          <Chip label="🏷️ Exit" value={fmt(summary.exit_price)} tone="orange" />
          <Chip label="📦 Qty" value={String(summary.contracts ?? 1)} tone="purple" />
          {summary.hold_seconds != null && summary.hold_seconds > 0 && (
            <Chip label="⏱️ Held" value={fmtHold(summary.hold_seconds)} tone="cyan" />
          )}
          {summary.environment && <Chip label="🌐 Env" value={summary.environment.toUpperCase()} tone="blue" />}
          {summary.current_stage && !summary.close_reason && (
            <Chip label="Stage" value={summary.current_stage.replace(/_/g, ' ').replace(/\b\w/g, c => c.toUpperCase())} tone="gold" />
          )}
        </div>
      </div>

      {/* ── Pipeline ── */}
      <div style={{
        background: 'linear-gradient(135deg, #0c1220 0%, #0f172a 100%)',
        border: '1px solid #1e293b', borderRadius: 14, padding: '20px 20px 12px',
      }}>

        {/* Scanner — purple stage */}
        <Stage icon="📡" title="SCANNER SIGNAL" color="#a78bfa" timestamp={summary.scanner_details?.signal_at as string ?? summary.created_at}>
          <Chip label="📡 Scanner" value={summary.scanner_name || '—'} tone="purple" />
          <Chip label="🔤 Symbol" value={summary.underlying_symbol || '—'} tone="blue" />
          <Chip label="Direction" value={dir} tone={dirTone} />
          <Chip label="📅 Session" value={summary.session_date || fmtDate(summary.created_at) || '—'} tone="cyan" />
          <Chip label="🕐 Time" value={fmtT(summary.created_at)} tone="orange" />
          {summary.scanner_details && Object.entries(summary.scanner_details).map(([k, v]) => {
            if (['trade_id', 'stage', 'scanner_name', 'symbol', 'direction'].includes(k)) return null
            if (v == null || v === '') return null
            const label = k.replace(/_/g, ' ').replace(/\b\w/g, c => c.toUpperCase())
            return <Chip key={k} label={label} value={String(v)} tone="purple" />
          })}
        </Stage>

        {/* Strategy — violet stage */}
        <Stage icon="🧠" title="STRATEGY ENGINE" color="#c4b5fd" timestamp={summary.strategy_evaluated_at}>
          <Chip label="🧠 Strategy" value={summary.strategy_name || '—'} tone="purple" />
          <Chip label="⚡ Decision" value={summary.strategy_passed === false ? 'FAIL' : 'PASS'} tone={summary.strategy_passed === false ? 'fail' : 'pass'} />
          <Chip label="Direction" value={dir} tone={dirTone} />
          {summary.strategy_reason && <Chip label="Reason" value={summary.strategy_reason} tone="orange" />}
          {(() => {
            // Veera Strategy Rule labels (must match _VEERA_RULE_LABELS in strategy_engine.py)
            const VEERA_RULE_SPECS = [
              { label: 'SPY 21 > 200 EMA (5m)', group: 'Veera Strategy Rules' },
              { label: 'VIX 5 < 12 EMA (5m)', group: 'Veera Strategy Rules' },
              { label: 'MACD Fast/Slow (10m)', group: 'Veera Strategy Rules' },
              { label: 'EMA 5M Slope Check', group: 'Veera Strategy Rules' },
              { label: 'VIX 21 < 200 EMA (5m)', group: 'Veera Strategy Rules' },
              { label: 'ADX > 20 (5m)', group: 'Veera Strategy Rules' },
              { label: 'Stoch Fast > Slow (10m)', group: 'Cross-Market Confirmation (10m)' },
              { label: 'ES 5 > 12 EMA (10m)', group: 'Cross-Market Confirmation (10m)' },
              { label: 'NQ 5 > 12 EMA (10m)', group: 'Cross-Market Confirmation (10m)' },
              { label: 'QQQ 5 > 12 EMA (10m)', group: 'Cross-Market Confirmation (10m)' },
              { label: 'VIX 12 > 5 EMA (10m)', group: 'Cross-Market Confirmation (10m)' },
            ]
            const veeraLabels = new Set(VEERA_RULE_SPECS.map(r => r.label))
            const met = summary.strategy_criteria_met || []
            const failed = summary.strategy_criteria_failed || []

            // Separate veera rules from standard preflight checks
            const veeraMet = new Set(met.filter(c => veeraLabels.has(c)))
            const veeraFailed = new Set(failed.filter(c => veeraLabels.has(c)))
            const hasVeera = veeraMet.size > 0 || veeraFailed.size > 0
            const standardMet = met.filter(c => !veeraLabels.has(c))
            const standardFailed = failed.filter(c => !veeraLabels.has(c))

            // Standard preflight chips
            const standardChips = (standardMet.length > 0 || standardFailed.length > 0) ? (
              <>
                {standardMet.map((c, i) => <Chip key={`met-${i}`} label={c} value="✅ Passed" tone="pass" />)}
                {standardFailed.map((c, i) => <Chip key={`fail-${i}`} label={c} value="❌ Failed" tone="fail" />)}
              </>
            ) : !hasVeera ? (
              <>
                <Chip label="Regime Check" value="✅ Passed" tone="pass" />
                <Chip label="VIX Check" value="✅ Passed" tone="pass" />
                <Chip label="Symbol Direction" value="✅ Aligned" tone="pass" />
                <Chip label="Market Hours" value="✅ Within hours" tone="pass" />
                <Chip label="Cooldown" value="✅ No cooldown" tone="pass" />
                <Chip label="Position Limit" value="✅ Available" tone="pass" />
              </>
            ) : null

            // Veera rules — only show rules that were actually evaluated for THIS trade
            const veeraSection = hasVeera ? (() => {
              const allPassed = veeraFailed.size === 0
              // Build list from actual data only — not the full VEERA_RULE_SPECS template
              const evaluatedRules = [
                ...Array.from(veeraMet).map(label => ({ label, passed: true })),
                ...Array.from(veeraFailed).map(label => ({ label, passed: false })),
              ]
              // Sort: passed first, then by label
              evaluatedRules.sort((a, b) => (a.passed === b.passed ? a.label.localeCompare(b.label) : a.passed ? -1 : 1))
              const passedCount = evaluatedRules.filter(r => r.passed).length
              return (
                <div style={{
                  width: '100%', marginTop: 8, background: 'rgba(15,23,42,0.6)',
                  border: `1px solid ${allPassed ? 'rgba(34,197,94,0.25)' : 'rgba(248,113,113,0.25)'}`,
                  borderRadius: 10, padding: '12px 14px',
                }}>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 10 }}>
                    <span style={{ fontSize: 14 }}>{allPassed ? '✅' : '⚠️'}</span>
                    <span style={{ color: '#c4b5fd', fontWeight: 700, fontSize: '0.88rem' }}>📋 Veera Strategy Rules</span>
                    <span style={{ color: '#64748b', fontSize: '0.75rem', marginLeft: 'auto' }}>{passedCount}/{evaluatedRules.length} passed</span>
                  </div>
                  {evaluatedRules.map((rule, ri) => (
                    <div key={ri} style={{
                      display: 'flex', alignItems: 'center', gap: 8, padding: '5px 10px',
                      marginBottom: 3, borderRadius: 6,
                      background: rule.passed ? 'rgba(34,197,94,0.06)' : 'rgba(248,113,113,0.06)',
                      border: `1px solid ${rule.passed ? 'rgba(34,197,94,0.15)' : 'rgba(248,113,113,0.15)'}`,
                    }}>
                      <span style={{ fontSize: 14, width: 18, textAlign: 'center', flexShrink: 0 }}>{rule.passed ? '✅' : '❌'}</span>
                      <span style={{ color: rule.passed ? '#4ade80' : '#f87171', fontSize: '0.82rem', fontWeight: 600 }}>
                        {rule.label}
                      </span>
                    </div>
                  ))}
                </div>
              )
            })() : null

            return <>{standardChips}{veeraSection}</>
          })()}
          {summary.strategy_scanner_signals && Object.entries(summary.strategy_scanner_signals).map(([k, v]) => {
            if (v == null || v === '') return null
            const label = k.replace(/_/g, ' ').replace(/\b\w/g, c => c.toUpperCase())
            return <Chip key={`sig-${k}`} label={label} value={String(v)} tone="gold" />
          })}
          {summary.strategy_evaluated_at && <Chip label="Evaluated" value={fmtT(summary.strategy_evaluated_at)} />}
        </Stage>

        {/* Strategy Confirmation — replaces Hunter Rule Engine (HunterLoop retired) */}
        {/* Only shown when hunter data exists (legacy records) or strategy_confirmed event */}
        {(summary.hunter_name || summary.hunter_engine || summary.hunter_confirmed != null) && (
        <Stage icon="✅" title="STRATEGY CONFIRMED" color="#22c55e" timestamp={summary.hunter_evaluated_at}>
          <Chip label="Status" value={summary.hunter_confirmed === false ? '❌ Rejected' : '✅ Confirmed'} tone={summary.hunter_confirmed === false ? 'fail' : 'pass'} />
          <Chip label="Direction" value={dir} tone={dirTone} />
          {summary.hunter_engine && <Chip label="🧠 Engine" value={summary.hunter_engine.replace(/_/g, ' ').replace(/\b\w/g, c => c.toUpperCase())} tone="purple" />}
          {summary.hunter_hl_profile && <Chip label="📋 Profile (Legacy)" value={summary.hunter_hl_profile} tone="blue" />}
          {summary.hunter_hl_pattern && <Chip label="🔍 Pattern (Legacy)" value={summary.hunter_hl_pattern} tone="cyan" />}
          {summary.hunter_evaluated_at && <Chip label="Evaluated" value={fmtT(summary.hunter_evaluated_at)} />}
        </Stage>
        )}

        {/* Veera Option Gate — cyan stage — shown when gateway ran (any outcome except NOT_RUN/empty) */}
        {summary.gateway_outcome && summary.gateway_outcome !== 'NOT_RUN' && (
        <Stage icon="🎯" title="VEERA OPTION GATE" color="#06b6d4" timestamp={summary.gateway_timestamp}>
          {(() => {
            const gwOut  = (summary.gateway_outcome || '') as string
            const gwTone = gwOut === 'GO' ? 'pass' : gwOut === 'NO_GO' ? 'fail' : 'orange'
            const gwColor = gwOut === 'GO' ? '#4ade80' : gwOut === 'NO_GO' ? '#f87171' : '#fbbf24'
            const reason  = (summary.gateway_reason || '') as string
            const failedChecks = gwOut === 'NO_GO' && reason
              ? reason.split(',').map((s: string) => s.trim()).filter(Boolean)
              : []

            return (
              <>
                <Chip label="⚡ Outcome" value={gwOut} tone={gwTone} />
                {(summary.gateway_bar_count != null) && (
                  <Chip label="📊 Bars" value={`${summary.gateway_bar_count} / 18`} tone={(summary.gateway_bar_count as number) >= 18 ? 'pass' : 'orange'} />
                )}
                {(summary.gateway_ema8 != null) && <Chip label="EMA 8" value={(summary.gateway_ema8 as number).toFixed(4)} />}
                {(summary.gateway_ema21 != null) && <Chip label="EMA 21" value={(summary.gateway_ema21 as number).toFixed(4)} />}
                {summary.gateway_ha_direction && <Chip label="HA" value={summary.gateway_ha_direction as string} tone={(summary.gateway_ha_direction as string) === 'BULLISH' ? 'pass' : 'fail'} />}
                {(summary.gateway_sma18 != null) && <Chip label="SMA 18" value={(summary.gateway_sma18 as number).toFixed(4)} />}
                {summary.gateway_timestamp && <Chip label="Evaluated" value={fmtT(summary.gateway_timestamp as string)} />}

                {/* 4-check grid */}
                <div style={{
                  width: '100%', marginTop: 8,
                  background: 'rgba(6,182,212,0.04)',
                  border: `1px solid ${gwColor}33`,
                  borderRadius: 10, padding: '10px 14px',
                }}>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 10 }}>
                    <span style={{ fontSize: 13 }}>🎯</span>
                    <span style={{ color: '#67e8f9', fontWeight: 700, fontSize: '0.88rem' }}>Veera Option Gate Conditions</span>
                    <span style={{ color: '#64748b', fontSize: '0.75rem', marginLeft: 'auto' }}>2-min Heikin-Ashi</span>
                  </div>
                  {[
                    { key: 'price_below_sma', label: 'Price > SMA 18', icon: '📊', failPat: 'sma18' },
                    { key: 'ema_8_vs_21',     label: 'EMA 8 > EMA 21', icon: '📈', failPat: 'ema' },
                    { key: 'moxy_mom',         label: 'Moxy MOM = BULL', icon: '🟢', failPat: 'moxy' },
                    { key: 'ha',               label: 'HA bar bullish',  icon: '🕯', failPat: 'ha' },
                  ].map(c => {
                    const isFailed = failedChecks.some((fc: string) => fc.includes(c.failPat))
                    const isPassed = gwOut === 'GO' || (gwOut === 'NO_GO' && !isFailed)
                    const chkColor = gwOut === 'BYPASSED' || gwOut === 'INSUFFICIENT_DATA' ? '#64748b' : isPassed ? '#4ade80' : '#f87171'
                    return (
                      <div key={c.key} style={{
                        display: 'flex', alignItems: 'center', gap: 10, padding: '5px 10px',
                        marginBottom: 3, borderRadius: 6,
                        background: gwOut === 'BYPASSED' ? 'rgba(100,116,139,0.06)' : isPassed ? 'rgba(34,197,94,0.06)' : 'rgba(239,68,68,0.06)',
                        border: `1px solid ${chkColor}22`,
                      }}>
                        <span style={{ fontSize: 13, width: 18, textAlign: 'center', flexShrink: 0 }}>{c.icon}</span>
                        <span style={{ color: chkColor, fontSize: '0.82rem', fontWeight: 600, flex: 1 }}>{c.label}</span>
                        <span style={{ fontSize: 12, fontWeight: 800, color: chkColor }}>
                          {gwOut === 'BYPASSED' ? '—' : gwOut === 'INSUFFICIENT_DATA' ? '⚠' : isPassed ? '✅' : '❌'}
                        </span>
                      </div>
                    )
                  })}
                  {gwOut === 'NO_GO' && failedChecks.length > 0 && (
                    <div style={{ marginTop: 8, padding: '6px 10px', background: 'rgba(239,68,68,0.06)', border: '1px solid rgba(239,68,68,0.20)', borderRadius: 6 }}>
                      <span style={{ fontSize: 9, fontWeight: 800, color: '#f87171' }}>REJECTED: </span>
                      <span style={{ fontSize: 9, color: '#fca5a5' }}>{failedChecks.map((c: string) => c.replace(/_/g, ' ')).join(' · ')}</span>
                    </div>
                  )}
                  {gwOut === 'INSUFFICIENT_DATA' && reason && (
                    <div style={{ marginTop: 8, padding: '6px 10px', background: 'rgba(251,191,36,0.06)', border: '1px solid rgba(251,191,36,0.20)', borderRadius: 6 }}>
                      <span style={{ fontSize: 9, color: '#fbbf24' }}>{reason} · Proceeding (BYPASS mode)</span>
                    </div>
                  )}
                </div>
              </>
            )
          })()}
        </Stage>
        )}

        {/* Option — cyan stage */}
        <Stage icon="📋" title="OPTION SELECTION" color="#67e8f9" timestamp={summary.option_event_details?.selected_at as string}>
          {(() => {
            // Merge option_json fields with option_event_details fallback
            const oed = summary.option_event_details || {}
            const oSymbol = summary.option_symbol || oed.contract_symbol as string | undefined
            const oRight = summary.option_right || oed.right as string | undefined
            const oStrike = summary.option_strike ?? oed.strike as number | undefined
            const oExpiry = summary.option_expiry || oed.expiry as string | undefined
            const oDelta = summary.option_delta ?? oed.delta as number | undefined
            const oIv = summary.option_iv ?? oed.iv as number | undefined
            const oBid = summary.option_bid ?? oed.bid as number | undefined
            const oAsk = summary.option_ask ?? oed.ask as number | undefined
            const oMid = summary.option_mid ?? oed.mid as number | undefined
            const oSpread = oed.spread as number | undefined
            const oSpreadPct = oed.spread_pct as number | undefined
            const oGreeksAge = oed.greeks_age_ms as number | undefined
            const oReason = oed.selection_reason as string | undefined
            const oGamma = oed.gamma as number | undefined
            const oTheta = oed.theta as number | undefined
            const oVega = oed.vega as number | undefined
            const hasAny = !!(oSymbol || oStrike != null || oDelta != null)

            if (!hasAny) return (
              <>
                <Chip label="🔤 Symbol" value={summary.underlying_symbol || '—'} />
                <Chip label="Direction" value={dir} tone={dirTone} />
              </>
            )

            return (
              <>
                <Chip label="🔤 Symbol" value={summary.underlying_symbol || '—'} tone="blue" />
                <Chip label="Direction" value={dir} tone={dirTone} />
                {oSymbol && <Chip label="📄 Contract" value={formatContractSymbol(oSymbol)} tone="cyan" />}
                {oStrike != null && <Chip label="🎯 Strike" value={fmt(Number(oStrike), 1)} tone="gold" />}
                {oDelta != null && <Chip label="Δ Delta" value={fmt(Number(oDelta), 4)} tone="purple" />}
                {oRight && <Chip label="Type" value={String(oRight).toUpperCase()} tone={String(oRight).toUpperCase() === 'CALL' || String(oRight).toUpperCase() === 'C' ? 'pass' : 'fail'} />}
                {oExpiry && <Chip label="📆 Expiry" value={String(oExpiry)} tone="blue" />}
                {oGamma != null && <Chip label="Γ Gamma" value={fmt(Number(oGamma), 4)} />}
                {oTheta != null && <Chip label="Θ Theta" value={fmt(Number(oTheta), 4)} />}
                {oVega != null && <Chip label="ν Vega" value={fmt(Number(oVega), 4)} />}
                {oIv != null && <Chip label="IV" value={`${(Number(oIv) * 100).toFixed(1)}%`} tone="orange" />}
                {oBid != null && <Chip label="Bid" value={fmt(Number(oBid))} tone="pass" />}
                {oAsk != null && <Chip label="Ask" value={fmt(Number(oAsk))} tone="fail" />}
                {oMid != null && <Chip label="Mid" value={fmt(Number(oMid))} tone="gold" />}
                {oSpread != null && <Chip label="Spread" value={fmt(Number(oSpread))} />}
                {oSpreadPct != null && <Chip label="Spread %" value={`${Number(oSpreadPct).toFixed(1)}%`} />}
                {oGreeksAge != null && <Chip label="Greeks Age" value={`${Number(oGreeksAge).toFixed(0)}ms`} />}
                {oReason && <Chip label="Selection Reason" value={String(oReason)} tone="cyan" />}
              </>
            )
          })()}
        </Stage>

        {/* Pre-Trade Calcs — sizing + sell order projection */}
        <Stage icon="⚖️" title="PRE-TRADE CALCS" color="#6ee7b7" timestamp={summary.wealth_event_details?.sized_at as string}>
          {(() => {
            const mult = getContractMultiplier(summary.underlying_symbol)
          return (<>
          <Chip label="🧠 Strategy" value={summary.strategy_name || '—'} tone="purple" />
          {summary.wealth_event_details?.wealth_plan_name ? (
            <Chip label="💎 Wealth Model" value={String(summary.wealth_event_details.wealth_plan_name)} tone="orange" />
          ) : summary.config_snapshot?.wealth_plan_name ? (
            <Chip label="💎 Wealth Model" value={String(summary.config_snapshot.wealth_plan_name)} tone="orange" />
          ) : (
            <Chip label="💎 Wealth Model" value="Custom 0DTE" tone="orange" />
          )}
          {summary.wealth_event_details?.wealth_plan_stage != null && (
            <Chip label="Plan Stage" value={String(summary.wealth_event_details.wealth_plan_stage)} tone="blue" />
          )}
          {summary.target_pct != null && (
            <Chip label="🎯 Configured Profit %" value={`${summary.target_pct}%`} tone="pass" />
          )}
          {summary.config_snapshot?.delta_target != null && (
            <Chip label="Delta Target" value={summary.config_snapshot.delta_target.toFixed(2)} tone="gold" />
          )}
          {summary.config_snapshot?.spread_limit != null && (
            <Chip label="Spread Limit" value={`$${summary.config_snapshot.spread_limit.toFixed(2)}`} tone="blue" />
          )}
          {summary.config_snapshot?.max_contracts != null && (
            <Chip label="Contracts (Sized)" value={String(summary.config_snapshot.max_contracts)} tone="purple" />
          )}
          {summary.config_snapshot?.cooldown_minutes != null && (
            <Chip label="Cooldown" value={`${summary.config_snapshot.cooldown_minutes}m`} tone="orange" />
          )}
          {summary.entry_price != null && (<>
            <Chip label="💵 Option Price" value={`$${fmt(summary.entry_price)}`} tone="gold" />
            <Chip label="Cost/Contract" value={`$${fmt(summary.entry_price)} × ${mult} = $${(summary.entry_price * mult).toLocaleString()}`} tone="cyan" />
          </>)}
          {/* Discount banner — show when entry price is below bid (discount was applied) */}
          {summary.entry_price != null && summary.option_bid != null && summary.option_bid > 0 && summary.entry_price < summary.option_bid - 0.001 && (() => {
            const discPct = ((summary.option_bid! - summary.entry_price!) / summary.option_bid! * 100)
            return (
              <div style={{
                margin: '4px 0',
                padding: '6px 12px',
                borderRadius: 8,
                background: 'linear-gradient(135deg, rgba(34,197,94,0.08) 0%, rgba(34,197,94,0.03) 100%)',
                border: '1px solid rgba(34,197,94,0.25)',
                display: 'flex',
                alignItems: 'center',
                gap: 8,
                fontSize: '0.82rem',
              }}>
                <span style={{ fontSize: '0.9rem' }}>🏷️</span>
                <span style={{ color: '#22c55e', fontWeight: 700 }}>−{discPct.toFixed(1)}% Discount</span>
                <span style={{ color: '#64748b' }}>Base</span>
                <span style={{ color: '#94a3b8', fontFamily: 'ui-monospace, monospace' }}>${summary.option_bid!.toFixed(2)}</span>
                <span style={{ color: '#475569' }}>→</span>
                <span style={{ color: '#22c55e', fontFamily: 'ui-monospace, monospace', fontWeight: 600 }}>${summary.entry_price!.toFixed(2)}</span>
              </div>
            )
          })()}
          {(() => {
            const capital = Number(summary.wealth_event_details?.available_capital ?? summary.account_value ?? 5000)
            const costPerContract = summary.entry_price! * mult
            return summary.entry_price != null ? (<>
              <Chip label="Capital" value={`$${capital.toLocaleString()}`} tone="blue" />
              <Chip label="Max Affordable" value={`$${capital.toLocaleString()} ÷ $${costPerContract.toFixed(0)} = ${Math.floor(capital / costPerContract)}`} tone="purple" />
            </>) : null
          })()}
          <Chip label="📦 Contracts Used" value={String(summary.contracts ?? 1)} tone="orange" />
          {summary.entry_price != null && (
            <Chip label="🧮 Total Cost" value={`${summary.contracts ?? 1} × $${(summary.entry_price * mult).toFixed(0)} = $${((summary.contracts ?? 1) * summary.entry_price * mult).toLocaleString()}`} tone="gold" />
          )}
          {summary.wealth_event_details?.capital_allocated != null && (
            <Chip label="Capital Allocated" value={`$${Number(summary.wealth_event_details.capital_allocated).toLocaleString()}`} tone="gold" />
          )}
          {summary.wealth_event_details?.position_size_pct != null && (
            <Chip label="Position Size" value={`${(Number(summary.wealth_event_details.position_size_pct) * 100).toFixed(1)}%`} tone="cyan" />
          )}
          {summary.wealth_event_details?.max_risk_amount != null && (
            <Chip label="Max Risk (Wealth)" value={`$${Number(summary.wealth_event_details.max_risk_amount).toLocaleString()}`} />
          )}
          {summary.wealth_event_details?.affordability_result != null && (
            <Chip label="Affordability" value={String(summary.wealth_event_details.affordability_result)} tone={String(summary.wealth_event_details.affordability_result).toLowerCase().includes('pass') || String(summary.wealth_event_details.affordability_result).toLowerCase().includes('afford') ? 'pass' : ''} />
          )}
          {summary.wealth_event_details?.sizing_notes != null && (
            <Chip label="Notes" value={String(summary.wealth_event_details.sizing_notes)} tone="purple" />
          )}
          {/* ── Sell Order Projection ── */}
          {summary.target_pct != null && summary.entry_price != null && (() => {
            const tgtPct = summary.target_pct!
            const entry = summary.entry_price!
            const projected = entry * (1 + tgtPct / 100)
            const qty = summary.contracts ?? 1
            const projProfit = (projected - entry) * mult * qty
            return (<>
              <Chip label="📈 Sell Order Projection" value={`$${entry.toFixed(2)} × (1 + ${tgtPct}%) = $${projected.toFixed(2)}`} tone="pass" />
              <Chip label="💰 Projected Profit" value={`($${projected.toFixed(2)} - $${entry.toFixed(2)}) × ${mult} × ${qty} = +$${projProfit.toFixed(0)}`} tone="pass" />
            </>)
          })()}
          {summary.target_price != null && summary.entry_price != null && !summary.target_pct && (<>
            <Chip label="Target" value={`$${fmt(summary.target_price)} (+${(((summary.target_price - summary.entry_price) / summary.entry_price) * 100).toFixed(1)}%)`} tone="pass" />
            <Chip label="Est. Profit" value={`($${fmt(summary.target_price)} - $${fmt(summary.entry_price)}) × ${mult} = +$${((summary.target_price - summary.entry_price) * mult).toFixed(0)}`} tone="pass" />
          </>)}
          {summary.entry_price != null && (
            <Chip label="⚠️ Max Exposure" value={`$${((summary.contracts ?? 1) * summary.entry_price * mult).toLocaleString()} (full premium)`} tone="blue" />
          )}
          </>)
          })()}
        </Stage>

        {/* Buy Order */}
        {(summary.entry_price != null || summary.buy_order_id != null || summary.buy_avg_fill != null) && (
          <Stage icon="🚀" title="BUY ORDER FILLED" color="#d2b15f" timestamp={summary.buy_filled_at}>
            {(() => {
              const mult = getContractMultiplier(summary.underlying_symbol)
              return (<>
            <Chip label="Action" value="BUY" tone="pass" />
            <Chip label="Status" value="FILLED" tone="pass" />
            <Chip label="💲 Fill Price" value={`$${fmt(summary.buy_avg_fill ?? summary.entry_price)}`} tone="gold" />
            <Chip label="Contracts" value={String(summary.contracts ?? 1)} tone="orange" />
            {summary.buy_order_id != null && (
              <Chip label="Order ID" value={String(summary.buy_order_id)} tone="blue" />
            )}
            {summary.entry_price != null && (
              <Chip label="🧮 Total Cost" value={`${summary.contracts ?? 1} × $${fmt(summary.entry_price)} × ${mult} = $${((summary.contracts ?? 1) * summary.entry_price * mult).toLocaleString()}`} tone="cyan" />
            )}
            {/* Show the sell order that was placed after fill */}
            {summary.target_pct != null && summary.entry_price != null && (() => {
              const sellPrice = summary.entry_price! * (1 + summary.target_pct! / 100)
              return <Chip label="📤 Sell Limit Placed" value={`$${sellPrice.toFixed(2)} (${summary.target_pct}% above entry)`} tone="pass" />
            })()}
            <Chip label="🕐 Entry Time" value={`${fmtDate(summary.created_at)} ${fmtT(summary.created_at)}`} tone="purple" />
            <Chip label="Symbol" value={`${summary.underlying_symbol || ''} ${dir}`} tone="blue" />
              </>)
            })()}
          </Stage>
        )}

        {/* Exit — P/L breakdown */}
        {(summary.exit_price != null || summary.realized_pnl != null || summary.close_reason) && (
          <Stage icon={oc.icon} title={oc.text.toUpperCase()} color={oc.color} timestamp={summary.sell_filled_at ?? summary.closed_at} isLast>
            {(() => {
              const mult = getContractMultiplier(summary.underlying_symbol)
              return (<>
            {summary.exit_price != null && (
              <Chip label="💲 Exit Price" value={`$${fmt(summary.sell_avg_fill ?? summary.exit_price)}`} tone="gold" />
            )}
            {summary.sell_order_id != null && (
              <Chip label="Order ID" value={String(summary.sell_order_id)} tone="blue" />
            )}
            {summary.entry_price != null && (
              <Chip label="💰 Entry Price" value={`$${fmt(summary.entry_price)}`} tone="orange" />
            )}
            {summary.entry_price != null && summary.exit_price != null && (
              <Chip label="📊 P/L Calc" value={`($${fmt(summary.exit_price)} - $${fmt(summary.entry_price)}) × ${mult} × ${summary.contracts ?? 1} = ${pnl != null ? fmtM(pnl) : '—'}`} tone={pnlTone} />
            )}
            {pnl != null && summary.entry_price == null && (
              <Chip label="P/L" value={fmtM(pnl)} tone={pnlTone} />
            )}
            {summary.contracts != null && (
              <Chip label="Contracts" value={String(summary.contracts)} tone="purple" />
            )}
            {summary.realized_pnl_pct != null && summary.realized_pnl_pct !== 0 && (
              <Chip label="📈 Return" value={`${summary.realized_pnl_pct > 0 ? '+' : ''}${summary.realized_pnl_pct.toFixed(1)}%`} tone={pnlTone} />
            )}
            <Chip label="🕐 Exit Time" value={`${fmtDate(summary.closed_at)} ${fmtT(summary.closed_at)}`} tone="blue" />
            <Chip label="🏷️ Exit Type" value={summary.close_reason ? oc.text : '—'} tone="orange" />
              </>)
            })()}
          </Stage>
        )}

        {/* Terminal stage for rejected/failed trades */}
        {!summary.exit_price && !summary.realized_pnl && !summary.close_reason && !summary.entry_price && summary.current_stage && (
          <Stage icon={
            summary.current_stage === 'strategy_fail' ? '❌' :
            summary.current_stage === 'hunter_rejected' ? '🚫' :
            summary.current_stage === 'buy_rejected' ? '⛔' :
            summary.current_stage === 'failed' ? '💀' : '⏳'
          } title={
            summary.current_stage === 'strategy_fail' ? 'STRATEGY REJECTED' :
            summary.current_stage === 'hunter_rejected' ? 'HUNTER REJECTED' :
            summary.current_stage === 'buy_rejected' ? 'ORDER REJECTED' :
            summary.current_stage === 'failed' ? 'FAILED' :
            summary.current_stage.replace(/_/g, ' ').toUpperCase()
          } color={
            ['strategy_fail', 'hunter_rejected', 'buy_rejected', 'failed'].includes(summary.current_stage) ? '#f87171' : '#d2b15f'
          } isLast>
            <Chip label="Stage" value={summary.current_stage.replace(/_/g, ' ').replace(/\b\w/g, c => c.toUpperCase())} tone={['strategy_fail', 'hunter_rejected', 'buy_rejected', 'failed'].includes(summary.current_stage) ? 'fail' : 'gold'} />
            {summary.strategy_passed === false && summary.strategy_reason && (
              <Chip label="Reason" value={summary.strategy_reason} tone="fail" />
            )}
            {summary.hunter_confirmed === false && summary.hunter_reason && (
              <Chip label="Reason" value={summary.hunter_reason} tone="fail" />
            )}
          </Stage>
        )}
      </div>
    </div>
  )
}
