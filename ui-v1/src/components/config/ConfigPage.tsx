import { useCallback, useEffect, useMemo, useRef, useState, type CSSProperties, type ReactNode } from 'react'
import React from 'react'
import { useQueryClient } from '@tanstack/react-query'

import { toast as globalToast } from '../core/Toast'
import { tradeSounds, getSoundPrefs, setSoundPrefs, getSoundChoices, setSoundChoice, SOUND_PRESETS, type SoundCategory as TradeSoundCategory } from '../../utils/tradeSounds'
import { SystemControlBar } from '../layout/SystemControlBar'
import {
  useConfigAuditLog,
  useConfigDomains,
  useConfigDomain,
  useConfigExport,
  useConfigMeta,
  useRestartConfig,
  useRuntimeState,
  useSaveConfigDomain,
  useSwitchConfigEnvironment,
  useValidateConfig,
  useFeatureToggles,
  useSaveFeatureToggles,
  useUiPreferences,
  useSaveUiPreferences,
  useStrategyLanes,
  useSaveStrategyLane,
  useCreateStrategyLane,
  useDeleteStrategyLane,
  useVeeraStrategies,
  useSaveVeeraStrategy,
  useCreateVeeraStrategy,
  useDeleteVeeraStrategy,
  useResetVeeraStrategyState,
  useScanners,
  useSaveScanner,
  useHunters,
  useSaveHunters,
  useHunterStats,
  useTestTelegram,
  useTestEmail,
  useDBHygieneStatus,
  usePurgeTradeRecords,
  useCompactLifecycleEvents,
  useVacuumLifecycleDB,
  useAllWorkersStatus,
  useBrokerReconcilerStatus,
  useRunBrokerReconciler,
  usePurgeLogFiles,
  useDeleteTrades,
  useAdjustLosses,
  useSystemHealth,
  useCleanupOldLogs,
  useVacuumMarketData,
  useSetupLogRotation,
  useCleanArtifacts,
  useVacuumRuntimeDbs,
  useGcCollect,
  useSystemHygieneStatus,
  useRunSystemHygieneFullCycle,
  useRunSystemHygieneWalCheckpoint,
  useHLEngines,
  useCreateHLEngine,
  useUpdateHLEngine,
  useDeleteHLEngine,
} from '../../hooks/useConfig'
import { buildConfigDownloadExportUrl, getLiveReadiness, getGreeksStatus } from '../../services/api'
import type { StrategyLane, ToggleableFilterConfig, VeeraStrategy, StrategyCustom, StrategyGates } from '../../services/api'
import { AppPageHeader, PageHeaderChip } from '../layout/AppPageHeader'

// Extracted section components
import {
  ScannerSection,
  SignalCoolingSection,
  SignalsSection,
  UiThemesSection,
  FeatureTogglesSection,
  SystemModeSection,
  SystemTuningSection,
  RapidScalperSection,
  BrokerConnectionsSection,
  StrategyInfoTooltip,
  StrategyInfoTrigger,
  StrategyDocCard,
  STRATEGY_DOCS,
  LANE_DOCS,
} from './sections'
import { GatesPanel } from './sections/GatesPanel'
import { UserManagementSection } from './sections/UserManagementSection'
import { MyProfileSection } from './sections/MyProfileSection'
import { ReleaseCenterSection } from './sections/ReleaseCenterSection'
import { InstrumentRegistryPanel } from './InstrumentRegistryPanel'
import { useInstruments } from '../../hooks/useInstruments'

// ── Session role helper for superuser-gating sidebar items ───────────────────
function _getSessionRole(): string {
  try {
    const token = localStorage.getItem('intellect_auth_token') ?? ''
    if (!token) return ''
    return JSON.parse(atob(token)).role ?? ''
  } catch { return '' }
}

import {
  useOptionStrikeScanners,
  useCreateOptionStrikeScanner,
  useUpdateOptionStrikeScanner,
  useDeleteOptionStrikeScanner,
} from '../../hooks/useConfig'
import type { OSSConfig } from '../../services/api'

// ═══════════════════════════════════════════════════════════════════

type ToastTone = 'ok' | 'err'
type NoticeTone = 'ok' | 'warn' | 'err'

interface ConfigSectionProps {
  env: string
  onConfigChanged: () => void
  showToast: (tone: ToastTone, msg: string) => void
  onNavigateSection?: (section: string) => void
  /** Register a save function for "Save & Apply" — called by useDomainDraftEditor when dirty */
  registerSave?: (key: string, saveFn: (() => Promise<void>) | null) => void
}

type SectionKey = 
  | 'ib' | 'order' | 'options' | 'symbols'
  | 'scanner'
  | 'veera_strategies' | 'strategy_lanes'
  | 'signal_cooling' | 'signals'  // hunter_optimizer removed — HunterLoop retired
  | 'strategy_engine' | 'stoploss' | 'rapid_shield' | 'spread_shields' | 'spread_engine' | 'wealth'
  | 'system_tuning' | 'rapid_scalper'
  | 'notifications' | 'scanner_bot' | 'ui_settings'
  | 'system_mode'
  | 'position_watchdog'
  | 'db_hygiene'
  | 'shield' | 'day_shield'
  | 'broker_reconciler'
  | 'broker_connections'
  | 'user_management'
  | 'my_profile'
  | 'release_center'
  | 'option_strike_scanner'

interface SectionSpec {
  key: SectionKey
  title: string
  icon: string
  group: string
  domain?: string
}

const SECTION_SPECS: SectionSpec[] = [
  // ── System & Connection (most used) ────────────────────────────
  { key: 'ib', title: 'IB Connection', icon: '🔌', group: 'System & Connection', domain: 'ib' },
  { key: 'broker_connections', title: 'Broker Connections', icon: '🌐', group: 'System & Connection' },
  { key: 'system_mode', title: 'System Mode', icon: '🔒', group: 'System & Connection' },
  { key: 'notifications', title: 'Notifications', icon: '📬', group: 'System & Connection', domain: 'notifications' },

  // ── Trading ────────────────────────────────────────────────────
  { key: 'options', title: 'Options', icon: '⚡', group: 'Trading', domain: 'options' },
  { key: 'order', title: 'Orders', icon: '📋', group: 'Trading', domain: 'order' },
  { key: 'symbols', title: 'Symbols', icon: '📊', group: 'Trading', domain: 'symbols' },

  // ── Strategies & Scanners ──────────────────────────────────────
  { key: 'scanner', title: 'Scanners', icon: '📡', group: 'Strategies & Scanners' },
  { key: 'veera_strategies', title: 'Veera Strategies', icon: '⭐', group: 'Strategies & Scanners' },
  { key: 'strategy_lanes', title: 'Strategy Lanes', icon: '🛤️', group: 'Strategies & Scanners' },
  { key: 'option_strike_scanner', title: '🎯 Option Scanners', icon: '📡', group: 'Strategies & Scanners' },
  { key: 'rapid_scalper', title: '⚡ HTF Scalper Gates', icon: '🎯', group: 'Strategies & Scanners' },
  // hunter_optimizer section removed — HunterLoop retired
  { key: 'signals', title: 'Signals', icon: '📶', group: 'Strategies & Scanners' },

  // ── Risk & Protection ──────────────────────────────────────────
  { key: 'strategy_engine', title: 'Strategy Engine', icon: '⚙️', group: 'Risk & Protection', domain: 'strategy_engine' },
  { key: 'shield', title: 'Shields', icon: '🛡', group: 'Risk & Protection', domain: 'stoploss' },
  { key: 'stoploss', title: 'End of Day', icon: '🌙', group: 'Risk & Protection', domain: 'stoploss' },
  { key: 'spread_shields', title: 'Spread Preferences', icon: '⟷', group: 'Risk & Protection' },
  { key: 'spread_engine', title: 'Spread Engine', icon: '⚡⟷', group: 'Strategies & Scanners', domain: 'spread_engine' },
  { key: 'wealth', title: 'Wealth Model', icon: '💰', group: 'Risk & Protection', domain: 'wealth' },

  // ── Advanced & Maintenance ─────────────────────────────────────
  { key: 'system_tuning', title: 'System Tuning', icon: '🔧', group: 'Advanced', domain: 'system_tuning' },
  { key: 'position_watchdog', title: 'Background Jobs', icon: '⏱️', group: 'Advanced', domain: 'stoploss' },
  { key: 'broker_reconciler', title: 'Broker Reconciler', icon: '🏦', group: 'Advanced' },
  { key: 'db_hygiene', title: 'House Keeping', icon: '🧹', group: 'Advanced', domain: 'db_hygiene' },
  { key: 'ui_settings', title: 'UI Themes', icon: '🎨', group: 'Advanced' },

  // ── Access (superuser only — shown conditionally) ──────────────
  { key: 'user_management', title: 'User Management', icon: '👥', group: 'Access' },
  // ── Release Center (superuser only) ───────────────────────────
  { key: 'release_center',  title: 'Release Center',  icon: '🚀', group: 'Access' },
  // ── My Profile (visible to all logged-in users) ────────────────
  { key: 'my_profile', title: 'My Profile', icon: '👤', group: 'Access' },
]

/**
 * Options for the Strike → Delta Override select.
 *
 * WHY THIS IS A FUNCTION AND NOT A STATIC LIST
 * --------------------------------------------
 * It used to be a fixed list of seven presets. `es_5pt_sniper_call` has
 * `strategy_custom.strike.delta_override: 0.28` in config.db, and
 * `GET /api/config/veera-strategies` returns it correctly — but 0.28 was not one
 * of the options, so the controlled `<select>` was handed a value no option
 * matched and the operator saw "Session-based". That strategy's own note reads
 * "Delta 0.35 -> 0.28", so it was set deliberately and the UI had been
 * contradicting it ever since.
 *
 * The runtime was never wrong: DeltaStrikePicker uses 0.28. Only the display
 * lied, and it lied in the direction that matters least to the machine and most
 * to the human — the operator tunes around a value they believe is inactive.
 *
 * Contract: whatever is stored MUST be selectable. An off-preset value is
 * injected as its own option and labelled so it is obvious it came from outside
 * the preset list.
 */
/**
 * A `<select>` MUST be able to represent the value it is given.
 *
 * THE DEFECT CLASS
 * ----------------
 * A controlled `<select>` whose `value` matches no `<option>` cannot show that
 * value. The browser falls back to the first option, so the control displays
 * something the operator never chose — and it does so silently, with no error
 * and no visual cue.
 *
 * Found twice in this file, both against live config:
 *
 *   Strike -> Delta Override   presets 0.15..0.50, es_5pt_sniper_call stores
 *                             0.28  -> displayed "Session-based"
 *   Priority                   presets [1,5,10,...,99], and 13 of 22 strategies
 *                             store 4/8/9/15/16/21/22/23/24/100/101
 *                             -> ALL displayed "P1"
 *
 * The priority case is the worse of the two: priority decides evaluation order
 * ("first enabled lane by priority wins, lower number = evaluated first"), so
 * `rapid_tester` at 100 appeared to be the FIRST strategy evaluated when it is
 * the last, and eleven strategies appeared to tie at P1.
 *
 * Neither loses data — the draft/state keeps the real number until the operator
 * changes it. Both mislead the human, which is the direction that matters least
 * to the machine and most to the person tuning it.
 *
 * This helper is the one implementation of the rule. Any select backed by a
 * preset list must go through it.
 */
export function optionsIncludingStored(
  presets: ReadonlyArray<readonly [string, string]>,
  current: string | number | null | undefined,
  labelForUnlisted: (raw: string) => string,
  leadingOption?: { value: string; label: string },
): Array<{ value: string; label: string }> {
  const opts: Array<{ value: string; label: string }> = []
  if (leadingOption) opts.push(leadingOption)

  const isBlank =
    current == null || current === '' || !Number.isFinite(Number(current))
  // Compare NUMERICALLY: '0.20' and 0.2 are the same delta, '50' and 50 the same
  // priority. A string compare would label a legitimate preset as unlisted and
  // render a duplicate entry.
  const unlisted =
    !isBlank &&
    !presets.some(([v]) => Math.abs(Number(v) - Number(current)) < 1e-9)

  if (unlisted) {
    const raw = String(current)
    opts.push({ value: raw, label: labelForUnlisted(raw) })
  }
  for (const [value, label] of presets) opts.push({ value, label })
  return opts
}

/** Priority values the picker offers. Lower = evaluated first. */
export const PRIORITY_PRESETS: ReadonlyArray<readonly [string, string]> = [
  ['1', 'P1'], ['5', 'P5'], ['10', 'P10'], ['20', 'P20'], ['30', 'P30'],
  ['40', 'P40'], ['50', 'P50'], ['60', 'P60'], ['70', 'P70'], ['80', 'P80'],
  ['90', 'P90'], ['99', 'P99'],
]

/** Options for a strategy/lane priority picker, including any stored value. */
export function priorityOptions(
  current: number | null | undefined,
): Array<{ value: string; label: string }> {
  return optionsIncludingStored(PRIORITY_PRESETS, current, raw => `P${raw}`)
}

export const DELTA_OVERRIDE_PRESETS: ReadonlyArray<readonly [string, string]> = [
  ['0.15', 'Δ 0.15 — Deep OTM'],
  ['0.20', 'Δ 0.20 — OTM'],
  ['0.25', 'Δ 0.25 — Moderate OTM'],
  ['0.30', 'Δ 0.30 — Standard'],
  ['0.35', 'Δ 0.35 — Midday'],
  ['0.40', 'Δ 0.40 — Higher'],
  ['0.50', 'Δ 0.50 — ATM'],
]

/**
 * The runtime's absolute minimum entry-order timeout, in seconds.
 *
 * Transcribed from `_MIN_ORDER_TIMEOUT_S` in the V2 fill monitor
 * (`v2_execution_engine` ~9588). SPX options need time to fill, so nothing may
 * cancel an entry inside 5 minutes regardless of config.
 *
 * This input used to allow `min={10}`, so the UI accepted and displayed values
 * the runtime silently replaced. Measured 2026-08-28: 14 of 22 live strategies
 * configure a value below this floor (60/90/120/180s), and every one of them is
 * actually running at 300s. If this constant and the backend ever disagree, the
 * backend wins and this is the bug.
 */
export const ENTRY_TIMEOUT_FLOOR_S = 300

/**
 * Notice to show when a configured entry timeout will not be honoured.
 * Returns null when the value binds as typed.
 */
export function entryTimeoutNotice(configured: number | null | undefined): string | null {
  if (configured == null || !Number.isFinite(Number(configured))) return null
  const n = Number(configured)
  if (n >= ENTRY_TIMEOUT_FLOOR_S) return null
  return `${n}s is below the ${ENTRY_TIMEOUT_FLOOR_S}s runtime floor — ${ENTRY_TIMEOUT_FLOOR_S}s is in force`
}

export function deltaOverrideOptions(
  current: number | null | undefined,
): Array<{ value: string; label: string }> {
  return optionsIncludingStored(
    DELTA_OVERRIDE_PRESETS,
    current,
    raw => `Δ ${raw} — custom (in force)`,
    { value: '', label: 'Session-based' },
  )
}

type SharedVeeraRuleField =
  | 'veera_rules_enabled'
  | 'veera_rule_spy_ema_enabled'
  | 'veera_rule_vix_ema_enabled'
  | 'veera_rule_macd_enabled'
  | 'veera_rule_ema_slope_enabled'
  | 'veera_rule_vix_21_200_enabled'
  | 'veera_rule_adx_5m_enabled'
  | 'veera_rule_stoch_10m_enabled'
  | 'veera_rule_es_5_12_10m_enabled'
  | 'veera_rule_nq_5_12_10m_enabled'
  | 'veera_rule_qqq_5_12_10m_enabled'
  | 'veera_rule_vix_12_5_10m_enabled'
  | 'veera_rule_spike_guard_enabled'
  | 'veera_rule_daily_4_8_ema_enabled'
  | 'veera_rule_overextension_guard_enabled'
  | 'veera_rule_trend_decision_enabled'
  // Deprecated — kept in type union for backward compat with saved configs, removed from UI
  | 'veera_rule_bullish_candle_enabled'
  | 'veera_rule_bearish_candle_enabled'
  // SMA 18 — 4 independent timeframes (trading instrument)
  | 'veera_rule_sma18_2m_enabled'
  | 'veera_rule_sma18_5m_enabled'
  | 'veera_rule_sma18_10m_enabled'
  | 'veera_rule_sma18_30m_enabled'
  // Heikin-Ashi candles — 4 independent timeframes (trading instrument)
  | 'veera_rule_ha_2m_enabled'
  | 'veera_rule_ha_5m_enabled'
  | 'veera_rule_ha_10m_enabled'
  | 'veera_rule_ha_30m_enabled'
  // Hull MA direction — 5 timeframes (trading instrument, 2026-10-31)
  | 'veera_rule_hma_2m_enabled' | 'veera_rule_hma_5m_enabled' | 'veera_rule_hma_15m_enabled'
  | 'veera_rule_hma_30m_enabled' | 'veera_rule_hma_1h_enabled'
  // Volume confirmation (trading instrument — falls back to ES for cash indices)
  | 'veera_rule_volume_enabled'
  | 'veera_rule_rvol_enabled'
  // Veera Moxy V2 — 4 independent timeframes (trading instrument)
  | 'veera_rule_moxy_2m_enabled'
  | 'veera_rule_moxy_5m_enabled'
  | 'veera_rule_moxy_10m_enabled'
  | 'veera_rule_moxy_30m_enabled'
  // Veera Moxy sub-conditions (read/written as booleans — default mom/accel=true, zero/slope=false)
  | 'veera_rule_moxy_2m_mom'   | 'veera_rule_moxy_2m_accel'   | 'veera_rule_moxy_2m_zero'   | 'veera_rule_moxy_2m_slope'
  | 'veera_rule_moxy_5m_mom'   | 'veera_rule_moxy_5m_accel'   | 'veera_rule_moxy_5m_zero'   | 'veera_rule_moxy_5m_slope'
  | 'veera_rule_moxy_10m_mom'  | 'veera_rule_moxy_10m_accel'  | 'veera_rule_moxy_10m_zero'  | 'veera_rule_moxy_10m_slope'
  | 'veera_rule_moxy_30m_mom'  | 'veera_rule_moxy_30m_accel'  | 'veera_rule_moxy_30m_zero'  | 'veera_rule_moxy_30m_slope'
  // Moxy slope_min is a float — not a boolean, so not in this union
  // It is saved separately via strategy/lane PATCH using the raw field name
  // EMA 8/21/50 Stack — 2m + 5m timeframes (trading instrument)
  | 'veera_rule_ema_2m_enabled'
  | 'veera_rule_ema_5m_enabled'
  // EMA Stack sub-conditions — Group 1: price vs EMA (trend-aligned)
  | 'veera_rule_ema_2m_price_vs_8'  | 'veera_rule_ema_2m_price_vs_21'  | 'veera_rule_ema_2m_price_vs_50'
  | 'veera_rule_ema_5m_price_vs_8'  | 'veera_rule_ema_5m_price_vs_21'  | 'veera_rule_ema_5m_price_vs_50'
  // EMA Stack sub-conditions — Group 1b: price BELOW EMA (mean-reversion — CALL needs below, PUT needs above)
  | 'veera_rule_ema_2m_price_below_8'  | 'veera_rule_ema_2m_price_below_21'  | 'veera_rule_ema_2m_price_below_50'
  | 'veera_rule_ema_5m_price_below_8'  | 'veera_rule_ema_5m_price_below_21'  | 'veera_rule_ema_5m_price_below_50'
  // EMA Stack sub-conditions — Group 2: EMA vs EMA
  | 'veera_rule_ema_2m_8_vs_21'  | 'veera_rule_ema_2m_8_vs_50'  | 'veera_rule_ema_2m_21_vs_50'
  | 'veera_rule_ema_5m_8_vs_21'  | 'veera_rule_ema_5m_8_vs_50'  | 'veera_rule_ema_5m_21_vs_50'
  // EMA Stack sub-conditions — Group 3: slope (float thresholds saved separately)
  | 'veera_rule_ema_2m_slope_8'  | 'veera_rule_ema_2m_slope_21'  | 'veera_rule_ema_2m_slope_50'
  | 'veera_rule_ema_5m_slope_8'  | 'veera_rule_ema_5m_slope_21'  | 'veera_rule_ema_5m_slope_50'

const VEERA_RULE_SPECS: Array<{ key: Exclude<SharedVeeraRuleField, 'veera_rules_enabled' | 'veera_rule_bullish_candle_enabled' | 'veera_rule_bearish_candle_enabled'>; label: string; hint: string; color: string; group: string }> = [  // ── Section 1: Trend Filters ─────────────────────────────────────────────
  { key: 'veera_rule_spy_ema_enabled',  label: 'SPY 21 > 200 EMA (5m)',      hint: 'Global market regime: SPY 21 EMA above 200 EMA for CALL, below for PUT.', color: '#22c55e', group: 'Trend Filters' },
  { key: 'veera_rule_vix_ema_enabled',  label: 'VIX 5 < 12 EMA (5m)',        hint: 'Fear regime: VIX 5 EMA dropping below 12 EMA for CALL (fear dropping), rising above for PUT.', color: '#f59e0b', group: 'Trend Filters' },
  { key: 'veera_rule_macd_enabled',     label: 'MACD Fast/Slow (10m)',        hint: 'Trading instrument 10m momentum: EMA12 > EMA26 for CALL, EMA12 < EMA26 for PUT.', color: '#3b82f6', group: 'Trend Filters' },
  { key: 'veera_rule_ema_slope_enabled',label: 'EMA 5M Slope Check',          hint: 'Trading instrument 5m EMA21 slope: positive for CALL, negative for PUT.', color: '#a855f7', group: 'Trend Filters' },
  { key: 'veera_rule_vix_21_200_enabled',label: 'VIX 21 < 200 EMA (5m)',     hint: 'VIX structural trend: 21 EMA below 200 EMA (fear structural down) for CALL; above for PUT.', color: '#ec4899', group: 'Trend Filters' },
  { key: 'veera_rule_adx_5m_enabled',   label: 'ADX > 20 (5m)',              hint: 'Trading instrument 5m trend strength: ADX > 20 confirms a trending market. Direction-agnostic.', color: '#14b8a6', group: 'Trend Filters' },
  { key: 'veera_rule_daily_4_8_ema_enabled', label: 'SPX Daily 4 vs 8 EMA Bias', hint: 'Daily-chart bias filter (block when daily 4/8 EMA contradicts trade direction). Mining: helps PUT strategies +15pp WR. Hurts CALL strategies (-15pp). Recommended: ON for PUTs, OFF for CALLs.', color: '#fbbf24', group: 'Trend Filters' },
  // ── Section 2: Cross-Market (10m — fixed reference symbols) ─────────────
  { key: 'veera_rule_stoch_10m_enabled',     label: 'Stoch Fast > Slow (10m)',  hint: 'Trading instrument 10m stochastic: K above D + fresh cross for CALL; K below D + fresh cross for PUT.', color: '#06b6d4', group: 'Cross-Market' },
  { key: 'veera_rule_es_5_12_10m_enabled',   label: 'ES 5 > 12 EMA (10m)',     hint: 'ES futures cross-market: 5 EMA above 12 EMA + fresh cross for CALL; below + cross for PUT.', color: '#f97316', group: 'Cross-Market' },
  { key: 'veera_rule_nq_5_12_10m_enabled',   label: 'NQ 5 > 12 EMA (10m)',     hint: 'NQ futures cross-market: 5 EMA above 12 EMA + fresh cross for CALL; below + cross for PUT.', color: '#84cc16', group: 'Cross-Market' },
  { key: 'veera_rule_qqq_5_12_10m_enabled',  label: 'QQQ 5 > 12 EMA (10m)',    hint: 'QQQ ETF cross-market: 5 EMA above 12 EMA + fresh cross for CALL; below + cross for PUT.', color: '#d946ef', group: 'Cross-Market' },
  { key: 'veera_rule_vix_12_5_10m_enabled',  label: 'VIX 12 > 5 EMA (10m)',    hint: 'VIX 10m: 12 EMA > 5 EMA + fresh cross (fear dropping) for CALL; 12 EMA < 5 EMA + cross for PUT.', color: '#f43f5e', group: 'Cross-Market' },
  // ── Section 3: Risk Guards ────────────────────────────────────────────────
  { key: 'veera_rule_spike_guard_enabled',        label: '⚡ Spike Guard',         hint: 'Blocks entries when SPX moved >1.5×ATR in 3 bars AND price is >2×ATR from EMA21. Allows retest entries.', color: '#fb923c', group: 'Risk Guards' },
  { key: 'veera_rule_overextension_guard_enabled',label: '🛡️ Overextension Guard', hint: 'Block when VIX<22 AND ES 5-bar range > 1.7x ATR (overextended low-vol move). Mining: catches 86% of catastrophic losses (-15% or worse). WR 90.3% → 95.5%. Recommended: enable on all snipers.', color: '#ef4444', group: 'Risk Guards' },
  // ── Section 4: Trend Decision ─────────────────────────────────────────────
  { key: 'veera_rule_trend_decision_enabled', label: '📊 Trend Decision Gate', hint: 'Multi-TF trend must agree with signal direction. Uses ROC + MACD expansion + EMA stack + ADX across 5m/10m/30m. Data-mined: DOWN signals 64% accuracy, UP 52%. Blocks entries when trend contradicts.', color: '#c9a84c', group: 'Trend Decision' },
  // ── Section 5: SMA 18 (trading instrument — 4 independent timeframes) ────
  { key: 'veera_rule_sma18_2m_enabled',  label: 'SMA 18 Price + Slope (2m)',  hint: 'Trading instrument 2m: close above SMA(18) AND positive slope for CALL; below and negative slope for PUT. Both must be true.', color: '#60a5fa', group: 'SMA 18' },
  { key: 'veera_rule_sma18_5m_enabled',  label: 'SMA 18 Price + Slope (5m)',  hint: 'Trading instrument 5m: close above SMA(18) AND positive slope for CALL; below and negative slope for PUT. Both must be true.', color: '#7cb9f5', group: 'SMA 18' },
  { key: 'veera_rule_sma18_10m_enabled', label: 'SMA 18 Price + Slope (10m)', hint: 'Trading instrument 10m: close above SMA(18) AND positive slope for CALL; below and negative slope for PUT. Both must be true.', color: '#93ceef', group: 'SMA 18' },
  { key: 'veera_rule_sma18_30m_enabled', label: 'SMA 18 Price + Slope (30m)', hint: 'Trading instrument 30m: close above SMA(18) AND positive slope for CALL; below and negative slope for PUT. Both must be true.', color: '#a8dfea', group: 'SMA 18' },
  // ── Section 6: Heikin-Ashi (trading instrument — 4 independent timeframes) ─
  { key: 'veera_rule_ha_2m_enabled',  label: 'HA Green/Red (2m)',  hint: 'Trading instrument 2m Heikin-Ashi: last N completed HA candles must be Green for CALL, Red for PUT. Lookback bars configurable (1/2/3).', color: '#4ade80', group: 'Heikin-Ashi' },
  { key: 'veera_rule_ha_5m_enabled',  label: 'HA Green/Red (5m)',  hint: 'Trading instrument 5m Heikin-Ashi: last N completed HA candles must be Green for CALL, Red for PUT. Lookback bars configurable (1/2/3).', color: '#86efac', group: 'Heikin-Ashi' },
  { key: 'veera_rule_ha_10m_enabled', label: 'HA Green/Red (10m)', hint: 'Trading instrument 10m Heikin-Ashi: last N completed HA candles must be Green for CALL, Red for PUT. Lookback bars configurable (1/2/3).', color: '#bbf7d0', group: 'Heikin-Ashi' },
  { key: 'veera_rule_ha_30m_enabled', label: 'HA Green/Red (30m)', hint: 'Trading instrument 30m Heikin-Ashi: last N completed HA candles must be Green for CALL, Red for PUT. Lookback bars configurable (1/2/3).', color: '#d1fae5', group: 'Heikin-Ashi' },
  // ── Section 6b: Hull MA (trading instrument — 5 timeframes) ──
  { key: 'veera_rule_hma_2m_enabled', label: 'HMA Blue/Red (2m)', hint: 'Trading instrument 2m: Hull MA (13, TOS HullMovingAvg) on the last closed bar must be rising (blue) for CALL, falling (red) for PUT.', color: '#3b82f6', group: 'Hull MA' },
  { key: 'veera_rule_hma_5m_enabled', label: 'HMA Blue/Red (5m)', hint: 'Trading instrument 5m: Hull MA (13, TOS HullMovingAvg) on the last closed bar must be rising (blue) for CALL, falling (red) for PUT.', color: '#60a5fa', group: 'Hull MA' },
  { key: 'veera_rule_hma_15m_enabled', label: 'HMA Blue/Red (15m)', hint: 'Trading instrument 15m: Hull MA (13, TOS HullMovingAvg) on the last closed bar must be rising (blue) for CALL, falling (red) for PUT.', color: '#93c5fd', group: 'Hull MA' },
  { key: 'veera_rule_hma_30m_enabled', label: 'HMA Blue/Red (30m)', hint: 'Trading instrument 30m: Hull MA (13, TOS HullMovingAvg) on the last closed bar must be rising (blue) for CALL, falling (red) for PUT.', color: '#bfdbfe', group: 'Hull MA' },
  { key: 'veera_rule_hma_1h_enabled', label: 'HMA Blue/Red (1h)', hint: 'Trading instrument 1h: Hull MA (13, TOS HullMovingAvg) on the last closed bar must be rising (blue) for CALL, falling (red) for PUT.', color: '#dbeafe', group: 'Hull MA' },
  // ── Section 7: Volume (trading instrument — falls back to ES for index symbols) ─
  { key: 'veera_rule_volume_enabled', label: 'Volume Confirmation',   hint: 'Trading instrument 5m volume must exceed threshold. Direction-agnostic — confirms institutional participation. SPX (cash index) falls back to ES volume.', color: '#94a3b8', group: 'Volume' },
  { key: 'veera_rule_rvol_enabled',   label: 'Relative Volume (RVOL)', hint: 'Current bar volume > 1.3× 20-bar rolling average. Confirms elevated participation. Direction-agnostic. SPX falls back to ES volume.', color: '#cbd5e1', group: 'Volume' },
  // ── Section 8: Veera Moxy V2 (trading instrument — 4 independent timeframes) ──
  // ATR-normalized MACD: momentum (blue/cyan line) vs signal (yellow line).
  // Each timeframe has 3 sub-conditions: MOM, ACCEL, ZERO (configured per strategy).
  { key: 'veera_rule_moxy_2m_enabled',  label: 'Veera Moxy (2m)',
    hint: 'Trading instrument 2m: ATR-normalized MACD. Blue>Yellow=BULL, histogram growing=ACCEL UP, momentum>0=ABOVE ZERO. Sub-conditions MOM/ACCEL/ZERO independently configurable per strategy.',
    color: '#00bcd4', group: 'Veera Moxy' },
  { key: 'veera_rule_moxy_5m_enabled',  label: 'Veera Moxy (5m)',
    hint: 'Trading instrument 5m: ATR-normalized MACD. Same as TOS veera_moxy(12,26,9,14). Blue>Yellow=BULL, histogram growing=ACCEL UP, momentum>0=ABOVE ZERO.',
    color: '#00acc1', group: 'Veera Moxy' },
  { key: 'veera_rule_moxy_10m_enabled', label: 'Veera Moxy (10m)',
    hint: 'Trading instrument 10m: ATR-normalized MACD. Slower confirmation timeframe — reliable for trend alignment check.',
    color: '#0097a7', group: 'Veera Moxy' },
  { key: 'veera_rule_moxy_30m_enabled', label: 'Veera Moxy (30m)',
    hint: 'Trading instrument 30m: ATR-normalized MACD. Macro trend check — highest timeframe confirmation.',
    color: '#00838f', group: 'Veera Moxy' },
  // ── Section 9: EMA 8/21/50 Stack (2m + 5m — trading instrument) ─────────
  { key: 'veera_rule_ema_2m_enabled', label: 'EMA 8/21/50 Stack (2m)',
    hint: 'Trading instrument 2m: Price vs EMA, EMA alignment, and EMA slope — all 9 conditions independently configurable.',
    color: '#f59e0b', group: 'EMA Stack' },
  { key: 'veera_rule_ema_5m_enabled', label: 'EMA 8/21/50 Stack (5m)',
    hint: 'Trading instrument 5m: Price vs EMA, EMA alignment, and EMA slope — all 9 conditions independently configurable.',
    color: '#f97316', group: 'EMA Stack' },
]

const HUNTERLOOP_ENGINES = [
  { id: 'veera_hl', name: 'Veera HL', desc: 'N-of-8 conditions (RSI, EMA, MACD, SMI, crossovers)' },
  { id: 'context_plus_trigger', name: 'Context + Trigger', desc: '1 context section + 1 trigger section' },
  { id: 'ema_pullback', name: 'EMA Pullback', desc: 'CALL: candle low touches 21 EMA · PUT: candle high touches 21 EMA' },
  { id: 'ema_retest', name: 'EMA Retest', desc: 'Price near 21 EMA + slope aligned with direction' },
  { id: 'bypass', name: 'Bypass', desc: 'Zero-gate immediate confirmation — no checks, confirms instantly' },
  { id: 'rapid_scalper', name: '⚡ HTF Scalper', desc: '89% WR data-mined strategy. Confluence-gated 2-min direction. Always-on WM contributor.' },
] as const

// ── Shared live engines context ──────────────────────────────────
interface LiveEngine { id: string; name: string; description: string }
const LiveEnginesContext = React.createContext<LiveEngine[]>(
  HUNTERLOOP_ENGINES.map(e => ({ id: e.id, name: e.name, description: e.desc }))
)

const HUNTERLOOP_GUARDS = {
  configurable: [
    { id: 'abort_vix', name: 'VIX Spike Abort', desc: 'Aborts if VIX above threshold', color: '#f59e0b' },
    { id: 'abort_ema_flip', name: 'EMA Flip Abort', desc: 'Aborts on EMA21/EMA200 crossover', color: '#f59e0b' },
    { id: 'abort_structural', name: 'Structural Abort', desc: 'Aborts if price on wrong side of EMA200', color: '#f59e0b' },
  ],
  system: [
    { id: 'max_live_positions', field: 'max_live_positions_guard', name: 'Max Positions', desc: 'Aborts if position count at cap', color: '#ef4444', warning: 'Disabling may cause over-positioning' },
    { id: 'abort_other_filled', field: 'other_hunt_filled_guard', name: 'Other Filled', desc: 'Aborts if another hunt filled', color: '#ef4444', warning: 'Disabling may cause overlapping fills' },
    { id: 'stale_bars', field: 'stale_bars_guard', name: 'Stale Bars', desc: 'Aborts on stale bar detection', color: '#ef4444', warning: 'Disabling may cause trading on stale data' },
  ],
} as const

const HUNTERLOOP_GATES = [
  { id: 'min_elapsed_gate', name: 'Min Elapsed Gate', desc: 'Requires minimum hunt duration (60s)', color: '#22c55e' },
] as const

// ═══════════════════════════════════════════════════════════════════
// HELPER FUNCTIONS
// ═══════════════════════════════════════════════════════════════════

function getScannerGroup(name: string): string {
  if (name.startsWith('ES_') || name.startsWith('ES-')) return 'ES'
  if (name.startsWith('NQ_') || name.startsWith('NQ-')) return 'NQ'
  if (name.startsWith('SPY_') || name.startsWith('SPY-')) return 'SPY'
  if (name.startsWith('QQQ_') || name.startsWith('QQQ-')) return 'QQQ'
  return 'OTHER'
}

// ═══════════════════════════════════════════════════════════════════
// PER-INSTRUMENT STRIKES PANEL
// ═══════════════════════════════════════════════════════════════════

interface InstrumentStrikeConfig {
  instrument: string
  strikes_per_side: number
  enabled: boolean
  notes: string
  updated_at?: string
}

// Fallback instrument metadata — will be superseded by useInstruments() in future.
// Once components using INST_META also call useInstruments(), this can be removed.
const INST_META: Record<string, { color: string; type: string; step: number; unit: string }> = {
  ES:  { color: '#22c55e', type: 'Futures',  step: 5,  unit: 'pt'  },
  SPX: { color: '#c9a84c', type: 'Index',    step: 5,  unit: 'pt'  },
  NQ:  { color: '#3b82f6', type: 'Futures',  step: 25, unit: 'pt'  },
  SPY: { color: '#8b5cf6', type: 'ETF',      step: 1,  unit: '$'   },
  QQQ: { color: '#ec4899', type: 'ETF',      step: 1,  unit: '$'   },
  IWM: { color: '#f97316', type: 'ETF',      step: 1,  unit: '$'   },
  TQQQ:{ color: '#ef4444', type: 'ETF',      step: 1,  unit: '$'   },
  GLD: { color: '#eab308', type: 'ETF',      step: 1,  unit: '$'   },
}

function PerInstrumentStrikesPanel({ env, editor }: { env: string; editor: ReturnType<typeof useDomainDraftEditor> }) {
  const [instruments, setInstruments] = useState<InstrumentStrikeConfig[]>([])
  const [saved, setSaved] = useState<Record<string, number>>({})   // last-saved values
  const [loading, setLoading] = useState(true)
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [saveMsg, setSaveMsg] = useState<string | null>(null)

  const loadInstruments = useCallback(async () => {
    try {
      setError(null)
      const res = await fetch(`/api/config/instrument-strikes?env=${env}`)
      const data = await res.json()
      if (data.status === 'live' && data.data?.instruments) {
        const insts: InstrumentStrikeConfig[] = data.data.instruments
        setInstruments(insts)
        setSaved(Object.fromEntries(insts.map(i => [i.instrument, i.strikes_per_side])))
      } else {
        setError(data.reason || 'Failed to load instrument strikes')
      }
    } catch (err) {
      setError(String(err))
    } finally {
      setLoading(false)
    }
  }, [env])

  useEffect(() => { loadInstruments() }, [loadInstruments])

  const updateInstrument = (instrument: string, strikes: number) => {
    const clamped = Math.max(3, Math.min(25, strikes))
    setInstruments(prev => prev.map(i => i.instrument === instrument ? { ...i, strikes_per_side: clamped } : i))
    editor.updateDraft(`instrument_strikes_${instrument}`, clamped)
  }

  const isDirty = instruments.some(i => i.strikes_per_side !== saved[i.instrument])

  const saveStrikes = async () => {
    setSaving(true)
    setSaveMsg(null)
    try {
      const res = await fetch(`/api/config/instrument-strikes?env=${env}`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ instruments: instruments.map(i => ({ instrument: i.instrument, strikes_per_side: i.strikes_per_side, enabled: i.enabled, notes: i.notes || '' })) }),
      })
      const data = await res.json()
      if (data.status === 'live' && data.data?.success) {
        setSaved(Object.fromEntries(instruments.map(i => [i.instrument, i.strikes_per_side])))
        setSaveMsg('Saved — chain reloaded')
        setTimeout(() => setSaveMsg(null), 3000)
      } else {
        setSaveMsg(`Error: ${data.detail || data.reason || 'Save failed'}`)
      }
    } catch (err) {
      setSaveMsg(`Error: ${String(err)}`)
    } finally {
      setSaving(false)
    }
  }

  if (loading) return <div className="scanner-loading">Loading strike windows…</div>
  if (error) return <div className="scanner-loading" style={{ color: '#ef4444' }}>Strike windows: {error}</div>
  if (!instruments.length) return <div className="scanner-loading">No instrument configurations found</div>

  const totalContracts = instruments.reduce((sum, i) => sum + (i.strikes_per_side * 2 + 1) * 2, 0)

  return (
    <ConfigPanelCard
      title="Strike Windows"
      subtitle="Strikes per side per instrument — controls IBKR market data subscriptions"
      accent="purple"
    >
      {/* Compact 5-column instrument grid */}
      <div style={{ display: 'grid', gridTemplateColumns: 'repeat(5, 1fr)', gap: 8 }}>
        {instruments.map(inst => {
          const meta = INST_META[inst.instrument] ?? { color: '#64748b', type: '—', step: 5, unit: 'pt' }
          const coverage = inst.strikes_per_side * meta.step
          const contracts = (inst.strikes_per_side * 2 + 1) * 2
          const dirty = inst.strikes_per_side !== saved[inst.instrument]

          return (
            <div
              key={inst.instrument}
              style={{
                border: `1px solid ${dirty ? meta.color : meta.color + '44'}`,
                borderRadius: 8,
                padding: '10px 10px 8px',
                background: dirty ? `${meta.color}0d` : 'rgba(255,255,255,0.02)',
                transition: 'border-color 0.15s, background 0.15s',
              }}
            >
              {/* Header */}
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'baseline', marginBottom: 8 }}>
                <span style={{ fontSize: 15, fontWeight: 700, color: meta.color, letterSpacing: 0.5 }}>{inst.instrument}</span>
                <span style={{ fontSize: 9, color: '#64748b', textTransform: 'uppercase', letterSpacing: 0.5 }}>{meta.type} · {meta.step}{meta.unit}</span>
              </div>

              {/* Stepper */}
              <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'center', gap: 6, marginBottom: 8 }}>
                <button
                  type="button"
                  onClick={() => updateInstrument(inst.instrument, inst.strikes_per_side - 1)}
                  disabled={inst.strikes_per_side <= 3}
                  style={{ width: 24, height: 24, borderRadius: 4, border: `1px solid ${meta.color}44`, background: 'transparent', color: meta.color, fontSize: 14, cursor: inst.strikes_per_side <= 3 ? 'not-allowed' : 'pointer', opacity: inst.strikes_per_side <= 3 ? 0.3 : 1, lineHeight: 1 }}
                >−</button>
                <span style={{ fontSize: 20, fontWeight: 700, color: '#e2e8f0', minWidth: 28, textAlign: 'center', lineHeight: 1 }}>{inst.strikes_per_side}</span>
                <button
                  type="button"
                  onClick={() => updateInstrument(inst.instrument, inst.strikes_per_side + 1)}
                  disabled={inst.strikes_per_side >= 25}
                  style={{ width: 24, height: 24, borderRadius: 4, border: `1px solid ${meta.color}44`, background: 'transparent', color: meta.color, fontSize: 14, cursor: inst.strikes_per_side >= 25 ? 'not-allowed' : 'pointer', opacity: inst.strikes_per_side >= 25 ? 0.3 : 1, lineHeight: 1 }}
                >+</button>
              </div>

              {/* Stats */}
              <div style={{ display: 'flex', justifyContent: 'space-between' }}>
                <div style={{ textAlign: 'center' }}>
                  <div style={{ fontSize: 9, color: '#64748b', textTransform: 'uppercase', letterSpacing: 0.5 }}>Coverage</div>
                  <div style={{ fontSize: 11, fontWeight: 600, color: '#94a3b8' }}>±{coverage}{meta.unit}</div>
                </div>
                <div style={{ textAlign: 'center' }}>
                  <div style={{ fontSize: 9, color: '#64748b', textTransform: 'uppercase', letterSpacing: 0.5 }}>Contracts</div>
                  <div style={{ fontSize: 11, fontWeight: 600, color: '#94a3b8' }}>{contracts}</div>
                </div>
              </div>
            </div>
          )
        })}
      </div>

      {/* Footer row */}
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginTop: 10, paddingTop: 8, borderTop: '1px solid rgba(255,255,255,0.06)' }}>
        <span style={{ fontSize: 11, color: '#64748b' }}>
          Total: <span style={{ color: '#94a3b8', fontWeight: 600 }}>{totalContracts}</span> contracts
        </span>
        <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
          {saveMsg && (
            <span style={{ fontSize: 11, color: saveMsg.startsWith('Error') ? '#ef4444' : '#22c55e' }}>{saveMsg}</span>
          )}
          <button
            type="button"
            onClick={saveStrikes}
            disabled={!isDirty || saving}
            style={{
              padding: '5px 14px', fontSize: 11, fontWeight: 600, borderRadius: 5, cursor: isDirty && !saving ? 'pointer' : 'not-allowed',
              border: `1px solid ${isDirty ? '#a855f7' : '#334155'}`,
              background: isDirty ? 'rgba(168,85,247,0.15)' : 'transparent',
              color: isDirty ? '#a855f7' : '#475569',
              transition: 'all 0.15s',
            }}
          >
            {saving ? 'Saving…' : isDirty ? 'Apply & Reload Chain' : 'Saved'}
          </button>
        </div>
      </div>
    </ConfigPanelCard>
  )
}

function getGroupColor(group: string): string {
  const colors: Record<string, string> = { ES: '#22c55e', NQ: '#3b82f6', SPY: '#eab308', QQQ: '#a855f7', OTHER: '#64748b' }
  return colors[group] || '#64748b'
}

function formatScannerName(name: string): string {
  return name.length > 25 ? name.slice(0, 22) + '...' : name
}

function formatTimestamp(value?: string | null): string {
  if (!value) return '--'
  const date = new Date(value)
  return Number.isNaN(date.getTime()) ? value : date.toLocaleString()
}

function formatCountdown(until: string): string {
  const diff = new Date(until).getTime() - Date.now()
  if (diff <= 0) return 'Expired'
  const mins = Math.floor(diff / 60000)
  const secs = Math.floor((diff % 60000) / 1000)
  return `${mins}m ${secs}s`
}

function deepClone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value))
}

function getByPath(source: unknown, path: string): unknown {
  return path.split('.').reduce<unknown>((current, part) => {
    if (current == null || typeof current !== 'object') return undefined
    return (current as Record<string, unknown>)[part]
  }, source)
}

function setByPath(target: Record<string, unknown>, path: string, value: unknown) {
  const parts = path.split('.')
  let cursor: Record<string, unknown> = target

  parts.forEach((part, index) => {
    const isLeaf = index === parts.length - 1
    if (isLeaf) {
      cursor[part] = value
      return
    }

    const next = cursor[part]
    if (!next || typeof next !== 'object' || Array.isArray(next)) {
      cursor[part] = {}
    }
    cursor = cursor[part] as Record<string, unknown>
  })
}

function mergePathDrafts<T extends Record<string, unknown>>(base: T, drafts: Record<string, unknown>): T {
  const merged = deepClone(base)
  Object.entries(drafts).forEach(([path, value]) => {
    setByPath(merged, path, value)
  })
  return merged
}

function stringifyValue(value: unknown): string {
  if (typeof value === 'string') return value
  return JSON.stringify(value, null, 2)
}

function formatFilterLabel(key: string): string {
  const labels: Record<string, string> = {
    spy_5m_21_200_ema: 'SPY 5m 21/200 EMA',
    vix_5m_200_21_ema: 'VIX 5m 200/21 EMA',
    vix_10m_5_12_ema: 'VIX 10m 5/12 EMA',
    spx_10m_macd: 'SPX 10m MACD',
    ema_50_slope: 'EMA 50 Slope',
  }
  return labels[key] || key.replace(/_/g, ' ').toUpperCase()
}

function isToggleableFilterConfig(value: boolean | ToggleableFilterConfig): value is ToggleableFilterConfig {
  return typeof value === 'object' && value !== null
}

function getToggleableFilterEnabled(value: boolean | ToggleableFilterConfig): boolean {
  if (typeof value === 'boolean') return value
  return value.enabled !== false
}

function withToggleableFilterEnabled(value: boolean | ToggleableFilterConfig, enabled: boolean): boolean | ToggleableFilterConfig {
  if (typeof value === 'boolean') return enabled
  return { ...value, enabled }
}

function formatConditionParams(params: Record<string, unknown>): string {
  const parts: string[] = []
  Object.entries(params).forEach(([key, value]) => {
    if (value && typeof value === 'object') return
    parts.push(`${key}=${String(value)}`)
  })
  return parts.slice(0, 4).join(', ') + (parts.length > 4 ? '...' : '')
}

function getCrossoverInfo(crossoverAt: string | null | undefined): { text: string | null; age: string | null; stale: boolean } {
  if (!crossoverAt) {
    return { text: null, age: null, stale: false }
  }
  try {
    const timestamp = new Date(crossoverAt)
    const diffMs = Date.now() - timestamp.getTime()
    const diffMins = Math.max(0, Math.floor(diffMs / 60000))
    const age = diffMins < 60 ? `${diffMins}m ago` : `${Math.floor(diffMins / 60)}h ${diffMins % 60}m ago`
    return {
      text: timestamp.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' }),
      age,
      stale: diffMins > 60,
    }
  } catch {
    return { text: crossoverAt, age: null, stale: false }
  }
}

function getVeeraStateInfo(state: { first_touch_used?: boolean; last_crossover_at?: string | null }, enabled: boolean) {
  if (!enabled) return { icon: '⏸️', text: 'Disabled', className: 'veera-state-used' }
  if (state.first_touch_used) return { icon: '✗', text: 'Used', className: 'veera-state-used' }
  if (!state.last_crossover_at) return { icon: '⏳', text: 'Waiting for Crossover', className: 'veera-state-waiting' }
  return { icon: '🟢', text: 'Armed', className: 'veera-state-armed' }
}

function getVeeraBlockedReason(strategy: VeeraStrategy, enabled: boolean): string | null {
  if (!enabled) return 'Strategy disabled'

  const callState = strategy.state?.CALL || { first_touch_used: false, last_crossover_at: null }
  const putState = strategy.state?.PUT || { first_touch_used: false, last_crossover_at: null }

  if (callState.first_touch_used && putState.first_touch_used) {
    return 'Both directions used — waiting for new crossovers'
  }
  if (callState.first_touch_used) {
    return 'CALL first-touch used — waiting for new crossover'
  }
  if (putState.first_touch_used) {
    return 'PUT first-touch used — waiting for new crossover'
  }
  return null
}

function hasArmedDirection(strategy: VeeraStrategy, enabled: boolean): boolean {
  if (!enabled) return false
  const callState = strategy.state?.CALL || { first_touch_used: false, last_crossover_at: null }
  const putState = strategy.state?.PUT || { first_touch_used: false, last_crossover_at: null }
  return Boolean((!callState.first_touch_used && callState.last_crossover_at) || (!putState.first_touch_used && putState.last_crossover_at))
}

function countArmedDirections(strategy: VeeraStrategy, enabled: boolean): number {
  if (!enabled) return 0
  const callState = strategy.state?.CALL || { first_touch_used: false, last_crossover_at: null }
  const putState = strategy.state?.PUT || { first_touch_used: false, last_crossover_at: null }
  return Number(Boolean(!callState.first_touch_used && callState.last_crossover_at)) + Number(Boolean(!putState.first_touch_used && putState.last_crossover_at))
}

function normalizeHunterLoopMode(mode?: string | null): string {
  if (!mode || mode === 'default') return 'standard'
  if (mode === 'aggressive') return 'fast'
  if (mode === 'conservative') return 'strict'
  if (mode === 'rapid_flow_hl_test') return 'rapid_scalper'
  return mode
}

function getHunterLoopConfig(config?: { mode?: string; profile?: string; engine?: string } | null) {
  // Engine is the primary user-facing control
  const engine = config?.engine || 'veera_hl'
  // Mode is derived internally from engine — not user-facing
  // rapid_test engine → rapid_test mode (for strike picker tolerance)
  // off mode preserved from existing data (set via separate On/Off toggle)
  // everything else → standard mode
  let mode: string
  if (engine === 'rapid_scalper' || engine === 'rapid_test') {
    mode = 'rapid_test'
  } else {
    // Preserve existing mode from DB (including 'off' from the On/Off toggle)
    mode = normalizeHunterLoopMode(config?.mode || config?.profile || 'standard')
    // Normalize fast/strict to standard — these are no longer user-selectable
    if (mode === 'fast' || mode === 'strict') mode = 'standard'
  }
  return { mode, engine }
}

function getLanePatterns(scannerPatterns: string | string[] | undefined): string[] {
  if (Array.isArray(scannerPatterns)) return scannerPatterns
  if (typeof scannerPatterns === 'string') {
    return scannerPatterns
      .split(',')
      .map(item => item.trim())
      .filter(Boolean)
  }
  return []
}

/** Extract the scanner name from a regex pattern like "ES_21EMA_RETEST.*" or ".*ZONE_BREAKOUT.*" */
function patternToScannerName(pattern: string): string {
  return pattern.replace(/^\.\*/, '').replace(/\.\*$/, '')
}

/** Inline scanner pattern editor — shows current patterns as chips with add/remove */
function ScannerPatternEditor({
  patterns,
  availableScanners,
  onChange,
  accentColor = '#3b82f6',
}: {
  patterns: string[]
  availableScanners: string[]
  onChange: (newPatterns: string[]) => void
  accentColor?: string
}) {
  const [editing, setEditing] = useState(false)

  // Derive which scanners are currently selected by matching patterns against scanner names
  const selectedScanners = availableScanners.filter(name =>
    patterns.some(pat => {
      try { return new RegExp(pat, 'i').test(name) } catch { return false }
    })
  )

  const toggleScanner = (name: string) => {
    const isSelected = selectedScanners.includes(name)
    if (isSelected) {
      // Remove patterns that match this scanner
      const remaining = patterns.filter(pat => {
        try { return !new RegExp(pat, 'i').test(name) } catch { return true }
      })
      onChange(remaining)
    } else {
      // Add a new pattern for this scanner
      onChange([...patterns, `.*${name}.*`])
    }
  }

  if (!editing) {
    return (
      <div className="lane-scanners">
        <div className="lane-scanners-title" style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
          Scanner Patterns
          <span className="lane-scanner-count">({patterns.length})</span>
          <button
            onClick={() => setEditing(true)}
            style={{ padding: '1px 8px', fontSize: 10, background: 'rgba(255,255,255,0.06)', border: '1px solid rgba(255,255,255,0.1)', borderRadius: 4, color: '#94a3b8', cursor: 'pointer' }}
          >
            Edit
          </button>
        </div>
        {patterns.length > 0 ? (
          <div className="lane-pattern-list">
            {patterns.map(pattern => (
              <span key={pattern} className="lane-scanner-pattern">{patternToScannerName(pattern)}</span>
            ))}
          </div>
        ) : (
          <span className="lane-scanner-empty">⚠️ No scanners configured</span>
        )}
      </div>
    )
  }

  return (
    <div className="lane-scanners" style={{ border: `1px solid ${accentColor}33`, borderRadius: 8, padding: 10, background: `${accentColor}08` }}>
      <div className="lane-scanners-title" style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 6 }}>
        Scanner Patterns
        <span className="lane-scanner-count">({selectedScanners.length} selected)</span>
        <button
          onClick={() => setEditing(false)}
          style={{ padding: '1px 8px', fontSize: 10, background: accentColor, border: 'none', borderRadius: 4, color: '#fff', cursor: 'pointer', fontWeight: 600 }}
        >
          Done
        </button>
      </div>
      {availableScanners.length === 0 ? (
        <div style={{ color: '#64748b', fontSize: 11 }}>No scanners configured</div>
      ) : (
        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4, maxHeight: 140, overflowY: 'auto' }}>
          {availableScanners.map(name => {
            const isSelected = selectedScanners.includes(name)
            return (
              <button
                key={name}
                onClick={() => toggleScanner(name)}
                style={{
                  padding: '3px 8px', fontSize: 10, borderRadius: 4, cursor: 'pointer', border: 'none', fontWeight: 500,
                  background: isSelected ? `${accentColor}30` : '#1e293b',
                  color: isSelected ? accentColor : '#64748b',
                  outline: isSelected ? `1px solid ${accentColor}50` : '1px solid #334155',
                }}
              >
                {isSelected ? '✓ ' : ''}{name}
              </button>
            )
          })}
        </div>
      )}
    </div>
  )
}

/** Reusable directional scanner picker with search — used in create forms */
function ScannerDirectionalPicker({
  allScannerNames,
  selectedCall,
  selectedPut,
  onCallChange,
  onPutChange,
}: {
  allScannerNames: string[]
  selectedCall: string[]
  selectedPut: string[]
  onCallChange: (scanners: string[]) => void
  onPutChange: (scanners: string[]) => void
}) {
  const [search, setSearch] = useState('')
  const sq = search.toUpperCase()

  const callScanners = allScannerNames.filter(n => n.endsWith('_CALL'))
  const putScanners = allScannerNames.filter(n => n.endsWith('_PUT'))
  const neutralScanners = allScannerNames.filter(n => !callScanners.includes(n) && !putScanners.includes(n))

  const fIntCall = sq ? callScanners.filter(n => n.includes(sq)) : callScanners
  const fIntPut = sq ? putScanners.filter(n => n.includes(sq)) : putScanners
  const fNeutral = sq ? neutralScanners.filter(n => n.toUpperCase().includes(sq)) : neutralScanners

  const toggleCall = (name: string) => onCallChange(selectedCall.includes(name) ? selectedCall.filter(s => s !== name) : [...selectedCall, name])
  const togglePut = (name: string) => onPutChange(selectedPut.includes(name) ? selectedPut.filter(s => s !== name) : [...selectedPut, name])

  const chipStyle = (sel: boolean, color: string) => ({
    padding: '3px 8px', fontSize: 10, borderRadius: 4, cursor: 'pointer' as const, border: 'none', fontWeight: 500,
    background: sel ? `${color}25` : '#1e293b', color: sel ? color : '#64748b',
    outline: sel ? `1px solid ${color}50` : '1px solid #334155',
  })

  return (
    <>
      <div style={{ marginBottom: 8 }}>
        <input type="text" value={search} onChange={e => setSearch(e.target.value)} placeholder="🔍 Search scanners..."
          style={{ width: '100%', padding: '6px 10px', background: '#0f172a', border: '1px solid #334155', borderRadius: 6, color: '#e2e8f0', fontSize: 12 }} />
      </div>
      <div style={{ marginBottom: 10 }}>
        <label style={{ fontSize: 11, color: '#22c55e', display: 'block', marginBottom: 6, fontWeight: 600 }}>
          📈 CALL Scanners ({selectedCall.length} selected)
        </label>
        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4, maxHeight: 160, overflowY: 'auto', padding: 8, background: '#0f172a', borderRadius: 6, border: '1px solid rgba(34, 197, 94, 0.2)' }}>
          {fIntCall.map(name => (
            <button key={name} onClick={() => toggleCall(name)} style={chipStyle(selectedCall.includes(name), '#4ade80')}>
              {selectedCall.includes(name) ? '✓ ' : ''}{name.replace(/_CALL$/, '')}
            </button>
          ))}
          {fNeutral.map(name => (
            <button key={name} onClick={() => toggleCall(name)} style={chipStyle(selectedCall.includes(name), '#c084fc')}>
              {selectedCall.includes(name) ? '✓ ' : ''}{name} ⚡
            </button>
          ))}
          {fIntCall.length === 0 && fNeutral.length === 0 && <span style={{ color: '#475569', fontSize: 10 }}>No matches</span>}
        </div>
      </div>
      <div style={{ marginBottom: 10 }}>
        <label style={{ fontSize: 11, color: '#ef4444', display: 'block', marginBottom: 6, fontWeight: 600 }}>
          📉 PUT Scanners ({selectedPut.length} selected)
        </label>
        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4, maxHeight: 160, overflowY: 'auto', padding: 8, background: '#0f172a', borderRadius: 6, border: '1px solid rgba(239, 68, 68, 0.2)' }}>
          {fIntPut.map(name => (
            <button key={name} onClick={() => togglePut(name)} style={chipStyle(selectedPut.includes(name), '#f87171')}>
              {selectedPut.includes(name) ? '✓ ' : ''}{name.replace(/_PUT$/, '')}
            </button>
          ))}
          {fNeutral.map(name => (
            <button key={`put_${name}`} onClick={() => togglePut(name)} style={chipStyle(selectedPut.includes(name), '#c084fc')}>
              {selectedPut.includes(name) ? '✓ ' : ''}{name} ⚡
            </button>
          ))}
          {fIntPut.length === 0 && fNeutral.length === 0 && <span style={{ color: '#475569', fontSize: 10 }}>No matches</span>}
        </div>
      </div>
    </>
  )
}

/** Directional scanner editor — separate CALL and PUT scanner lists with inline editing */
function DirectionalScannerEditor({
  callPatterns,
  putPatterns,
  allScannerNames,
  onCallChange,
  onPutChange,
  onRegisterScanner,
}: {
  callPatterns: string[]
  putPatterns: string[]
  allScannerNames: string[]
  onCallChange: (patterns: string[]) => void
  onPutChange: (patterns: string[]) => void
  onRegisterScanner?: (name: string) => void
}) {
  const [editing, setEditing] = useState(false)

  const callScanners = allScannerNames.filter(n => n.endsWith('_CALL'))
  const putScanners = allScannerNames.filter(n => n.endsWith('_PUT'))
  const neutralScanners = allScannerNames.filter(n => !n.endsWith('_CALL') && !n.endsWith('_PUT'))

  const selectedCall = callScanners.filter(name => callPatterns.some(pat => { try { return new RegExp(pat, 'i').test(name) } catch { return false } }))
  const selectedCallNeutral = neutralScanners.filter(name => callPatterns.some(pat => { try { return new RegExp(pat, 'i').test(name) } catch { return false } }))
  const selectedPut = putScanners.filter(name => putPatterns.some(pat => { try { return new RegExp(pat, 'i').test(name) } catch { return false } }))
  const selectedPutNeutral = neutralScanners.filter(name => putPatterns.some(pat => { try { return new RegExp(pat, 'i').test(name) } catch { return false } }))

  // Orphaned patterns: saved in DB but no longer match any known scanner
  const orphanedCallPatterns = callPatterns.filter(pat => !allScannerNames.some(name => { try { return new RegExp(pat, 'i').test(name) } catch { return false } }))
  const orphanedPutPatterns = putPatterns.filter(pat => !allScannerNames.some(name => { try { return new RegExp(pat, 'i').test(name) } catch { return false } }))
  const removeOrphanCall = (pat: string) => onCallChange(callPatterns.filter(p => p !== pat))
  const removeOrphanPut = (pat: string) => onPutChange(putPatterns.filter(p => p !== pat))

  const toggleCallScanner = (name: string) => {
    const isSelected = [...selectedCall, ...selectedCallNeutral].includes(name)
    if (isSelected) {
      onCallChange(callPatterns.filter(pat => { try { return !new RegExp(pat, 'i').test(name) } catch { return true } }))
    } else {
      onCallChange([...callPatterns, `.*${name}.*`])
    }
  }

  const togglePutScanner = (name: string) => {
    const isSelected = [...selectedPut, ...selectedPutNeutral].includes(name)
    if (isSelected) {
      onPutChange(putPatterns.filter(pat => { try { return !new RegExp(pat, 'i').test(name) } catch { return true } }))
    } else {
      onPutChange([...putPatterns, `.*${name}.*`])
    }
  }

  if (!editing) {
    return (
      <div style={{ marginBottom: 8 }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 6 }}>
          <span style={{ fontSize: 10, fontWeight: 700, color: '#94a3b8', textTransform: 'uppercase', letterSpacing: 1 }}>Scanners</span>
          <button onClick={() => setEditing(true)}
            style={{ padding: '1px 8px', fontSize: 10, background: 'rgba(255,255,255,0.06)', border: '1px solid rgba(255,255,255,0.1)', borderRadius: 4, color: '#94a3b8', cursor: 'pointer' }}>
            Edit
          </button>
        </div>
        {callPatterns.length > 0 && (
          <div style={{ marginBottom: 4 }}>
            <span style={{ fontSize: 9, color: '#22c55e', fontWeight: 600 }}>CALL: </span>
            {callPatterns.map(p => {
              const isOrphan = orphanedCallPatterns.includes(p)
              const scannerName = patternToScannerName(p)
              return (
                <span key={p} className="lane-scanner-pattern" style={{ fontSize: 10, ...(isOrphan ? { color: '#f59e0b', outline: '1px solid rgba(245,158,11,0.4)', background: 'rgba(245,158,11,0.08)' } : {}) }}>
                  {isOrphan ? '⚠ ' : ''}{scannerName}
                  {isOrphan && onRegisterScanner && (
                    <button onClick={() => onRegisterScanner(scannerName)} style={{ marginLeft: 4, fontSize: 9, padding: '0 4px', borderRadius: 3, border: 'none', background: 'rgba(245,158,11,0.2)', color: '#f59e0b', cursor: 'pointer' }}>+ Register</button>
                  )}
                </span>
              )
            })}
          </div>
        )}
        {putPatterns.length > 0 && (
          <div>
            <span style={{ fontSize: 9, color: '#ef4444', fontWeight: 600 }}>PUT: </span>
            {putPatterns.map(p => {
              const isOrphan = orphanedPutPatterns.includes(p)
              const scannerName = patternToScannerName(p)
              return (
                <span key={p} className="lane-scanner-pattern" style={{ fontSize: 10, ...(isOrphan ? { color: '#f59e0b', outline: '1px solid rgba(245,158,11,0.4)', background: 'rgba(245,158,11,0.08)' } : {}) }}>
                  {isOrphan ? '⚠ ' : ''}{scannerName}
                  {isOrphan && onRegisterScanner && (
                    <button onClick={() => onRegisterScanner(scannerName)} style={{ marginLeft: 4, fontSize: 9, padding: '0 4px', borderRadius: 3, border: 'none', background: 'rgba(245,158,11,0.2)', color: '#f59e0b', cursor: 'pointer' }}>+ Register</button>
                  )}
                </span>
              )
            })}
          </div>
        )}
        {callPatterns.length === 0 && putPatterns.length === 0 && (
          <span className="lane-scanner-empty">⚠️ No scanners configured</span>
        )}
      </div>
    )
  }

  if (!editing) {
    return (
      <div style={{ marginBottom: 8 }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 6 }}>
          <span style={{ fontSize: 10, fontWeight: 700, color: '#94a3b8', textTransform: 'uppercase', letterSpacing: 1 }}>Scanners</span>
          <button onClick={() => setEditing(true)}
            style={{ padding: '1px 8px', fontSize: 10, background: 'rgba(255,255,255,0.06)', border: '1px solid rgba(255,255,255,0.1)', borderRadius: 4, color: '#94a3b8', cursor: 'pointer' }}>
            Edit
          </button>
        </div>
        {callPatterns.length > 0 && (
          <div style={{ marginBottom: 4 }}>
            <span style={{ fontSize: 9, color: '#22c55e', fontWeight: 600 }}>CALL: </span>
            {callPatterns.map(p => {
              const isOrphan = orphanedCallPatterns.includes(p)
              const scannerName = patternToScannerName(p)
              return (
                <span key={p} className="lane-scanner-pattern" style={{ fontSize: 10, ...(isOrphan ? { color: '#f59e0b', outline: '1px solid rgba(245,158,11,0.4)', background: 'rgba(245,158,11,0.08)' } : {}) }}>
                  {isOrphan ? '⚠ ' : ''}{scannerName}
                  {isOrphan && onRegisterScanner && (
                    <button onClick={() => onRegisterScanner(scannerName)} style={{ marginLeft: 4, fontSize: 9, padding: '0 4px', borderRadius: 3, border: 'none', background: 'rgba(245,158,11,0.2)', color: '#f59e0b', cursor: 'pointer' }}>+ Register</button>
                  )}
                </span>
              )
            })}
          </div>
        )}
        {putPatterns.length > 0 && (
          <div>
            <span style={{ fontSize: 9, color: '#ef4444', fontWeight: 600 }}>PUT: </span>
            {putPatterns.map(p => {
              const isOrphan = orphanedPutPatterns.includes(p)
              const scannerName = patternToScannerName(p)
              return (
                <span key={p} className="lane-scanner-pattern" style={{ fontSize: 10, ...(isOrphan ? { color: '#f59e0b', outline: '1px solid rgba(245,158,11,0.4)', background: 'rgba(245,158,11,0.08)' } : {}) }}>
                  {isOrphan ? '⚠ ' : ''}{scannerName}
                  {isOrphan && onRegisterScanner && (
                    <button onClick={() => onRegisterScanner(scannerName)} style={{ marginLeft: 4, fontSize: 9, padding: '0 4px', borderRadius: 3, border: 'none', background: 'rgba(245,158,11,0.2)', color: '#f59e0b', cursor: 'pointer' }}>+ Register</button>
                  )}
                </span>
              )
            })}
          </div>
        )}
        {callPatterns.length === 0 && putPatterns.length === 0 && (
          <span className="lane-scanner-empty">⚠️ No scanners configured</span>
        )}
      </div>
    )
  }

  return (
    <div style={{ marginBottom: 8, border: '1px solid #334155', borderRadius: 8, padding: 10, background: 'rgba(255,255,255,0.02)' }}>
      <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 8 }}>
        <span style={{ fontSize: 10, fontWeight: 700, color: '#94a3b8', textTransform: 'uppercase', letterSpacing: 1 }}>Scanners</span>
        <button onClick={() => setEditing(false)}
          style={{ padding: '1px 8px', fontSize: 10, background: '#3b82f6', border: 'none', borderRadius: 4, color: '#fff', cursor: 'pointer', fontWeight: 600 }}>
          Done
        </button>
      </div>
      {/* CALL */}
      <div style={{ marginBottom: 8 }}>
        <div style={{ fontSize: 9, color: '#22c55e', fontWeight: 700, marginBottom: 4 }}>📈 CALL ({selectedCall.length + selectedCallNeutral.length})</div>
        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 3 }}>
          {callScanners.map(name => {
            const sel = selectedCall.includes(name)
            return <button key={name} onClick={() => toggleCallScanner(name)} style={{ padding: '2px 6px', fontSize: 9, borderRadius: 3, cursor: 'pointer', border: 'none', fontWeight: 500, background: sel ? 'rgba(34,197,94,0.25)' : '#1e293b', color: sel ? '#4ade80' : '#64748b', outline: sel ? '1px solid rgba(34,197,94,0.5)' : '1px solid #334155' }}>{sel ? '✓ ' : ''}{name.replace(/_CALL$/, '')}</button>
          })}
          {neutralScanners.map(name => {
            const sel = selectedCallNeutral.includes(name)
            return <button key={name} onClick={() => toggleCallScanner(name)} style={{ padding: '2px 6px', fontSize: 9, borderRadius: 3, cursor: 'pointer', border: 'none', fontWeight: 500, background: sel ? 'rgba(168,85,247,0.25)' : '#1e293b', color: sel ? '#c084fc' : '#475569', outline: sel ? '1px solid rgba(168,85,247,0.5)' : '1px solid #262f3d' }}>{sel ? '✓ ' : ''}{name} ⚡</button>
          })}
          {orphanedCallPatterns.length > 0 && (
            <>
              <div style={{ width: '100%', fontSize: 9, color: '#f59e0b', fontWeight: 600, marginTop: 4, marginBottom: 2 }}>⚠ Not registered — click to register or × to remove</div>
              {orphanedCallPatterns.map(pat => (
                <span key={pat} style={{ display: 'inline-flex', alignItems: 'center', gap: 3 }}>
                  {onRegisterScanner && (
                    <button onClick={() => onRegisterScanner(patternToScannerName(pat))} style={{ padding: '2px 6px', fontSize: 9, borderRadius: 3, cursor: 'pointer', border: 'none', fontWeight: 500, background: 'rgba(245,158,11,0.15)', color: '#f59e0b', outline: '1px solid rgba(245,158,11,0.4)' }}>
                      + {patternToScannerName(pat)}
                    </button>
                  )}
                  <button onClick={() => removeOrphanCall(pat)} style={{ padding: '2px 5px', fontSize: 9, borderRadius: 3, cursor: 'pointer', border: 'none', fontWeight: 500, background: 'rgba(239,68,68,0.12)', color: '#f87171', outline: '1px solid rgba(239,68,68,0.25)' }}>×</button>
                </span>
              ))}
            </>
          )}
        </div>
      </div>
      {/* PUT */}
      <div>
        <div style={{ fontSize: 9, color: '#ef4444', fontWeight: 700, marginBottom: 4 }}>📉 PUT ({selectedPut.length + selectedPutNeutral.length})</div>
        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 3 }}>
          {putScanners.map(name => {
            const sel = selectedPut.includes(name)
            return <button key={name} onClick={() => togglePutScanner(name)} style={{ padding: '2px 6px', fontSize: 9, borderRadius: 3, cursor: 'pointer', border: 'none', fontWeight: 500, background: sel ? 'rgba(239,68,68,0.25)' : '#1e293b', color: sel ? '#f87171' : '#64748b', outline: sel ? '1px solid rgba(239,68,68,0.5)' : '1px solid #334155' }}>{sel ? '✓ ' : ''}{name.replace(/_PUT$/, '')}</button>
          })}
          {neutralScanners.map(name => {
            const sel = selectedPutNeutral.includes(name)
            return <button key={name} onClick={() => togglePutScanner(name)} style={{ padding: '2px 6px', fontSize: 9, borderRadius: 3, cursor: 'pointer', border: 'none', fontWeight: 500, background: sel ? 'rgba(168,85,247,0.25)' : '#1e293b', color: sel ? '#c084fc' : '#475569', outline: sel ? '1px solid rgba(168,85,247,0.5)' : '1px solid #262f3d' }}>{sel ? '✓ ' : ''}{name} ⚡</button>
          })}
          {orphanedPutPatterns.length > 0 && (
            <>
              <div style={{ width: '100%', fontSize: 9, color: '#f59e0b', fontWeight: 600, marginTop: 4, marginBottom: 2 }}>⚠ Not registered — click to register or × to remove</div>
              {orphanedPutPatterns.map(pat => (
                <span key={pat} style={{ display: 'inline-flex', alignItems: 'center', gap: 3 }}>
                  {onRegisterScanner && (
                    <button onClick={() => onRegisterScanner(patternToScannerName(pat))} style={{ padding: '2px 6px', fontSize: 9, borderRadius: 3, cursor: 'pointer', border: 'none', fontWeight: 500, background: 'rgba(245,158,11,0.15)', color: '#f59e0b', outline: '1px solid rgba(245,158,11,0.4)' }}>
                      + {patternToScannerName(pat)}
                    </button>
                  )}
                  <button onClick={() => removeOrphanPut(pat)} style={{ padding: '2px 5px', fontSize: 9, borderRadius: 3, cursor: 'pointer', border: 'none', fontWeight: 500, background: 'rgba(239,68,68,0.12)', color: '#f87171', outline: '1px solid rgba(239,68,68,0.25)' }}>×</button>
                </span>
              ))}
            </>
          )}
        </div>
      </div>
    </div>
  )
}

function formatEtMinutes(totalMinutes?: number | null): string | null {
  if (!Number.isFinite(totalMinutes)) return null
  const normalized = Math.max(0, Math.min(1439, Number(totalMinutes)))
  const hours = Math.floor(normalized / 60)
  const minutes = normalized % 60
  return `${String(hours).padStart(2, '0')}:${String(minutes).padStart(2, '0')}`
}

function getCurrentEtMinutes(): number {
  const formatter = new Intl.DateTimeFormat('en-US', {
    timeZone: 'America/New_York',
    hour: '2-digit',
    minute: '2-digit',
    hour12: false,
  })
  const parts = formatter.formatToParts(new Date())
  const hours = Number(parts.find(part => part.type === 'hour')?.value || '0')
  const minutes = Number(parts.find(part => part.type === 'minute')?.value || '0')
  return hours * 60 + minutes
}

function isWithinTimeGate(startMinutes?: number | null, endMinutes?: number | null): boolean {
  if (!Number.isFinite(startMinutes) || !Number.isFinite(endMinutes)) return true
  const nowMinutes = getCurrentEtMinutes()
  return nowMinutes >= Number(startMinutes) && nowMinutes <= Number(endMinutes)
}

function getLaneStatus(lane: StrategyLane, enabled: boolean) {
  const callPatterns = getLanePatterns(lane.scanner_patterns_call)
  const putPatterns = getLanePatterns(lane.scanner_patterns_put)
  const hasPatterns = callPatterns.length > 0 || putPatterns.length > 0 || getLanePatterns(lane.scanner_patterns).length > 0
  if (!enabled) {
    return { label: 'Disabled', className: 'lane-status-disabled' }
  }
  if (!hasPatterns) {
    return { label: 'No scanners', className: 'lane-status-noscanners' }
  }
  if (lane.time_gate_enabled && !isWithinTimeGate(lane.time_gate_start_minutes, lane.time_gate_end_minutes)) {
    return { label: 'Time-gated', className: 'lane-status-timegated' }
  }
  return { label: 'Active', className: 'lane-status-active' }
}

function asBoolean(value: unknown, fallback = false): boolean {
  if (typeof value === 'boolean') return value
  if (typeof value === 'number') return value !== 0
  if (typeof value === 'string') {
    const normalized = value.trim().toLowerCase()
    if (['true', '1', 'yes', 'on'].includes(normalized)) return true
    if (['false', '0', 'no', 'off'].includes(normalized)) return false
  }
  return fallback
}

function asNumber(value: unknown, fallback = 0): number {
  if (typeof value === 'number' && Number.isFinite(value)) return value
  if (typeof value === 'string') {
    const parsed = Number(value)
    if (Number.isFinite(parsed)) return parsed
  }
  return fallback
}

function asString(value: unknown, fallback = ''): string {
  if (value == null) return fallback
  return String(value)
}

function formatPercent(value: number, digits = 0): string {
  return `${(value * 100).toFixed(digits)}%`
}

function formatCurrency(value: number): string {
  return new Intl.NumberFormat('en-US', {
    style: 'currency',
    currency: 'USD',
    maximumFractionDigits: value % 1 === 0 ? 0 : 2,
  }).format(value)
}

function formatWindowSummary(windows: Array<{ start?: string; end?: string }>): string {
  if (!windows.length) return 'No windows'
  return windows
    .map(window => `${window.start || '--:--'} → ${window.end || '--:--'}`)
    .join(', ')
}

function inferWealthTarget(modelName: string): number | null {
  const shorthand = modelName.match(/^WM(\d+)(\d+)K$/i)
  if (!shorthand) return null
  const targetThousands = Number(shorthand[2])
  if (!Number.isFinite(targetThousands)) return null
  return targetThousands * 1000
}

function baseFilename(path?: string | null): string | null {
  if (!path) return null
  const parts = path.split('/')
  return parts[parts.length - 1] || path
}

function useDomainDraftEditor({
  domain,
  scope,
  env,
  onConfigChanged,
  showToast,
  successMessage,
  beforeSave,
  registerSave,
}: {
  domain: string
  /** Set when several sections edit one domain (e.g. the two shields and End
   *  of Day all edit `stoploss`). A scoped section saves ONLY its own drafts
   *  and registers its own Save & Apply entry, so one section can never write
   *  back another section's stale values or drop its unsaved edits. */
  scope?: string
  env: string
  onConfigChanged: () => void
  showToast: (tone: ToastTone, message: string) => void
  successMessage: string | ((drafts: Record<string, unknown>) => string)
  beforeSave?: (merged: Record<string, unknown>, drafts: Record<string, unknown>) => Record<string, unknown>
  registerSave?: (key: string, saveFn: (() => Promise<void>) | null) => void
}) {
  const { data, isLoading, error } = useConfigDomain(domain, env)
  const saveMutation = useSaveConfigDomain(domain, env)
  const [drafts, setDrafts] = useState<Record<string, unknown>>({})

  const values = (data?.data?.values || {}) as Record<string, unknown>
  const isDirty = Object.keys(drafts).length > 0

  useEffect(() => {
    setDrafts({})
  }, [domain, env])

  const updateDraft = (path: string, value: unknown) => {
    setDrafts(current => ({ ...current, [path]: value }))
  }

  const getValue = (path: string, fallback?: unknown) => {
    if (drafts[path] !== undefined) return drafts[path]
    const value = getByPath(values, path)
    return value === undefined ? fallback : value
  }

  // opts.rethrow: used by "Save & Apply" so a refused save (e.g. HTTP 400
  // "cannot delete WM235K — still assigned to …") stops the apply. The direct
  // Save button passes no opts (or a click event) and only toasts.
  const save = async (opts?: { rethrow?: boolean }) => {
    try {
      const snapshotDrafts = { ...drafts }
      const merged = scope ? { ...snapshotDrafts } : mergePathDrafts(values, snapshotDrafts)
      const nextValues = beforeSave ? beforeSave(merged, snapshotDrafts) : merged
      await saveMutation.mutateAsync(nextValues)
      setDrafts({})
      onConfigChanged()
      const msg = typeof successMessage === 'function' ? successMessage(snapshotDrafts) : successMessage
      showToast('ok', msg)
    } catch (saveError: unknown) {
      showToast('err', (saveError as Error).message || 'Save failed')
      if (opts?.rethrow === true) throw saveError
    }
  }

  // Register/unregister save function with parent for "Save & Apply"
  const saveRef = useRef(save)
  saveRef.current = save
  const saveKey = scope ? `${domain}:${scope}` : domain
  useEffect(() => {
    if (!registerSave) return
    if (isDirty) {
      registerSave(saveKey, () => saveRef.current({ rethrow: true }))
    } else {
      registerSave(saveKey, null)
    }
    return () => { registerSave(saveKey, null) }
  }, [isDirty, saveKey, registerSave])

  return { data, values, drafts, isLoading, error, isDirty, updateDraft, getValue, save, saveMutation, setDrafts }
}

function ConfigPanelCard({
  title,
  subtitle,
  accent = 'gold',
  right,
  children,
  className = '',
}: {
  title: string
  subtitle?: string
  accent?: 'gold' | 'green' | 'blue' | 'amber' | 'red' | 'slate' | 'purple' | 'cyan'
  right?: ReactNode
  children: ReactNode
  className?: string
}) {
  return (
    <div className={`config-panel-card accent-${accent} ${className}`.trim()}>
      <div className="config-panel-header">
        <div>
          <div className="config-panel-title">{title}</div>
          {subtitle && <div className="config-panel-subtitle">{subtitle}</div>}
        </div>
        {right ? <div className="config-panel-right">{right}</div> : null}
      </div>
      <div className="config-panel-body">{children}</div>
    </div>
  )
}

function ConfigToggleRow({
  label,
  help,
  checked,
  onChange,
  disabled,
}: {
  label: string
  help: string
  checked: boolean
  onChange: (next: boolean) => void
  disabled?: boolean
}) {
  return (
    <div className="config-domain-row" style={disabled ? { opacity: 0.45, pointerEvents: 'none' } : undefined}>
      <div className="config-domain-copy">
        <div className="config-domain-title">{label}</div>
        <div className="config-domain-help">{help}</div>
      </div>
      <div className="config-domain-control">
        <label className="toggle">
          <input type="checkbox" checked={checked} onChange={e => onChange(e.target.checked)} />
          <span className="slider" />
        </label>
      </div>
    </div>
  )
}

function ConfigInputRow({
  label,
  help,
  value,
  onChange,
  type = 'text',
  step,
  min,
  max,
  suffix,
  disabled,
  monospace,
  placeholder,
}: {
  label: string
  help: string
  value: string | number
  onChange: (next: string) => void
  type?: 'text' | 'number' | 'time' | 'password' | 'email'
  step?: number | string
  min?: number
  max?: number
  suffix?: ReactNode
  disabled?: boolean
  monospace?: boolean
  placeholder?: string
}) {
  return (
    <div className="config-domain-row" style={disabled ? { opacity: 0.45, pointerEvents: 'none' } : undefined}>
      <div className="config-domain-copy">
        <div className="config-domain-title">{label}</div>
        <div className="config-domain-help">{help}</div>
      </div>
      <div className="config-inline-control">
        <input
          type={type}
          className={`config-domain-input ${monospace ? 'mono' : ''}`}
          value={value}
          step={step}
          min={min}
          max={max}
          placeholder={placeholder}
          onChange={e => onChange(e.target.value)}
        />
        {suffix ? <div className="config-inline-suffix">{suffix}</div> : null}
      </div>
    </div>
  )
}

function ConfigRangeRow({
  label,
  help,
  value,
  onChange,
  min,
  max,
  step,
  display,
  disabled,
}: {
  label: string
  help: string
  value: number
  onChange: (next: number) => void
  min: number
  max: number
  step?: number
  display: string
  disabled?: boolean
}) {
  return (
    <div className="config-domain-row" style={disabled ? { opacity: 0.45, pointerEvents: 'none' } : undefined}>
      <div className="config-domain-copy">
        <div className="config-domain-title">{label}</div>
        <div className="config-domain-help">{help}</div>
      </div>
      <div className="config-range-control">
        <input
          type="range"
          className="config-range-input"
          min={min}
          max={max}
          step={step}
          value={value}
          onChange={e => onChange(Number(e.target.value))}
        />
        <span className="config-range-value">{display}</span>
      </div>
    </div>
  )
}

function ConfigSelectRow({
  label,
  help,
  value,
  onChange,
  options,
  disabled,
}: {
  label: string
  help: string
  value: string
  onChange: (next: string) => void
  options: Array<{ value: string; label: string }>
  disabled?: boolean
}) {
  return (
    <div className="config-domain-row" style={disabled ? { opacity: 0.45, pointerEvents: 'none' } : undefined}>
      <div className="config-domain-copy">
        <div className="config-domain-title">{label}</div>
        <div className="config-domain-help">{help}</div>
      </div>
      <div className="config-domain-control">
        <select className="config-domain-input" value={value} onChange={e => onChange(e.target.value)}>
          {options.map(option => (
            <option key={option.value} value={option.value}>
              {option.label}
            </option>
          ))}
        </select>
      </div>
    </div>
  )
}

// ═══════════════════════════════════════════════════════════════════
// NOTICE COMPONENT
// ═══════════════════════════════════════════════════════════════════

function Notice({ tone, message, onClose }: { tone: NoticeTone; message: string; onClose: () => void }) {
  return (
    <div className={`config-notice ${tone}`}>
      <div className="config-notice-copy">
        <span className="config-notice-dot" />
        <span style={{ whiteSpace: 'pre-line' }}>{message}</span>
      </div>
      <button type="button" className="config-notice-close" onClick={onClose} aria-label="Dismiss notice">
        ×
      </button>
    </div>
  )
}

// ═══════════════════════════════════════════════════════════════════
// VEERA / LANE PARITY HELPERS
// ═══════════════════════════════════════════════════════════════════

function LegacySaveArea({
  isDirty,
  onSave,
  disabled,
  pending,
  saveLabel = 'Save Section',
}: {
  isDirty: boolean
  onSave: () => void
  disabled?: boolean
  pending?: boolean
  saveLabel?: string
}) {
  return (
    <div className="config-save-area">
      <div className="config-save-copy">
        <span className={`config-save-mode ${isDirty ? 'dirty' : 'clean'}`}>
          {isDirty ? 'Unsaved changes' : 'Manual save only'}
        </span>
        <span className="config-save-hint">
          {isDirty ? 'Review this section and save when ready.' : 'Edits stay local until you use the save button.'}
        </span>
      </div>
      <button className="config-save-btn" onClick={onSave} disabled={!isDirty || disabled}>
        {pending ? 'Saving...' : saveLabel}
      </button>
    </div>
  )
}

// ── StrategyCustomCard ────────────────────────────────────────────

// Error boundary — prevents StrategyCustomCard crash from blanking the whole section
class StrategyCustomErrorBoundary extends React.Component<
  { children: React.ReactNode },
  { hasError: boolean; error: string }
> {
  constructor(props: { children: React.ReactNode }) {
    super(props)
    this.state = { hasError: false, error: '' }
  }
  static getDerivedStateFromError(error: Error) {
    return { hasError: true, error: error.message }
  }
  render() {
    if (this.state.hasError) {
      return (
        <div style={{ fontSize: 10, color: '#ef4444', padding: '6px 10px',
          background: '#1e293b', borderRadius: 6, marginTop: 8 }}>
          ⚠️ Strategy Custom error: {this.state.error}
        </div>
      )
    }
    return this.props.children
  }
}

const ENTRY_MODES = [
  { id: 'bid',    label: 'Bid',    desc: 'Conservative — buy at bid' },
  { id: 'mid',    label: 'Mid',    desc: 'Balanced — midpoint' },
  { id: 'ask',    label: 'Ask',    desc: 'Aggressive — buy at ask' },
  { id: 'offset', label: 'Offset', desc: 'Custom % between bid and ask' },
] as const

/** The shield a strategy runs on: Rapid Shield or Day Shield (the default).
 *  Anything else stored (empty, Scalper, Loss Protection) shows as Day Shield,
 *  which is what the runtime applies (app.core.shield_resolver). */
function shieldChoice(value: string | null | undefined): 'rapid_shield' | 'day_shield' {
  const v = String(value ?? '').trim().toLowerCase()
  return v === 'rapid_shield' || v === 'rapid' ? 'rapid_shield' : 'day_shield'
}

function getScBadges(sc: StrategyCustom | null | undefined): string[] {
  if (!sc?.enabled) return []
  const badges: string[] = []
  const entry = sc.entry ?? {}
  const profit = sc.profit ?? {}
  const strike = sc.strike ?? {}
  // Entry
  if (entry.entry_price_mode) badges.push(entry.entry_price_mode.toUpperCase())
  if (entry.buy_discount_enabled && entry.buy_discount_pct != null) badges.push(`D:${entry.buy_discount_pct}%`)
  else if (entry.buy_discount_enabled) badges.push('DISC 5%')
  if (entry.max_hold_minutes != null) badges.push(`Hold:${entry.max_hold_minutes}m`)
  if (entry.order_timeout_seconds != null) badges.push(`TO:${entry.order_timeout_seconds}s`)
  if (entry.breakeven_pct != null) badges.push(`BE:${entry.breakeven_pct}%`)

  // Profit
  if (profit.profit_target_pct != null) badges.push(`T:${profit.profit_target_pct}%`)
  if (profit.extended_hours_profit_pct != null) badges.push(`ETH:${profit.extended_hours_profit_pct}%`)

  // Strike
  if (strike.trade_preference) badges.push(strike.trade_preference)
  if (strike.delta_override != null) badges.push(`Δ${strike.delta_override}`)

  // Time Window
  const tw = sc.time_window ?? {}
  if (tw.enabled) {
    const wins = tw.windows?.length ? tw.windows : (tw.start && tw.end ? [{ start: tw.start, end: tw.end }] : [])
    if (wins.length > 0) badges.push(`⏰ ${wins.map(w => `${w.start}–${w.end}`).join(', ')}`)
    else badges.push('⏰ window')
  }

  return badges
}

function SpreadExecutionCard({
  executionType,
  spreadConfigJson,
  onExecutionTypeChange,
  onSpreadConfigChange,
}: {
  executionType: string
  spreadConfigJson: string | null
  onExecutionTypeChange: (next: string) => void
  onSpreadConfigChange: (next: string | null) => void
}) {
  const isMulti = executionType === 'multi' || executionType === 'both'

  // Parse spread config
  let spreadConfig: { strategy_type?: string; width?: number; delta_override?: number; take_profit_pct?: number; stop_loss_pct?: number } = {}
  try {
    if (spreadConfigJson) spreadConfig = JSON.parse(spreadConfigJson)
  } catch { /* ignore */ }

  const updateSpreadField = (field: string, value: unknown) => {
    const next = { ...spreadConfig, [field]: value }
    onSpreadConfigChange(JSON.stringify(next))
  }

  return (
    <div style={{
      marginTop: 8, padding: '10px 14px', borderRadius: 8,
      background: isMulti ? 'rgba(168,139,250,0.06)' : 'rgba(30,41,59,0.4)',
      border: isMulti ? '1px solid rgba(168,139,250,0.3)' : '1px solid rgba(100,116,139,0.1)',
      transition: 'all 0.2s ease',
    }}>
      <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: isMulti ? 10 : 0 }}>
        <span style={{ fontSize: 11, color: '#a78bfa', fontWeight: 700 }}>⟷</span>
        <span style={{ fontSize: 11, fontWeight: 700, color: isMulti ? '#a78bfa' : '#64748b' }}>Execution</span>
        <div style={{ display: 'flex', gap: 2, marginLeft: 'auto' }}>
          {(['single', 'multi', 'both'] as const).map(mode => (
            <button
              key={mode}
              onClick={() => onExecutionTypeChange(mode)}
              style={{
                padding: '3px 10px', borderRadius: 4, fontSize: 10, fontWeight: 700,
                border: executionType === mode ? '1px solid rgba(168,139,250,0.6)' : '1px solid rgba(100,116,139,0.2)',
                background: executionType === mode ? 'rgba(168,139,250,0.15)' : 'transparent',
                color: executionType === mode ? '#a78bfa' : '#64748b',
                cursor: 'pointer', textTransform: 'uppercase', letterSpacing: '0.5px',
              }}
            >
              {mode}
            </button>
          ))}
        </div>
      </div>

      {isMulti && (() => {
        const type = spreadConfig.strategy_type || 'credit_spread'
        const needsWidth = type === 'credit_spread' || type === 'iron_condor'
        const needsDelta = type !== 'straddle'

        const fields: Array<{ label: string; value: number; color: string; min: number; max: number; step: number; field: string; fallback: number; suffix?: string }> = [
          ...(needsWidth ? [{ label: 'W', value: (spreadConfig.width ?? 10) as number, color: '#a78bfa', min: 1, max: 20, step: 1, field: 'width', fallback: 10 }] : []),
          ...(needsDelta ? [{ label: 'Δ', value: (spreadConfig.delta_override ?? 0.30) as number, color: '#60a5fa', min: 0.05, max: 0.50, step: 0.05, field: 'delta_override', fallback: 0.30 }] : []),
          { label: 'TP', value: (spreadConfig.take_profit_pct ?? 50) as number, color: '#4ade80', min: 10, max: 90, step: 5, field: 'take_profit_pct', fallback: 50, suffix: '%' },
          { label: 'SL', value: (spreadConfig.stop_loss_pct ?? 100) as number, color: '#f87171', min: 25, max: 200, step: 5, field: 'stop_loss_pct', fallback: 100, suffix: '%' },
        ]

        return (
          <div style={{ display: 'grid', gridTemplateColumns: `repeat(${fields.length}, 1fr)`, gap: 8, alignItems: 'center' }}>
            <select
              value={type}
              onChange={e => updateSpreadField('strategy_type', e.target.value)}
              style={{
                fontSize: 10, padding: '4px 8px', borderRadius: 5,
                border: '1px solid rgba(168,139,250,0.3)', background: 'rgba(15,23,42,0.6)',
                color: '#e2e8f0', fontWeight: 600, gridColumn: `span ${fields.length}`,
              }}
            >
              <option value="credit_spread">Credit Spread</option>
              <option value="iron_condor">Iron Condor</option>
              <option value="straddle">Straddle (ATM debit)</option>
              <option value="strangle">Strangle (OTM debit)</option>
            </select>
            {fields.map(f => (
              <div key={f.field} style={{ display: 'flex', alignItems: 'center', gap: 3 }}>
                <span style={{ fontSize: 9, fontWeight: 700, color: f.color, minWidth: 14 }}>{f.label}</span>
                <input
                  type="number" min={f.min} max={f.max} step={f.step}
                  value={f.value}
                  onChange={e => updateSpreadField(f.field, Number(e.target.value) || f.fallback)}
                  style={{
                    width: '100%', fontSize: 11, padding: '3px 6px', borderRadius: 4, textAlign: 'center',
                    border: `1px solid ${f.color}40`, background: 'rgba(15,23,42,0.7)',
                    color: f.color, fontWeight: 700,
                  }}
                />
                {f.suffix && <span style={{ fontSize: 8, color: '#64748b' }}>{f.suffix}</span>}
              </div>
            ))}
          </div>
        )
      })()}

      {isMulti && (
        <div style={{ marginTop: 6, fontSize: 8, color: '#475569', lineHeight: 1.4, fontStyle: 'italic' }}>
          Spread shields only — single-leg shields (Rapid/Day) never touch these positions.
        </div>
      )}
    </div>
  )
}

function StrategyCustomCard({
  value,
  onChange,
}: {
  value: StrategyCustom | null | undefined
  onChange: (next: StrategyCustom | null) => void
}) {
  const [open, setOpen] = useState(false)

  const sc: StrategyCustom = value ?? { enabled: false }
  const enabled = sc.enabled ?? false
  const entry = sc.entry ?? {}
  const profit = sc.profit ?? {}
  const strike = sc.strike ?? {}
  const timeWindow = sc.time_window ?? {}
  const badges = getScBadges(sc)

  const update = (patch: Partial<StrategyCustom>) => {
    onChange({ ...sc, ...patch })
  }
  const updateEntry = (patch: Partial<typeof entry>) => update({ entry: { ...entry, ...patch } })
  const updateProfit = (patch: Partial<typeof profit>) => update({ profit: { ...profit, ...patch } })
  const updateStrike = (patch: Partial<typeof strike>) => update({ strike: { ...strike, ...patch } })
  const updateTimeWindow = (patch: Partial<typeof timeWindow>) => update({ time_window: { ...timeWindow, ...patch } })

  const handleToggle = (next: boolean) => {
    if (!next) {
      // Send { enabled: false } instead of null so the backend persists the disabled state.
      // The execution engine checks sc.get("enabled") — false means "use global config".
      onChange({ enabled: false })
      setOpen(false)
    } else {
      onChange({ enabled: true })
      setOpen(true)
    }
  }

  return (
    <div className={`sc-card ${enabled ? 'sc-active' : ''}`}>
      {/* Header — always visible, collapsed by default */}
      <div className="sc-header" onClick={() => enabled && setOpen(o => !o)}>
        <div className="sc-header-left">
          <span className="sc-header-icon">⚙️</span>
          <span className="sc-header-title">Strategy Custom</span>
          {enabled && badges.length > 0 && (
            <div className="sc-header-badges">
              {badges.map(b => <span key={b} className="sc-badge">{b}</span>)}
            </div>
          )}
          {!enabled && (
            <span style={{ fontSize: 9, color: '#475569', marginLeft: 4 }}>off — using global config</span>
          )}
        </div>
        <div className="sc-header-right">
          <label className="toggle toggle-sm" onClick={e => e.stopPropagation()}>
            <input type="checkbox" checked={enabled} onChange={e => handleToggle(e.target.checked)} />
            <span className="slider" />
          </label>
          {enabled && <span className={`sc-chevron ${open ? 'open' : ''}`}>▼</span>}
        </div>
      </div>

      {/* Body — only when enabled and expanded */}
      {enabled && open && (
        <div className="sc-body">

          {/* ── Entry ─────────────────────────────────────────── */}
          <div className="sc-section">
            <div className="sc-section-title">📦 Entry</div>

            <div className="sc-row">
              <div className="sc-label">
                Order Type
                <div className="sc-label-sub">How the limit price is calculated</div>
              </div>
              <div className="sc-control">
                <select
                  className="sc-select"
                  value={entry.entry_price_mode ?? ''}
                  onChange={e => updateEntry({ entry_price_mode: e.target.value as any || undefined })}
                >
                  <option value="">Global default</option>
                  {ENTRY_MODES.map(m => (
                    <option key={m.id} value={m.id}>{m.label} — {m.desc}</option>
                  ))}
                </select>
              </div>
            </div>

            <div className="sc-row">
              <div className="sc-label">
                Buy Discount
                <div className="sc-label-sub">Reduce limit price by %</div>
              </div>
              <div className="sc-control">
                <label className="toggle toggle-sm">
                  <input
                    type="checkbox"
                    checked={entry.buy_discount_enabled ?? false}
                    onChange={e => updateEntry({ buy_discount_enabled: e.target.checked })}
                  />
                  <span className="slider" />
                </label>
                {entry.buy_discount_enabled && (
                  <>
                    <input
                      className="sc-input"
                      type="number" min={1} max={60} step={1}
                      value={entry.buy_discount_pct ?? 5}
                      onChange={e => updateEntry({ buy_discount_pct: Number(e.target.value) })}
                    />
                    <span className="sc-input-unit">%</span>
                  </>
                )}
              </div>
            </div>

            <div className="sc-row">
              <div className="sc-label">
                Order Timeout
                <div className="sc-label-sub">
                  Cancel unfilled order after N seconds (min {ENTRY_TIMEOUT_FLOOR_S}s)
                </div>
              </div>
              <div className="sc-control">
                {/*
                  min is the RUNTIME floor, not a UI preference. It was min={10},
                  so the field accepted and displayed values the fill monitor
                  silently replaced with 300s — true for 14 of 22 live strategies.
                  A control that accepts a value it will not honour is a lying
                  control.
                */}
                <input
                  className="sc-input"
                  type="number" min={ENTRY_TIMEOUT_FLOOR_S} max={600} step={5}
                  placeholder="global"
                  value={entry.order_timeout_seconds ?? ''}
                  onChange={e => updateEntry({ order_timeout_seconds: e.target.value ? Number(e.target.value) : undefined })}
                />
                <span className="sc-input-unit">s</span>
              </div>
              {entryTimeoutNotice(entry.order_timeout_seconds) && (
                <div style={{ fontSize: 10, color: '#fbbf24', marginTop: 2 }}>
                  ⚠ {entryTimeoutNotice(entry.order_timeout_seconds)}
                </div>
              )}
            </div>
          </div>

          <div className="sc-divider" />

          {/* ── Profit Target ─────────────────────────────────── */}
          <div className="sc-section">
            <div className="sc-section-title">💰 Profit Target</div>

            <div className="sc-row">
              <div className="sc-label">
                Exit Mode
                <div className="sc-label-sub">How profits are taken</div>
              </div>
              <div className="sc-control">
                {/*
                  'both' was REMOVED as an option (2026-08-28) because it did
                  nothing distinguishable from 'target'.

                  `exit_mode` has exactly one decision site in the backend
                  (v2_execution_engine ~6102) and it tests only for 'ratchet'.
                  'target' and 'both' take the identical branch. The UI described
                  'both' as "Target + ratchet floor", but the profit ratchet lives
                  in V2PositionWatchdog and is NOT gated on exit_mode at all — it
                  trails in every mode. So 'target' ALREADY is "target + ratchet
                  floor", which is precisely what 'both' claimed to add.

                  Nothing is lost: all 18 strategies with a profit block use
                  'target' and none has ever used 'both'. A stored 'both' still
                  behaves exactly as it always did, because the backend treats any
                  non-'ratchet' value as 'target' — see the comment there.
                */}
                <select
                  className="sc-input"
                  value={profit.exit_mode === 'ratchet' ? 'ratchet' : 'target'}
                  onChange={e => updateProfit({ exit_mode: e.target.value as 'target' | 'ratchet' })}
                  style={{ width: 130 }}
                >
                  <option value="target">🎯 Target</option>
                  <option value="ratchet">⚡ Ratchet</option>
                </select>
                <span className="sc-input-unit" style={{ fontSize: 9, color: '#64748b', marginLeft: 6 }}>
                  {profit.exit_mode === 'ratchet' ? 'Let runners run' : 'Exit at target % (ratchet still trails)'}
                </span>
              </div>
            </div>

            {(profit.exit_mode || 'target') === 'ratchet' && (
              <div style={{ background: 'rgba(34,197,94,0.08)', border: '1px solid rgba(34,197,94,0.2)', borderRadius: 6, padding: '6px 10px', margin: '4px 0 8px', fontSize: 10, color: '#4ade80' }}>
                ⚡ Ratchet mode: No hard profit cap. Profit ratchet (8% trigger / 5% lock) trails the peak.
                Winners run as far as the market allows. Sell placed at +95% (effectively unreachable).
              </div>
            )}

            <div className="sc-row">
              <div className="sc-label">
                Target %
                <div className="sc-label-sub">{(profit.exit_mode || 'target') === 'ratchet' ? 'Used only for ETH (fallback)' : 'Exit when position gains this %'}</div>
              </div>
              <div className="sc-control">
                <input
                  className="sc-input"
                  type="number" min={1} max={200} step={1}
                  placeholder="global"
                  value={profit.profit_target_pct ?? ''}
                  onChange={e => updateProfit({ profit_target_pct: e.target.value ? Number(e.target.value) : undefined })}
                />
                <span className="sc-input-unit">%</span>
              </div>
            </div>

            <div className="sc-row">
              <div className="sc-label">
                Extended Hours Target
                <div className="sc-label-sub">Lower target for overnight / pre-market</div>
              </div>
              <div className="sc-control">
                <input
                  className="sc-input"
                  type="number" min={1} max={100} step={1}
                  placeholder="global"
                  value={profit.extended_hours_profit_pct ?? ''}
                  onChange={e => updateProfit({ extended_hours_profit_pct: e.target.value ? Number(e.target.value) : undefined })}
                />
                <span className="sc-input-unit">%</span>
              </div>
            </div>
          </div>

          <div className="sc-divider" />

          {/* Shield: chosen with the strategy's 🛡 dropdown (Rapid Shield or
              Day Shield). Per-strategy stop overrides were removed on
              2026-10-31 — a strategy gets its shield's saved values. */}

          {/* ── Strike ────────────────────────────────────────── */}
          <div className="sc-section">
            <div className="sc-section-title">🎯 Strike</div>

            <div className="sc-row">
              <div className="sc-label">
                Instrument
                <div className="sc-label-sub">Override global trade preference</div>
              </div>
              <div className="sc-control">
                <select
                  className="sc-select"
                  value={strike.trade_preference ?? ''}
                  onChange={e => updateStrike({ trade_preference: e.target.value as any || undefined })}
                  style={{ minWidth: 110 }}
                >
                  <option value="">Global default</option>
                  <option value="ES">ES (Futures)</option>
                  <option value="SPX">SPX (Index)</option>
                  <option value="NQ">NQ (Nasdaq Futures)</option>
                  <option value="SPY">SPY (S&amp;P ETF)</option>
                  <option value="QQQ">QQQ (Nasdaq ETF)</option>
                </select>
              </div>
            </div>

            <div className="sc-row">
              <div className="sc-label">
                Delta Override
                <div className="sc-label-sub">Fixed delta instead of session-based</div>
              </div>
              <div className="sc-control">
                {/*
                  The stored value MUST always be representable here.

                  This used to be a fixed list of presets. es_5pt_sniper_call has
                  `strike.delta_override: 0.28` in config.db and the API returns it
                  correctly, but 0.28 was not among the options — so the control
                  could not show the value it was given and displayed
                  "Session-based" instead. The operator's own note on that strategy
                  reads "Delta 0.35 -> 0.28", so it was set deliberately and the UI
                  had been contradicting it ever since. The runtime was right the
                  whole time (DeltaStrikePicker uses 0.28); only the display lied.

                  Any off-preset value is now injected as its own option and
                  labelled as such, so the UI reports what is actually in force.
                */}
                <select
                  className="sc-select"
                  value={strike.delta_override != null ? String(strike.delta_override) : ''}
                  onChange={e => updateStrike({ delta_override: e.target.value ? Number(e.target.value) : null })}
                  style={{ minWidth: 110 }}
                >
                  {deltaOverrideOptions(strike.delta_override).map(o => (
                    <option key={o.value} value={o.value}>{o.label}</option>
                  ))}
                </select>
              </div>
            </div>
          </div>

          <div className="sc-divider" />

          {/* ── Time Window ───────────────────────────────────── */}
          <div className="sc-section">
            <div className="sc-section-title" style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
              <span>⏰ Time Window</span>
              <label className="toggle toggle-sm" style={{ marginLeft: 'auto' }} onClick={e => e.stopPropagation()}>
                <input
                  type="checkbox"
                  checked={timeWindow.enabled ?? false}
                  onChange={e => updateTimeWindow({ enabled: e.target.checked })}
                />
                <span className="slider" />
              </label>
            </div>

            {!(timeWindow.enabled) && (
              <div style={{ fontSize: 10, color: '#475569', fontStyle: 'italic', marginTop: 4 }}>
                Off — entries allowed at any time
              </div>
            )}

            {timeWindow.enabled && (() => {
              // Normalise: migrate legacy single start/end into windows array
              const wins: Array<{ start: string; end: string }> =
                timeWindow.windows?.length
                  ? timeWindow.windows
                  : (timeWindow.start && timeWindow.end ? [{ start: timeWindow.start, end: timeWindow.end }] : [])

              const setWindows = (next: Array<{ start: string; end: string }>) =>
                updateTimeWindow({ windows: next, start: undefined, end: undefined })

              const addWindow = () => setWindows([...wins, { start: '09:30', end: '16:00' }])
              const removeWindow = (i: number) => setWindows(wins.filter((_, idx) => idx !== i))
              const updateWindow = (i: number, patch: Partial<{ start: string; end: string }>) =>
                setWindows(wins.map((w, idx) => idx === i ? { ...w, ...patch } : w))

              const PRESETS = [
                { label: 'Open', start: '09:30', end: '10:30' },
                { label: 'AM', start: '09:30', end: '12:00' },
                { label: 'Midday', start: '11:00', end: '14:00' },
                { label: 'PM', start: '13:00', end: '16:00' },
                { label: 'Power Hr', start: '15:00', end: '16:00' },
              ]

              const togglePreset = (p: { start: string; end: string }) => {
                const exists = wins.some(w => w.start === p.start && w.end === p.end)
                if (exists) setWindows(wins.filter(w => !(w.start === p.start && w.end === p.end)))
                else setWindows([...wins, { start: p.start, end: p.end }])
              }

              return (
                <div style={{ marginTop: 10, display: 'flex', flexDirection: 'column', gap: 10 }}>

                  {/* Preset chips — toggle on/off */}
                  <div>
                    <div style={{ fontSize: 9, color: '#64748b', fontWeight: 600, textTransform: 'uppercase', letterSpacing: 1, marginBottom: 6 }}>
                      Quick Presets <span style={{ fontWeight: 400, color: '#475569' }}>(click to add/remove)</span>
                    </div>
                    <div style={{ display: 'flex', flexWrap: 'wrap', gap: 5 }}>
                      {PRESETS.map(p => {
                        const active = wins.some(w => w.start === p.start && w.end === p.end)
                        return (
                          <button key={p.label} type="button" onClick={() => togglePreset(p)} style={{
                            padding: '4px 10px', fontSize: 10, borderRadius: 5, cursor: 'pointer',
                            border: 'none', fontWeight: 600, whiteSpace: 'nowrap',
                            background: active ? 'rgba(168,85,247,0.2)' : '#1e293b',
                            color: active ? '#c084fc' : '#64748b',
                            outline: active ? '1px solid rgba(168,85,247,0.5)' : '1px solid #334155',
                          }}>
                            {active ? '✓ ' : ''}{p.label}
                            <span style={{ fontSize: 9, fontWeight: 400, marginLeft: 5, color: active ? '#a78bfa' : '#475569' }}>
                              {p.start}–{p.end}
                            </span>
                          </button>
                        )
                      })}
                    </div>
                  </div>

                  {/* Active windows list */}
                  {wins.length > 0 && (
                    <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                      <div style={{ fontSize: 9, color: '#64748b', fontWeight: 600, textTransform: 'uppercase', letterSpacing: 1 }}>
                        Active Windows ({wins.length})
                      </div>
                      {wins.map((w, i) => (
                        <div key={i} style={{ display: 'flex', alignItems: 'center', gap: 8, padding: '6px 8px', background: '#0f172a', borderRadius: 6, border: '1px solid #1e293b' }}>
                          <span style={{ fontSize: 10, color: '#475569', minWidth: 16, textAlign: 'center' }}>{i + 1}</span>
                          <input
                            type="time"
                            value={w.start}
                            onChange={e => updateWindow(i, { start: e.target.value })}
                            style={{ flex: 1, padding: '4px 6px', fontSize: 11, borderRadius: 4, background: '#1e293b', border: '1px solid #334155', color: '#e2e8f0', colorScheme: 'dark', outline: 'none' }}
                          />
                          <span style={{ color: '#475569', fontSize: 12, flexShrink: 0 }}>→</span>
                          <input
                            type="time"
                            value={w.end}
                            onChange={e => updateWindow(i, { end: e.target.value })}
                            style={{ flex: 1, padding: '4px 6px', fontSize: 11, borderRadius: 4, background: '#1e293b', border: '1px solid #334155', color: '#e2e8f0', colorScheme: 'dark', outline: 'none' }}
                          />
                          <button type="button" onClick={() => removeWindow(i)} style={{
                            padding: '2px 7px', fontSize: 11, borderRadius: 4, cursor: 'pointer',
                            border: 'none', background: 'rgba(239,68,68,0.12)', color: '#f87171',
                            outline: '1px solid rgba(239,68,68,0.25)', flexShrink: 0,
                          }}>×</button>
                        </div>
                      ))}
                    </div>
                  )}

                  {/* Add custom window */}
                  <button type="button" onClick={addWindow} style={{
                    padding: '5px 12px', fontSize: 10, borderRadius: 5, cursor: 'pointer',
                    border: 'none', fontWeight: 600, alignSelf: 'flex-start',
                    background: 'rgba(96,165,250,0.1)', color: '#60a5fa',
                    outline: '1px solid rgba(96,165,250,0.25)',
                  }}>
                    + Add Window
                  </button>

                  {/* Summary */}
                  {wins.length > 0 && (
                    <div style={{
                      display: 'flex', alignItems: 'flex-start', gap: 6,
                      padding: '6px 10px', borderRadius: 6,
                      background: 'rgba(96,165,250,0.08)', border: '1px solid rgba(96,165,250,0.2)',
                    }}>
                      <span style={{ fontSize: 13, flexShrink: 0 }}>⏰</span>
                      <span style={{ fontSize: 10, color: '#60a5fa', fontWeight: 600 }}>
                        Entries allowed: {wins.map(w => `${w.start}–${w.end}`).join(' or ')} ET
                      </span>
                    </div>
                  )}

                  {wins.length === 0 && (
                    <div style={{ fontSize: 10, color: '#94a3b8', fontStyle: 'italic' }}>
                      No windows selected — entries allowed at any time
                    </div>
                  )}

                </div>
              )
            })()}
          </div>

          <div className="sc-divider" />

          {/* ── VIX Gate (Issue #17) ──────────────────────────── */}
          <div className="sc-section">
            <div className="sc-section-title">🌡️ VIX Gate</div>

            <div className="sc-row">
              <div className="sc-label">
                VIX Min Entry
                <div className="sc-label-sub">Block entries when VIX is below this level. 0 = disabled.</div>
              </div>
              <div className="sc-control">
                <input
                  className="sc-input"
                  type="number" min={0} max={50} step={0.5}
                  placeholder="0"
                  value={(() => {
                    const se = (sc as any).strategy_engine ?? {}
                    return se.vix_min_entry ?? ''
                  })()}
                  onChange={e => {
                    const val = e.target.value ? Number(e.target.value) : undefined
                    const se = (sc as any).strategy_engine ?? {}
                    update({ strategy_engine: { ...se, vix_min_entry: val } } as any)
                  }}
                />
                <span className="sc-input-unit">VIX</span>
              </div>
            </div>

            <div className="sc-row">
              <div className="sc-label">
                EOD Cutoff
                <div className="sc-label-sub">Stop new entries after this time (ET)</div>
              </div>
              <div className="sc-control">
                <select
                  className="sc-select"
                  value={(() => {
                    const se = (sc as any).strategy_engine ?? {}
                    return se.eod_cutoff_time ?? ''
                  })()}
                  onChange={e => {
                    const se = (sc as any).strategy_engine ?? {}
                    update({ strategy_engine: { ...se, eod_cutoff_time: e.target.value || undefined } } as any)
                  }}
                  style={{ minWidth: 110 }}
                >
                  <option value="">Global default</option>
                  <option value="14:30">2:30 PM</option>
                  <option value="15:00">3:00 PM</option>
                  <option value="15:15">3:15 PM</option>
                  <option value="15:30">3:30 PM</option>
                  <option value="15:45">3:45 PM</option>
                </select>
              </div>
            </div>
          </div>

          <div className="sc-divider" />

          {/* ── Cooldown ──────────────────────────────────────── */}
          <div className="sc-section">
            <div className="sc-section-title">⏱️ Cooldown</div>

            <div className="sc-row">
              <div className="sc-label">
                Trade Cooldown
                <div className="sc-label-sub">Wait this many minutes after a trade before allowing the same strategy to fire again. 0 = use global.</div>
              </div>
              <div className="sc-control">
                <input
                  className="sc-input"
                  type="number" min={0} max={120} step={1}
                  placeholder="global"
                  value={sc.cooldown_minutes ?? ''}
                  onChange={e => update({ cooldown_minutes: e.target.value ? Number(e.target.value) : undefined })}
                />
                <span className="sc-input-unit">min</span>
              </div>
            </div>

            <div className="sc-row">
              <div className="sc-label">
                Loss Cooldown
                <div className="sc-label-sub">Extended cooldown after a losing trade. 0 = use global.</div>
              </div>
              <div className="sc-control">
                <input
                  className="sc-input"
                  type="number" min={0} max={180} step={1}
                  placeholder="global"
                  value={sc.loss_cooldown_minutes ?? ''}
                  onChange={e => update({ loss_cooldown_minutes: e.target.value ? Number(e.target.value) : undefined })}
                />
                <span className="sc-input-unit">min</span>
              </div>
            </div>
          </div>

        </div>
      )}
    </div>
  )
}

function HunterLoopSharedBanner({ onConfigure }: { onConfigure?: () => void }) {
  return (
    <div className="config-hunter-banner">
      <div>
        <div className="config-hunter-banner-title">🎯 HunterLoop Configuration</div>
        <div className="config-hunter-banner-copy">Guards, Gates, and Rapid Test settings are shared across all strategies</div>
      </div>
      {onConfigure && (
        <button className="config-hunter-banner-btn" onClick={onConfigure}>
          Configure Shared Settings
        </button>
      )}
    </div>
  )
}

// ═══════════════════════════════════════════════════════════════════
// VEERA OPTION GATE ROWS — collapsible panel for strategy/lane cards
// ═══════════════════════════════════════════════════════════════════

interface OptionGatewayRowsProps {
  entityId: string
  getValue: (field: string) => unknown
  onUpdate: (field: string, value: unknown) => void
}

function OptionGatewayRows({ entityId, getValue, onUpdate }: OptionGatewayRowsProps) {
  const [expanded, setExpanded] = React.useState(false)

  const getBool = (field: string, def = false) => {
    const v = getValue(field)
    if (v == null) return def
    return Boolean(v)
  }
  const getNum = (field: string, def: number) => {
    const v = getValue(field)
    if (v == null) return def
    return Number(v)
  }
  const getText = (field: string, def: string) => {
    const v = getValue(field)
    if (v == null) return def
    return String(v)
  }

  const enabled  = getBool('option_gw_enabled', false)   // default OFF — must be explicitly enabled per strategy
  const bypass   = getBool('option_gw_bypass', false)
  const moxy     = getBool('option_gw_moxy_enabled', false)
  const ema      = getBool('option_gw_ema_enabled', false)
  const ha       = getBool('option_gw_ha_enabled', false)
  const minBars  = getNum('option_gw_min_bars', 50)
  const tfSecs   = getNum('option_gw_timeframe_seconds', 120)
  const insuf    = getText('option_gw_insufficient_action', 'REJECT')

  // Status summary for collapsed view
  const summaryParts: string[] = []
  if (bypass) { summaryParts.push('⏭ bypass') }
  else if (!enabled) { summaryParts.push('off') }
  else {
    if (moxy)  summaryParts.push('Moxy')
    if (ema)   summaryParts.push('EMA')
    if (ha)    summaryParts.push('HA')
    if (getBool('option_gw_sma18_enabled', false)) {
      summaryParts.push((getBool('option_gw_sma18_price_above', true) ? 'Above SMA18' : 'Under SMA18')
        + (getBool('option_gw_sma18_slope_up', false) ? ' ↑' : ''))
    }
    if (getBool('option_gw_downtrend_block_enabled', false)) summaryParts.push('Downtrend block')
    if (getBool('option_gw_cross_retest_enabled', false)) {
      summaryParts.push(`EMA ${getNum('option_gw_cross_retest_fast', 8)}/${getNum('option_gw_cross_retest_slow', 21)} cross + retest`)
    }
    if (summaryParts.length === 0) summaryParts.push('no checks')
  }

  const accentColor = bypass ? '#64748b' : enabled ? '#06b6d4' : '#334155'

  return (
    <div style={{
      marginTop: 8,
      border: `1px solid ${accentColor}33`,
      borderRadius: 8,
      overflow: 'hidden',
      background: 'rgba(6,182,212,0.02)',
    }}>
      {/* Header */}
      <div
        style={{
          display: 'flex', alignItems: 'center', gap: 8,
          padding: '8px 12px', cursor: 'pointer', userSelect: 'none',
          borderBottom: expanded ? `1px solid ${accentColor}22` : 'none',
          background: expanded ? 'rgba(6,182,212,0.04)' : 'transparent',
        }}
        onClick={() => setExpanded(x => !x)}
      >
        <span style={{ fontSize: 14 }}>🎯</span>
        <span style={{ fontSize: 11, fontWeight: 700, color: accentColor, letterSpacing: 0.3 }}>
          VEERA OPTION GATE
        </span>
        {!expanded && (
          <div style={{ display: 'flex', gap: 4, marginLeft: 4, flexWrap: 'wrap' }}>
            {summaryParts.map(p => (
              <span key={p} style={{
                fontSize: 9, padding: '1px 6px', borderRadius: 3,
                background: 'rgba(6,182,212,0.1)', color: '#67e8f9',
                border: '1px solid rgba(6,182,212,0.2)', fontWeight: 600,
              }}>{p}</span>
            ))}
          </div>
        )}
        <span style={{ marginLeft: 'auto', fontSize: 10, color: '#475569' }}>
          {expanded ? '▲' : '▼'}
        </span>
      </div>

      {/* Expanded body */}
      {expanded && (
        <div style={{ padding: '10px 12px', display: 'flex', flexDirection: 'column', gap: 6 }}>

          {/* Master toggles row */}
          <div style={{ display: 'flex', gap: 12, flexWrap: 'wrap', marginBottom: 4 }}>
            <label style={{ display: 'flex', alignItems: 'center', gap: 6, cursor: 'pointer', fontSize: 11 }}>
              <input type="checkbox" checked={enabled} onChange={e => { onUpdate('option_gw_enabled', e.target.checked); if (!e.target.checked) onUpdate('option_gw_bypass', false) }} />
              <span style={{ color: enabled ? '#06b6d4' : '#64748b', fontWeight: 600 }}>Enabled</span>
            </label>
            <label style={{ display: 'flex', alignItems: 'center', gap: 6, cursor: 'pointer', fontSize: 11 }}>
              <input type="checkbox" checked={bypass} onChange={e => onUpdate('option_gw_bypass', e.target.checked)} disabled={!enabled} />
              <span style={{ color: bypass ? '#f59e0b' : '#64748b', fontWeight: 600 }}>Bypass (skip gate)</span>
            </label>
          </div>

          {enabled && !bypass && (
            <>
              {/* Downtrend block (operator rule 2026-10-31) */}
              <label
                title="Refuse the entry when the 2-min option chart has EMA 50 > EMA 21 > EMA 8 (raw closes) AND Veera Moxy is below the zero line. Works even when the Moxy checks below are off."
                style={{ display: 'flex', alignItems: 'center', gap: 6, cursor: 'pointer', fontSize: 11, padding: '6px 10px', borderRadius: 6, border: '1px solid #ef444466', background: 'rgba(239,68,68,0.05)' }}
              >
                <input
                  type="checkbox"
                  checked={getBool('option_gw_downtrend_block_enabled', false)}
                  onChange={e => onUpdate('option_gw_downtrend_block_enabled', e.target.checked)}
                />
                <span style={{ color: getBool('option_gw_downtrend_block_enabled', false) ? '#ef4444' : '#64748b', fontWeight: 600 }}>
                  🚫 Downtrend block — EMA 50 &gt; 21 &gt; 8 and Moxy below zero
                </span>
              </label>

              {/* SMA 18 on the option chart (retest entry: price under a RISING SMA18) */}
              <div style={{ display: 'flex', gap: 12, flexWrap: 'wrap', alignItems: 'center', fontSize: 11, padding: '6px 10px', borderRadius: 6, border: '1px solid #a855f766', background: 'rgba(168,85,247,0.05)' }}>
                <label style={{ display: 'flex', alignItems: 'center', gap: 6, cursor: 'pointer' }}>
                  <input type="checkbox" checked={getBool('option_gw_sma18_enabled', false)}
                    onChange={e => onUpdate('option_gw_sma18_enabled', e.target.checked)} />
                  <span style={{ color: '#c084fc', fontWeight: 600 }}>SMA 18</span>
                </label>
                {getBool('option_gw_sma18_enabled', false) && (
                  <>
                    <select value={getBool('option_gw_sma18_price_above', true) ? 'above' : 'below'}
                      onChange={e => onUpdate('option_gw_sma18_price_above', e.target.value === 'above')}
                      style={{ padding: '2px 6px', borderRadius: 4, border: '1px solid #334155', background: '#0f172a', color: '#e2e8f0', fontSize: 11 }}>
                      <option value="above">Price above SMA18</option>
                      <option value="below">Price under SMA18 (retest)</option>
                    </select>
                    <label style={{ display: 'flex', alignItems: 'center', gap: 6, cursor: 'pointer' }}
                      title="SMA18 now must be higher than 3 bars ago. With 'Price under SMA18' this is the retest entry; a dip under a falling SMA18 is refused.">
                      <input type="checkbox" checked={getBool('option_gw_sma18_slope_up', false)}
                        onChange={e => onUpdate('option_gw_sma18_slope_up', e.target.checked)} />
                      <span style={{ color: '#94a3b8' }}>SMA18 slope rising</span>
                    </label>
                  </>
                )}
              </div>

              {/* EMA cross + retest (operator rule 2026-10-31: SPX 15m HMA pullback) */}
              <div style={{ display: 'flex', gap: 10, flexWrap: 'wrap', alignItems: 'center', fontSize: 11, padding: '6px 10px', borderRadius: 6, border: '1px solid #22c55e66', background: 'rgba(34,197,94,0.05)' }}>
                <label
                  title="On the option chart: the fast EMA crossed above the slow EMA within the last N bars and is still above it, Veera Moxy momentum is above zero, and the last bar closed at or under the retest line (never above). Regular closes, like TOS MovAvgExponential(CLOSE)."
                  style={{ display: 'flex', alignItems: 'center', gap: 6, cursor: 'pointer' }}>
                  <input type="checkbox" checked={getBool('option_gw_cross_retest_enabled', false)}
                    onChange={e => onUpdate('option_gw_cross_retest_enabled', e.target.checked)} />
                  <span style={{ color: '#4ade80', fontWeight: 600 }}>EMA cross + retest</span>
                </label>
                {getBool('option_gw_cross_retest_enabled', false) && (
                  <>
                    <span style={{ color: '#94a3b8' }}>EMA</span>
                    <input type="number" min={2} max={100} step={1}
                      value={getNum('option_gw_cross_retest_fast', 8)}
                      onChange={e => onUpdate('option_gw_cross_retest_fast', Number(e.target.value))}
                      style={{ width: 46, padding: '2px 6px', borderRadius: 4, border: '1px solid #334155', background: '#0f172a', color: '#e2e8f0', fontSize: 11 }} />
                    <span style={{ color: '#94a3b8' }}>crossed above EMA</span>
                    <input type="number" min={3} max={200} step={1}
                      value={getNum('option_gw_cross_retest_slow', 21)}
                      onChange={e => onUpdate('option_gw_cross_retest_slow', Number(e.target.value))}
                      style={{ width: 46, padding: '2px 6px', borderRadius: 4, border: '1px solid #334155', background: '#0f172a', color: '#e2e8f0', fontSize: 11 }} />
                    <span style={{ color: '#94a3b8' }}>within</span>
                    <input type="number" min={1} max={120} step={1}
                      value={getNum('option_gw_cross_retest_window_bars', 15)}
                      onChange={e => onUpdate('option_gw_cross_retest_window_bars', Number(e.target.value))}
                      style={{ width: 46, padding: '2px 6px', borderRadius: 4, border: '1px solid #334155', background: '#0f172a', color: '#e2e8f0', fontSize: 11 }} />
                    <span style={{ color: '#94a3b8' }}>bars, close at/under</span>
                    <select value={getText('option_gw_cross_retest_line', 'ema_or_sma')}
                      onChange={e => onUpdate('option_gw_cross_retest_line', e.target.value)}
                      style={{ padding: '2px 6px', borderRadius: 4, border: '1px solid #334155', background: '#0f172a', color: '#e2e8f0', fontSize: 11 }}>
                      <option value="ema_or_sma">slow EMA or SMA18</option>
                      <option value="ema">slow EMA</option>
                      <option value="sma">SMA18</option>
                    </select>
                    <label title="The close may sit at most this % above the line. 0 = at or under it, never extended."
                      style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
                      <span style={{ color: '#94a3b8' }}>max above %</span>
                      <input type="number" min={0} max={20} step={0.5}
                        value={getNum('option_gw_cross_retest_max_above_pct', 0)}
                        onChange={e => onUpdate('option_gw_cross_retest_max_above_pct', Number(e.target.value))}
                        style={{ width: 50, padding: '2px 6px', borderRadius: 4, border: '1px solid #334155', background: '#0f172a', color: '#e2e8f0', fontSize: 11 }} />
                    </label>
                    <label style={{ display: 'flex', alignItems: 'center', gap: 4, cursor: 'pointer' }}>
                      <input type="checkbox" checked={getBool('option_gw_cross_retest_moxy_zero', true)}
                        onChange={e => onUpdate('option_gw_cross_retest_moxy_zero', e.target.checked)} />
                      <span style={{ color: '#94a3b8' }}>Moxy above zero</span>
                    </label>
                    <label style={{ display: 'flex', alignItems: 'center', gap: 4, cursor: 'pointer' }}
                      title="SMA18 now must be higher than 3 bars ago.">
                      <input type="checkbox" checked={getBool('option_gw_cross_retest_sma_rising', false)}
                        onChange={e => onUpdate('option_gw_cross_retest_sma_rising', e.target.checked)} />
                      <span style={{ color: '#94a3b8' }}>SMA18 rising</span>
                    </label>
                    <label title="0 = always wait for the retest. N > 0 = a cross in the last N bars is itself the entry; older crosses still need the close at/under the line."
                      style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
                      <span style={{ color: '#94a3b8' }}>or buy at the cross (bars)</span>
                      <input type="number" min={0} max={5} step={1}
                        value={getNum('option_gw_cross_retest_at_cross_bars', 0)}
                        onChange={e => onUpdate('option_gw_cross_retest_at_cross_bars', Number(e.target.value))}
                        style={{ width: 42, padding: '2px 6px', borderRadius: 4, border: '1px solid #334155', background: '#0f172a', color: '#e2e8f0', fontSize: 11 }} />
                    </label>
                  </>
                )}
              </div>

              {/* Re-check interval after a NO_GO (pullback entries re-check every 2-min bar) */}
              <label
                title="Seconds before VOG evaluates the same strike again after a NO_GO. 300 = default. Pullback entries (price under SMA18) need ~110 so the next 2-min bar is checked."
                style={{ display: 'flex', alignItems: 'center', gap: 6, fontSize: 11, padding: '4px 10px' }}
              >
                <span style={{ color: '#94a3b8', fontWeight: 600 }}>Re-check after NO_GO (s)</span>
                <input
                  type="number" min={30} max={1800} step={10}
                  value={getNum('option_gw_no_go_cooldown_seconds', 300)}
                  onChange={e => onUpdate('option_gw_no_go_cooldown_seconds', Number(e.target.value))}
                  style={{ width: 70, padding: '2px 6px', borderRadius: 4, border: '1px solid #334155', background: '#0f172a', color: '#e2e8f0', fontSize: 11 }}
                />
              </label>

              {/* Operational settings */}
              <div style={{
                display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 8,
                padding: '8px 10px', background: 'rgba(0,0,0,0.15)', borderRadius: 6,
              }}>
                <div>
                  <div style={{ fontSize: 9, color: '#64748b', marginBottom: 3 }}>Min Bars Required</div>
                  <input
                    type="number" min={10} max={200} step={5}
                    value={minBars}
                    onChange={e => onUpdate('option_gw_min_bars', Number(e.target.value))}
                    style={{ width: '100%', padding: '4px 8px', borderRadius: 4, border: '1px solid #334155', background: '#0f172a', color: '#e2e8f0', fontSize: 12 }}
                  />
                  <div style={{ fontSize: 8, color: '#475569', marginTop: 2 }}>2m bars needed (50 = 100 min)</div>
                </div>
                <div>
                  <div style={{ fontSize: 9, color: '#64748b', marginBottom: 3 }}>Bar Timeframe</div>
                  <select
                    value={tfSecs}
                    onChange={e => onUpdate('option_gw_timeframe_seconds', Number(e.target.value))}
                    style={{ width: '100%', padding: '4px 8px', borderRadius: 4, border: '1px solid #334155', background: '#0f172a', color: '#e2e8f0', fontSize: 12 }}
                  >
                    <option value={120}>2 minutes (default)</option>
                    <option value={300}>5 minutes</option>
                  </select>
                </div>
                <div>
                  <div style={{ fontSize: 9, color: '#64748b', marginBottom: 3 }}>Insufficient Data</div>
                  <select
                    value={insuf}
                    onChange={e => onUpdate('option_gw_insufficient_action', e.target.value)}
                    style={{ width: '100%', padding: '4px 8px', borderRadius: 4, border: '1px solid #334155', background: '#0f172a', color: '#e2e8f0', fontSize: 12 }}
                  >
                    <option value="REJECT">REJECT (block trade)</option>
                    <option value="BYPASS">BYPASS (skip check)</option>
                  </select>
                </div>
              </div>

              {/* Conditions grid */}
              <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr 1fr', gap: 6, marginTop: 4 }}>

                {/* Moxy column */}
                <div style={{ padding: '8px', borderRadius: 6, border: `1px solid ${moxy ? '#00bcd466' : '#33415566'}`, background: moxy ? 'rgba(0,188,212,0.04)' : 'rgba(0,0,0,0.1)' }}>
                  <label style={{ display: 'flex', alignItems: 'center', gap: 5, cursor: 'pointer', marginBottom: 6 }}>
                    <input type="checkbox" checked={moxy} onChange={e => onUpdate('option_gw_moxy_enabled', e.target.checked)} />
                    <span style={{ fontSize: 10, fontWeight: 700, color: moxy ? '#00bcd4' : '#475569' }}>🌊 Moxy</span>
                  </label>
                  {moxy && (
                    <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
                      {[
                        ['option_gw_moxy_mom',   'MOM = BULL',    true],
                        ['option_gw_moxy_accel', 'ACCEL = UP',    true],
                        ['option_gw_moxy_zero',  'ZERO > 0 line', false],
                      ].map(([field, label, def]) => (
                        <label key={String(field)} style={{ display: 'flex', alignItems: 'center', gap: 4, cursor: 'pointer', fontSize: 10 }}>
                          <input type="checkbox" checked={getBool(String(field), Boolean(def))} onChange={e => onUpdate(String(field), e.target.checked)} />
                          <span style={{ color: '#94a3b8' }}>{String(label)}</span>
                        </label>
                      ))}
                      <div style={{ marginTop: 4, paddingTop: 4, borderTop: '1px solid #1e293b' }}>
                        <div style={{ fontSize: 8, color: '#475569', marginBottom: 2 }}>Params: Fast/Slow/Signal/ATR</div>
                        <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 3 }}>
                          {[
                            ['option_gw_moxy_fast_length',   12, 'F'],
                            ['option_gw_moxy_slow_length',   26, 'S'],
                            ['option_gw_moxy_signal_length',  9, 'Sig'],
                            ['option_gw_moxy_atr_length',    14, 'ATR'],
                          ].map(([field, def, lbl]) => (
                            <div key={String(field)} style={{ display: 'flex', alignItems: 'center', gap: 3 }}>
                              <span style={{ fontSize: 8, color: '#475569', width: 18 }}>{String(lbl)}</span>
                              <input
                                type="number" min={1} max={100}
                                value={getNum(String(field), Number(def))}
                                onChange={e => onUpdate(String(field), Number(e.target.value))}
                                style={{ width: '100%', padding: '2px 4px', borderRadius: 3, border: '1px solid #1e293b', background: '#0f172a', color: '#94a3b8', fontSize: 10 }}
                              />
                            </div>
                          ))}
                        </div>
                      </div>
                    </div>
                  )}
                </div>

                {/* EMA column */}
                <div style={{ padding: '8px', borderRadius: 6, border: `1px solid ${ema ? '#f59e0b66' : '#33415566'}`, background: ema ? 'rgba(245,158,11,0.04)' : 'rgba(0,0,0,0.1)' }}>
                  <label style={{ display: 'flex', alignItems: 'center', gap: 5, cursor: 'pointer', marginBottom: 6 }}>
                    <input type="checkbox" checked={ema} onChange={e => onUpdate('option_gw_ema_enabled', e.target.checked)} />
                    <span style={{ fontSize: 10, fontWeight: 700, color: ema ? '#f59e0b' : '#475569' }}>📈 EMA Fan</span>
                  </label>
                  {ema && (
                    <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
                      {[
                        ['option_gw_ema_8_vs_21',  'EMA 8 > 21',    true],
                        ['option_gw_ema_21_vs_50', 'EMA 21 > 50',   true],
                        ['option_gw_ema_slope_8',  'EMA 8 slope ↑', false],
                      ].map(([field, label, def]) => (
                        <label key={String(field)} style={{ display: 'flex', alignItems: 'center', gap: 4, cursor: 'pointer', fontSize: 10 }}>
                          <input type="checkbox" checked={getBool(String(field), Boolean(def))} onChange={e => onUpdate(String(field), e.target.checked)} />
                          <span style={{ color: '#94a3b8' }}>{String(label)}</span>
                        </label>
                      ))}
                      {getBool('option_gw_ema_slope_8', false) && (
                        <div style={{ marginTop: 3 }}>
                          <div style={{ fontSize: 8, color: '#475569', marginBottom: 2 }}>Min slope</div>
                          <input
                            type="number" min={0} max={1} step={0.01}
                            value={getNum('option_gw_ema_slope_8_min', 0)}
                            onChange={e => onUpdate('option_gw_ema_slope_8_min', Number(e.target.value))}
                            style={{ width: '100%', padding: '2px 4px', borderRadius: 3, border: '1px solid #1e293b', background: '#0f172a', color: '#94a3b8', fontSize: 10 }}
                          />
                        </div>
                      )}
                    </div>
                  )}
                </div>

                {/* HA column */}
                <div style={{ padding: '8px', borderRadius: 6, border: `1px solid ${ha ? '#4ade8066' : '#33415566'}`, background: ha ? 'rgba(74,222,128,0.04)' : 'rgba(0,0,0,0.1)' }}>
                  <label style={{ display: 'flex', alignItems: 'center', gap: 5, cursor: 'pointer', marginBottom: 6 }}>
                    <input type="checkbox" checked={ha} onChange={e => onUpdate('option_gw_ha_enabled', e.target.checked)} />
                    <span style={{ fontSize: 10, fontWeight: 700, color: ha ? '#4ade80' : '#475569' }}>🕯 Heikin-Ashi</span>
                  </label>
                  {ha && (
                    <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
                      <label style={{ display: 'flex', alignItems: 'center', gap: 4, cursor: 'pointer', fontSize: 10 }}>
                        <input
                          type="checkbox"
                          checked={getBool('option_gw_ha_direction', true)}
                          onChange={e => onUpdate('option_gw_ha_direction', e.target.checked)}
                        />
                        <span style={{ color: '#94a3b8' }}>Require bullish bars</span>
                      </label>
                      {getBool('option_gw_ha_direction', true) && (
                        <div>
                          <div style={{ fontSize: 8, color: '#475569', marginBottom: 2 }}>Lookback bars</div>
                          <input
                            type="number" min={1} max={5} step={1}
                            value={getNum('option_gw_ha_lookback', 2)}
                            onChange={e => onUpdate('option_gw_ha_lookback', Number(e.target.value))}
                            style={{ width: '100%', padding: '2px 4px', borderRadius: 3, border: '1px solid #1e293b', background: '#0f172a', color: '#94a3b8', fontSize: 10 }}
                          />
                        </div>
                      )}
                    </div>
                  )}
                </div>
              </div>

              {/* Status badge */}
              <div style={{ fontSize: 9, color: '#475569', marginTop: 4, padding: '4px 8px', background: 'rgba(6,182,212,0.04)', borderRadius: 4, border: '1px solid rgba(6,182,212,0.1)' }}>
                💡 <strong style={{ color: '#67e8f9' }}>Per-strategy</strong> — this config applies only to <strong style={{ color: '#67e8f9' }}>{entityId}</strong>. Each strategy has its own gateway settings. Other strategies are not affected.
              </div>
            </>
          )}

          {bypass && (
            <div style={{ fontSize: 10, color: '#f59e0b', padding: '6px 8px', background: 'rgba(245,158,11,0.08)', borderRadius: 4, border: '1px solid rgba(245,158,11,0.2)' }}>
              ⏭ Gateway bypassed — options are not chart-evaluated for this {entityId.includes('lane') ? 'lane' : 'strategy'}. All entries skip directly to wealth sizing.
            </div>
          )}
          {!enabled && (
            <div style={{ fontSize: 10, color: '#64748b', padding: '6px 8px', background: 'rgba(100,116,139,0.06)', borderRadius: 4, border: '1px solid rgba(100,116,139,0.1)' }}>
              Veera Option Gate disabled — inherits from strategy defaults or uses system bypass.
            </div>
          )}
        </div>
      )}
    </div>
  )
}


function VeeraRuleRows<T extends StrategyLane | VeeraStrategy>({
  enabled,
  getValue,
  getFloat,
  onEnabledChange,
  onToggle,
  onUpdateFloat,
  engineId,
}: {
  enabled: boolean
  getValue: (field: SharedVeeraRuleField) => boolean
  getFloat: (field: string) => number
  onEnabledChange: (next: boolean) => void
  onToggle: (field: Exclude<SharedVeeraRuleField, 'veera_rules_enabled'>, next: boolean) => void
  onUpdateFloat: (field: string, next: number) => void
  engineId?: string
}) {
  // Veera Strategy Rules are available for all strategies regardless of engine
  const [expanded, setExpanded] = React.useState(false)

  const trendRules       = VEERA_RULE_SPECS.filter(spec => spec.group === 'Trend Filters')
  const crossMarketRules = VEERA_RULE_SPECS.filter(spec => spec.group === 'Cross-Market')
  const riskGuardRules   = VEERA_RULE_SPECS.filter(spec => spec.group === 'Risk Guards')
  const trendDecisionRules = VEERA_RULE_SPECS.filter(spec => spec.group === 'Trend Decision')
  const sma18Rules       = VEERA_RULE_SPECS.filter(spec => spec.group === 'SMA 18')
  const haRules          = VEERA_RULE_SPECS.filter(spec => spec.group === 'Heikin-Ashi')
  const volumeRules      = VEERA_RULE_SPECS.filter(spec => spec.group === 'Volume')
  const moxyRules        = VEERA_RULE_SPECS.filter(spec => spec.group === 'Veera Moxy')
  const emaStackRules    = VEERA_RULE_SPECS.filter(spec => spec.group === 'EMA Stack')
  const allRules = [...trendRules, ...crossMarketRules, ...riskGuardRules, ...trendDecisionRules, ...sma18Rules, ...haRules, ...volumeRules, ...moxyRules, ...emaStackRules]
  const selectedRules = allRules.filter(r => getValue(r.key))
  const selectedCount = selectedRules.length

  return (
    <div className="lane-veera-rules">
      {/* Header row — always visible */}
      <div
        className="lane-veera-rules-header"
        style={{ cursor: 'pointer', userSelect: 'none' }}
        onClick={e => {
          // Don't toggle expand when clicking the master checkbox itself
          if ((e.target as HTMLElement).tagName !== 'INPUT') setExpanded(x => !x)
        }}
      >
        <div className="lane-veera-rules-title">
          <input
            type="checkbox"
            checked={enabled}
            onChange={e => onEnabledChange(e.target.checked)}
            onClick={e => e.stopPropagation()}
          />
          <span>📋 Veera Strategy Rules</span>
          {/* Selected chips — shown when collapsed */}
          {!expanded && selectedCount > 0 && (
            <div style={{ display: 'flex', flexWrap: 'wrap', gap: 3, marginLeft: 6 }}>
              {selectedRules.map(r => (
                <span key={r.key} style={{
                  fontSize: 9, padding: '1px 5px', borderRadius: 3,
                  background: 'rgba(255,255,255,0.06)', border: `1px solid ${r.color}44`,
                  color: r.color, fontWeight: 600, whiteSpace: 'nowrap',
                }}>
                  {r.label}
                </span>
              ))}
            </div>
          )}
          {!expanded && selectedCount === 0 && (
            <span style={{ fontSize: 9, color: '#475569', marginLeft: 6, fontStyle: 'italic' }}>none selected</span>
          )}
        </div>
        <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexShrink: 0 }}>
          {!enabled && <span style={{ fontSize: 9, color: '#64748b', fontStyle: 'italic' }}>disabled</span>}
          <span style={{ fontSize: 10, color: '#475569' }}>{expanded ? '▲' : '▼'}</span>
        </div>
      </div>

      {/* Expanded full list */}
      {expanded && (
        <div className="lane-veera-rules-list" style={{ marginTop: 8 }}>
          <div style={{ fontSize: 9, color: '#64748b', marginBottom: 4, textTransform: 'uppercase', letterSpacing: 0.5 }}>Trend Filters</div>
          {trendRules.map(rule => {
            const checked = getValue(rule.key)
            return (
              <label key={rule.key} className={`lane-prefilter ${checked ? 'enabled' : 'disabled'}`}>
                <input type="checkbox" checked={checked} onChange={e => onToggle(rule.key, e.target.checked)} />
                <span style={{ color: rule.color }}>{rule.label}</span>
              </label>
            )
          })}
          <div className="lane-cross-market-title">Cross-Market (10m)</div>
          {crossMarketRules.map(rule => {
            const checked = getValue(rule.key)
            return (
              <label key={rule.key} className={`lane-prefilter ${checked ? 'enabled' : 'disabled'}`}>
                <input type="checkbox" checked={checked} onChange={e => onToggle(rule.key, e.target.checked)} />
                <span style={{ color: rule.color }}>{rule.label}</span>
              </label>
            )
          })}
          <div className="lane-cross-market-title" style={{ marginTop: 8, color: '#fb923c' }}>Risk Guards</div>
          {riskGuardRules.map(rule => {
            const checked = getValue(rule.key)
            return (
              <label key={rule.key} className={`lane-prefilter ${checked ? 'enabled' : 'disabled'}`} title="Blocks entries when price surged AND is still extended from EMA21. Allows retest entries. Safe for regular trades.">
                <input type="checkbox" checked={checked} onChange={e => onToggle(rule.key, e.target.checked)} />
                <span style={{ color: rule.color }}>{rule.label}</span>
                <span style={{ fontSize: 9, color: '#94a3b8', marginLeft: 4 }}>velocity + extension check</span>
              </label>
            )
          })}
          <div className="lane-cross-market-title" style={{ marginTop: 8, color: '#c9a84c' }}>Trend Decision</div>
          {trendDecisionRules.map(rule => {
            const checked = getValue(rule.key)
            return (
              <label key={rule.key} className={`lane-prefilter ${checked ? 'enabled' : 'disabled'}`} title={rule.hint}>
                <input type="checkbox" checked={checked} onChange={e => onToggle(rule.key, e.target.checked)} />
                <span style={{ color: rule.color }}>{rule.label}</span>
              </label>
            )
          })}
          <div className="lane-cross-market-title" style={{ marginTop: 8, color: '#60a5fa' }}>SMA 18 (trading instrument)</div>
          <div style={{ fontSize: 9, color: '#64748b', marginBottom: 4, paddingLeft: 2 }}>
            Price above/below SMA18 AND slope confirms direction — both required
          </div>
          {sma18Rules.map(rule => {
            const checked = getValue(rule.key)
            return (
              <label key={rule.key} className={`lane-prefilter ${checked ? 'enabled' : 'disabled'}`} title={rule.hint}>
                <input type="checkbox" checked={checked} onChange={e => onToggle(rule.key, e.target.checked)} />
                <span style={{ color: rule.color }}>{rule.label}</span>
              </label>
            )
          })}
          <div className="lane-cross-market-title" style={{ marginTop: 8, color: '#4ade80' }}>Heikin-Ashi (trading instrument)</div>
          <div style={{ fontSize: 9, color: '#64748b', marginBottom: 4, paddingLeft: 2 }}>
            HA candles smoother than raw candles — Green for CALL, Red for PUT. Lookback: 1–3 bars
          </div>
          {haRules.map(rule => {
            const checked = getValue(rule.key)
            return (
              <label key={rule.key} className={`lane-prefilter ${checked ? 'enabled' : 'disabled'}`} title={rule.hint}>
                <input type="checkbox" checked={checked} onChange={e => onToggle(rule.key, e.target.checked)} />
                <span style={{ color: rule.color }}>{rule.label}</span>
              </label>
            )
          })}
          <div className="lane-cross-market-title" style={{ marginTop: 8, color: '#94a3b8' }}>Volume (trading instrument)</div>
          {volumeRules.map(rule => {
            const checked = getValue(rule.key)
            return (
              <label key={rule.key} className={`lane-prefilter ${checked ? 'enabled' : 'disabled'}`} title={rule.hint}>
                <input type="checkbox" checked={checked} onChange={e => onToggle(rule.key, e.target.checked)} />
                <span style={{ color: rule.color }}>{rule.label}</span>
              </label>
            )
          })}
          <div className="lane-cross-market-title" style={{ marginTop: 8, color: '#00bcd4' }}>Veera Moxy V2 (trading instrument)</div>
          <div style={{ fontSize: 9, color: '#64748b', marginBottom: 4, paddingLeft: 2 }}>
            ATR-normalized MACD: Blue line = momentum, Yellow = signal. MOM/ACCEL/ZERO checked independently per strategy.
          </div>
          {moxyRules.map(rule => {
            const tfEnabled = getValue(rule.key)
            const tfKey = rule.key.replace('veera_rule_moxy_', '').replace('_enabled', '') as '2m' | '5m' | '10m' | '30m'
            const momKey   = `veera_rule_moxy_${tfKey}_mom`   as Exclude<SharedVeeraRuleField, 'veera_rules_enabled'>
            const accelKey = `veera_rule_moxy_${tfKey}_accel` as Exclude<SharedVeeraRuleField, 'veera_rules_enabled'>
            const zeroKey  = `veera_rule_moxy_${tfKey}_zero`  as Exclude<SharedVeeraRuleField, 'veera_rules_enabled'>
            const slopeKey = `veera_rule_moxy_${tfKey}_slope` as Exclude<SharedVeeraRuleField, 'veera_rules_enabled'>
            const slopeMinKey = `veera_rule_moxy_${tfKey}_slope_min`
            const momOn   = getValue(momKey)
            const accelOn = getValue(accelKey)
            const zeroOn  = getValue(zeroKey)
            const slopeOn = getValue(slopeKey)
            const slopeMinVal = getFloat(slopeMinKey)
            return (
              <div key={rule.key} style={{
                marginBottom: 4, padding: '5px 8px', borderRadius: 6,
                background: tfEnabled ? 'rgba(0,188,212,0.05)' : 'rgba(255,255,255,0.02)',
                border: tfEnabled ? '1px solid rgba(0,188,212,0.2)' : '1px solid rgba(255,255,255,0.04)',
                transition: 'all 0.15s',
              }}>
                <label style={{ display: 'flex', alignItems: 'center', gap: 6, cursor: 'pointer', userSelect: 'none' }}>
                  <input type="checkbox" checked={tfEnabled} onChange={e => onToggle(rule.key, e.target.checked)} />
                  <span style={{ color: tfEnabled ? rule.color : '#475569', fontWeight: 700, fontSize: 11 }}>
                    {rule.label}
                  </span>
                  {tfEnabled && (
                    <span style={{ fontSize: 9, color: '#64748b', marginLeft: 4, fontStyle: 'italic' }}>
                      {[momOn && 'MOM', accelOn && 'ACCEL', zeroOn && 'ZERO', slopeOn && 'SLOPE'].filter(Boolean).join(' + ') || '(no conditions)'}
                    </span>
                  )}
                </label>
                {tfEnabled && (
                  <div style={{ display: 'flex', gap: 6, marginTop: 5, paddingLeft: 20, flexWrap: 'wrap' }}>
                    <label style={{
                      display: 'flex', alignItems: 'center', gap: 4, cursor: 'pointer',
                      padding: '3px 8px', borderRadius: 4, userSelect: 'none',
                      background: momOn ? 'rgba(34,197,94,0.1)' : 'rgba(255,255,255,0.03)',
                      border: momOn ? '1px solid rgba(34,197,94,0.35)' : '1px solid rgba(255,255,255,0.06)',
                    }}>
                      <input type="checkbox" checked={momOn} onChange={e => onToggle(momKey, e.target.checked)} />
                      <span style={{ fontSize: 10, color: momOn ? '#22c55e' : '#475569', fontWeight: 700 }}>MOM</span>
                      <span style={{ fontSize: 9, color: '#475569' }}>blue&gt;yellow</span>
                    </label>
                    <label style={{
                      display: 'flex', alignItems: 'center', gap: 4, cursor: 'pointer',
                      padding: '3px 8px', borderRadius: 4, userSelect: 'none',
                      background: accelOn ? 'rgba(34,197,94,0.1)' : 'rgba(255,255,255,0.03)',
                      border: accelOn ? '1px solid rgba(34,197,94,0.35)' : '1px solid rgba(255,255,255,0.06)',
                    }}>
                      <input type="checkbox" checked={accelOn} onChange={e => onToggle(accelKey, e.target.checked)} />
                      <span style={{ fontSize: 10, color: accelOn ? '#22c55e' : '#475569', fontWeight: 700 }}>ACCEL</span>
                      <span style={{ fontSize: 9, color: '#475569' }}>hist growing</span>
                    </label>
                    <label style={{
                      display: 'flex', alignItems: 'center', gap: 4, cursor: 'pointer',
                      padding: '3px 8px', borderRadius: 4, userSelect: 'none',
                      background: zeroOn ? 'rgba(251,191,36,0.1)' : 'rgba(255,255,255,0.03)',
                      border: zeroOn ? '1px solid rgba(251,191,36,0.35)' : '1px solid rgba(255,255,255,0.06)',
                    }}>
                      <input type="checkbox" checked={zeroOn} onChange={e => onToggle(zeroKey, e.target.checked)} />
                      <span style={{ fontSize: 10, color: zeroOn ? '#fbbf24' : '#475569', fontWeight: 700 }}>ZERO</span>
                      <span style={{ fontSize: 9, color: '#475569' }}>mom&gt;0 line</span>
                    </label>
                    <label style={{
                      display: 'flex', alignItems: 'center', gap: 4, cursor: 'pointer',
                      padding: '3px 8px', borderRadius: 4, userSelect: 'none',
                      background: slopeOn ? 'rgba(167,139,250,0.1)' : 'rgba(255,255,255,0.03)',
                      border: slopeOn ? '1px solid rgba(167,139,250,0.35)' : '1px solid rgba(255,255,255,0.06)',
                    }}>
                      <input type="checkbox" checked={slopeOn} onChange={e => onToggle(slopeKey, e.target.checked)} />
                      <span style={{ fontSize: 10, color: slopeOn ? '#a78bfa' : '#475569', fontWeight: 700 }}>SLOPE</span>
                      <span style={{ fontSize: 9, color: '#475569' }}>blue rising</span>
                    </label>
                  </div>
                )}
                {/* Slope minimum threshold — separate row, full width, only when slope is on */}
                {tfEnabled && slopeOn && (
                  <div style={{
                    display: 'flex', alignItems: 'center', gap: 8,
                    marginTop: 5, paddingLeft: 20,
                    padding: '4px 10px 4px 24px',
                    background: 'rgba(167,139,250,0.05)',
                    borderRadius: 4,
                    border: '1px solid rgba(167,139,250,0.15)',
                  }}>
                    <span style={{ fontSize: 9, color: '#a78bfa', fontWeight: 700, whiteSpace: 'nowrap' }}>
                      SLOPE min threshold
                    </span>
                    <span style={{ fontSize: 9, color: '#64748b', flex: 1 }}>
                      Blue line must rise by at least this amount per bar (ATR-normalized units). 0.00 = any tick up.
                    </span>
                    <input
                      type="number"
                      min={0} max={2} step={0.01}
                      value={slopeMinVal}
                      onClick={e => e.stopPropagation()}
                      onChange={e => {
                        const v = parseFloat(e.target.value)
                        onUpdateFloat(slopeMinKey, isNaN(v) ? 0.0 : Math.max(0, Math.min(2, v)))
                      }}
                      style={{
                        width: 72, padding: '3px 7px', borderRadius: 4, flexShrink: 0,
                        background: '#0f172a', border: '1px solid rgba(167,139,250,0.45)',
                        color: '#a78bfa', fontSize: 11, fontFamily: "'SF Mono','Fira Code',monospace",
                        fontWeight: 700, textAlign: 'right', outline: 'none',
                      }}
                    />
                  </div>
                )}
              </div>
            )
          })}

          {/* ── EMA 8/21/50 Stack ─────────────────────────────────────────── */}
          <div className="lane-cross-market-title" style={{ marginTop: 8, color: '#f59e0b' }}>EMA 8/21/50 Stack (trading instrument)</div>
          <div style={{ fontSize: 9, color: '#64748b', marginBottom: 4, paddingLeft: 2 }}>
            9 independent conditions: price vs EMA, EMA vs EMA alignment, and EMA slope. Enable a timeframe then select which checks matter for your strategy.
          </div>
          {emaStackRules.map(rule => {
            const tfEnabled = getValue(rule.key)
            const tfKey = rule.key.replace('veera_rule_ema_', '').replace('_enabled', '') as '2m' | '5m'
            type EmaSubKey = Exclude<SharedVeeraRuleField, 'veera_rules_enabled'>
            const k = (s: string) => `veera_rule_ema_${tfKey}_${s}` as EmaSubKey
            const boolVal = (s: string) => getValue(k(s))
            const floatKey = (s: string) => `veera_rule_ema_${tfKey}_${s}`
            const conditions = [
              { key: k('price_vs_8'),    label: 'P > EMA8',    hint: 'Price above EMA8 (trend-aligned)',  group: 'price', color: '#fbbf24' },
              { key: k('price_vs_21'),   label: 'P > EMA21',   hint: 'Price above EMA21 (trend-aligned)', group: 'price', color: '#f59e0b' },
              { key: k('price_vs_50'),   label: 'P > EMA50',   hint: 'Price above EMA50 (trend-aligned)', group: 'price', color: '#d97706' },
              { key: k('price_below_8'),  label: 'P < EMA8',   hint: 'Price BELOW EMA8 — CALL: mean-reversion pullback · PUT: overshoot bounce', group: 'below', color: '#f87171' },
              { key: k('price_below_21'), label: 'P < EMA21',  hint: 'Price BELOW EMA21 — CALL: pullback into 21 · PUT: bounce off 21',          group: 'below', color: '#ef4444' },
              { key: k('price_below_50'), label: 'P < EMA50',  hint: 'Price BELOW EMA50 — CALL: mean-reversion entry (e.g. Moxy MR setup) · PUT: bounce off 50', group: 'below', color: '#dc2626' },
              { key: k('8_vs_21'),      label: 'EMA8 > 21',  hint: 'EMA8 above EMA21',         group: 'align', color: '#34d399' },
              { key: k('8_vs_50'),      label: 'EMA8 > 50',  hint: 'EMA8 above EMA50',         group: 'align', color: '#10b981' },
              { key: k('21_vs_50'),     label: 'EMA21 > 50', hint: 'EMA21 above EMA50 — structure bullish (CALL) / bearish (PUT)', group: 'align', color: '#059669' },
              { key: k('slope_8'),      label: 'Slope EMA8', hint: 'EMA8 slope rising (PUT: falling)', group: 'slope', color: '#a78bfa', floatField: floatKey('slope_8_min')  },
              { key: k('slope_21'),     label: 'Slope EMA21',hint: 'EMA21 slope rising (PUT: falling)',group: 'slope', color: '#8b5cf6', floatField: floatKey('slope_21_min') },
              { key: k('slope_50'),     label: 'Slope EMA50',hint: 'EMA50 slope rising (PUT: falling)',group: 'slope', color: '#7c3aed', floatField: floatKey('slope_50_min') },
            ] as Array<{ key: EmaSubKey; label: string; hint: string; group: string; color: string; floatField?: string }>

            return (
              <div key={rule.key} style={{
                marginBottom: 5, padding: '5px 8px', borderRadius: 6,
                background: tfEnabled ? 'rgba(245,158,11,0.04)' : 'rgba(255,255,255,0.02)',
                border: tfEnabled ? '1px solid rgba(245,158,11,0.2)' : '1px solid rgba(255,255,255,0.04)',
                transition: 'all 0.15s',
              }}>
                {/* Master toggle row */}
                <label style={{ display: 'flex', alignItems: 'center', gap: 6, cursor: 'pointer', userSelect: 'none' }}>
                  <input type="checkbox" checked={tfEnabled} onChange={e => onToggle(rule.key, e.target.checked)} />
                  <span style={{ color: tfEnabled ? rule.color : '#475569', fontWeight: 700, fontSize: 11 }}>
                    {rule.label}
                  </span>
                  {tfEnabled && (
                    <span style={{ fontSize: 9, color: '#64748b', marginLeft: 4, fontStyle: 'italic' }}>
                      {conditions.filter(c => boolVal(c.key.replace(`veera_rule_ema_${tfKey}_`, ''))).map(c => c.label).join(' + ') || '(no conditions)'}
                    </span>
                  )}
                </label>

                {/* Sub-condition chips — shown when timeframe enabled */}
                {tfEnabled && (
                  <div style={{ marginTop: 6, paddingLeft: 20 }}>
                    {/* Group headers + chips */}
                    {(['price', 'below', 'align', 'slope'] as const).map(grp => {
                      const grpLabel = grp === 'price' ? 'Price > EMA (trend)' : grp === 'below' ? 'Price < EMA (mean-reversion)' : grp === 'align' ? 'EMA Alignment' : 'EMA Slope'
                      const grpColor = grp === 'price' ? '#f59e0b' : grp === 'below' ? '#f87171' : grp === 'align' ? '#34d399' : '#a78bfa'
                      const grpItems = conditions.filter(c => c.group === grp)
                      return (
                        <div key={grp} style={{ marginBottom: 5 }}>
                          <div style={{ fontSize: 8, color: grpColor, fontWeight: 700, letterSpacing: '0.8px', textTransform: 'uppercase', marginBottom: 3 }}>
                            {grpLabel}
                            {grp === 'price' && <span style={{ color: '#475569', fontWeight: 400, marginLeft: 4, textTransform: 'none' }}>CALL: price &gt; EMA · PUT: price &lt; EMA</span>}
                            {grp === 'below' && <span style={{ color: '#f87171', fontWeight: 400, marginLeft: 4, textTransform: 'none' }}>CALL: price &lt; EMA (pullback) · PUT: price &gt; EMA (bounce)</span>}
                            {grp === 'align' && <span style={{ color: '#475569', fontWeight: 400, marginLeft: 4, textTransform: 'none' }}>CALL: faster &gt; slower · PUT: faster &lt; slower</span>}
                            {grp === 'slope' && <span style={{ color: '#475569', fontWeight: 400, marginLeft: 4, textTransform: 'none' }}>% of price per 3 bars</span>}
                          </div>
                          <div style={{ display: 'flex', gap: 5, flexWrap: 'wrap' }}>
                            {grpItems.map(cond => {
                              const condFieldName = cond.key.replace(`veera_rule_ema_${tfKey}_`, '')
                              const on = getValue(cond.key)
                              return (
                                <div key={String(cond.key)} style={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
                                  <label style={{
                                    display: 'flex', alignItems: 'center', gap: 4, cursor: 'pointer',
                                    padding: '3px 8px', borderRadius: 4, userSelect: 'none',
                                    background: on ? `rgba(${grp === 'price' ? '245,158,11' : grp === 'below' ? '248,113,113' : grp === 'align' ? '52,211,153' : '167,139,250'},0.1)` : 'rgba(255,255,255,0.03)',
                                    border: on ? `1px solid rgba(${grp === 'price' ? '245,158,11' : grp === 'below' ? '248,113,113' : grp === 'align' ? '52,211,153' : '167,139,250'},0.35)` : '1px solid rgba(255,255,255,0.06)',
                                  }}>
                                    <input type="checkbox" checked={on} onChange={e => onToggle(cond.key, e.target.checked)} />
                                    <span style={{ fontSize: 10, color: on ? cond.color : '#475569', fontWeight: 700 }}>{cond.label}</span>
                                  </label>
                                  {/* Slope min input inline under each slope chip */}
                                  {grp === 'slope' && on && cond.floatField && (
                                    <div style={{
                                      display: 'flex', alignItems: 'center', gap: 4,
                                      padding: '2px 6px', borderRadius: 3,
                                      background: 'rgba(167,139,250,0.05)',
                                      border: '1px solid rgba(167,139,250,0.15)',
                                    }}>
                                      <span style={{ fontSize: 8, color: '#a78bfa', whiteSpace: 'nowrap' }}>min %</span>
                                      <input
                                        type="number" min={0} max={0.05} step={0.0001}
                                        value={getFloat(cond.floatField)}
                                        onClick={e => e.stopPropagation()}
                                        onChange={e => {
                                          const v = parseFloat(e.target.value)
                                          onUpdateFloat(cond.floatField!, isNaN(v) ? 0.0 : Math.max(0, Math.min(0.05, v)))
                                        }}
                                        style={{
                                          width: 60, padding: '1px 4px', borderRadius: 3, flexShrink: 0,
                                          background: '#0f172a', border: '1px solid rgba(167,139,250,0.35)',
                                          color: '#a78bfa', fontSize: 10, fontFamily: "'SF Mono','Fira Code',monospace",
                                          fontWeight: 700, textAlign: 'right', outline: 'none',
                                        }}
                                      />
                                    </div>
                                  )}
                                </div>
                              )
                            })}
                          </div>
                        </div>
                      )
                    })}
                  </div>
                )}
              </div>
            )
          })}
        </div>
      )}
    </div>
  )
}

function HunterLoopConfigCard({
  hunterloop,
  onChange,
  onConfigureShared,
}: {
  hunterloop: { mode: string; engine: string }
  onChange: (next: { mode: string; engine: string }) => void
  onConfigureShared?: () => void
}) {
  const liveEngines = React.useContext(LiveEnginesContext)
  const activeEngine = liveEngines.find(e => e.id === hunterloop.engine)
  const isOff = hunterloop.mode === 'off'
  const [expanded, setExpanded] = React.useState(false)

  const handleEngineChange = (engineId: string) => {
    const mode = (engineId === 'rapid_scalper' || engineId === 'rapid_test' || engineId === 'bypass') ? 'rapid_test' : 'standard'
    onChange({ mode, engine: engineId })
  }

  const handleToggle = (enabled: boolean) => {
    if (enabled) {
      onChange({ mode: 'standard', engine: hunterloop.engine === 'off' ? 'veera_hl' : hunterloop.engine })
    } else {      onChange({ mode: 'off', engine: hunterloop.engine })
    }
  }

  const engineBadgeColor = isOff ? '#64748b'
    : hunterloop.engine === 'bypass' ? '#fbbf24'
    : (hunterloop.engine === 'rapid_scalper' || hunterloop.engine === 'rapid_test') ? '#a78bfa'
    : '#4ade80'
  const engineBadgeBg = isOff ? '#1e293b'
    : hunterloop.engine === 'bypass' ? '#f59e0b22'
    : (hunterloop.engine === 'rapid_scalper' || hunterloop.engine === 'rapid_test') ? '#7c3aed22'
    : '#22c55e22'

  return (
    <div className="lane-hunterloop-config">
      {/* Header row: label + engine name + status badge + toggle */}
      <div
        style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', cursor: 'pointer', userSelect: 'none' }}
        onClick={e => { if ((e.target as HTMLElement).tagName !== 'INPUT') setExpanded(x => !x) }}
      >
        <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
          <span className="lane-hunterloop-title" style={{ margin: 0 }}>🎯 HunterLoop Engine</span>
          {!expanded && !isOff && activeEngine && (
            <span style={{ fontSize: 9, color: '#94a3b8', fontStyle: 'italic' }}>{activeEngine.name}</span>
          )}
        </div>
        <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
          <span style={{ fontSize: 9, padding: '2px 6px', borderRadius: 4, background: engineBadgeBg, color: engineBadgeColor, fontFamily: 'monospace', letterSpacing: 0.5 }}>
            {isOff ? 'off' : hunterloop.engine === 'bypass' ? 'bypass' : 'on'}
          </span>
          <label className="toggle toggle-sm" onClick={e => e.stopPropagation()}>
            <input type="checkbox" checked={!isOff} onChange={e => handleToggle(e.target.checked)} />
            <span className="slider" />
          </label>
          <span style={{ fontSize: 9, color: '#475569' }}>{expanded ? '▲' : '▼'}</span>
        </div>
      </div>

      {expanded && (
        <>
          {isOff ? (
            <div style={{ fontSize: 9, color: '#64748b', paddingTop: 4 }}>
              Disabled — executes immediately after strategy pass
            </div>
          ) : (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 4, marginTop: 6 }}>
              <select
                className="lane-hunter-select"
                value={liveEngines.find(e => e.id === hunterloop.engine) ? hunterloop.engine : (liveEngines[0]?.id ?? '')}
                onChange={e => handleEngineChange(e.target.value)}
              >
                {liveEngines.map(engine => (
                  <option key={engine.id} value={engine.id}>{engine.name}</option>
                ))}
              </select>
              {activeEngine && (
                <div className="lane-hunterloop-copy">{activeEngine.description}</div>
              )}
              {(hunterloop.engine === 'rapid_scalper' || hunterloop.engine === 'rapid_test' || hunterloop.engine === 'bypass') && (
                <div className="lane-hunterloop-warning">
                  <span className="lane-hunterloop-warning-title">⚠️ Paper Only</span>
                  <span className="lane-hunterloop-warning-copy" style={{ marginLeft: 6 }}>Bypasses confirmation — flow testing only</span>
                </div>
              )}
              {hunterloop.engine !== 'rapid_test' && onConfigureShared && (
                <div className="lane-hunterloop-shared">
                  <button type="button" onClick={onConfigureShared}>⚙ Guards &amp; Gates</button>
                </div>
              )}
            </div>
          )}
        </>
      )}
    </div>
  )
}

// ═══════════════════════════════════════════════════════════════════
// HL ENGINES TAB — CRUD with Veera HL rule attachment
// ═══════════════════════════════════════════════════════════════════

// All available Veera HL rules that any engine can attach
const VEERA_HL_RULE_LIBRARY = [
  { id: 'rsi_filter',        label: 'RSI Filter',            desc: 'CALL: RSI ≥ min · PUT: RSI ≤ max',                   group: '2m Chart' },
  { id: 'ema_slope_5m',      label: 'EMA Slope 5m',          desc: '5m 21 EMA slope aligned with direction',             group: '2m Chart' },
  { id: 'ema_slope_10m',     label: 'EMA Slope 10m',         desc: '10m 21 EMA slope aligned with direction',            group: '2m Chart' },
  { id: 'macd_slope',        label: 'MACD Slope (10m)',      desc: 'MACD histogram slope aligned',                       group: '2m Chart' },
  { id: 'smi_slope',         label: 'SMI (10m)',             desc: 'Faster line vs Slower line aligned',                 group: '2m Chart' },
  { id: 'price_vs_ema21',    label: 'Price vs 21 EMA (2m)',  desc: 'CALL: price under EMA · PUT: price above EMA',       group: '2m Chart' },
  { id: 'smi_cross_2m',      label: 'SMI Crossover (2m)',    desc: 'CALL: K crosses above D · PUT: K crosses below D',   group: '2m Chart' },
  { id: 'price_cross_ema12', label: 'Price × 12 EMA (10m)', desc: 'CALL: price crosses below EMA · PUT: crosses above', group: '2m Chart' },
  { id: 'smi_cross_10m',     label: 'SMI Crossover (10m)',   desc: 'CALL: K crosses above D · PUT: K crosses below D',   group: '2m Chart' },
  { id: 'candle_touch_ema21',label: 'Candle Touch EMA21',    desc: 'CALL: candle LOW touches EMA · PUT: candle HIGH',    group: '2m Chart' },
  { id: 'spy_ema',           label: 'SPY 21 > 200 EMA (5m)', desc: 'SPY trend filter — bullish structure',               group: 'Market Context' },
  { id: 'vix_ema',           label: 'VIX 5 < 12 EMA (5m)',  desc: 'VIX trend filter — low volatility regime',           group: 'Market Context' },
  { id: 'macd_fast_slow',    label: 'MACD Fast/Slow (10m)',  desc: 'MACD fast vs slow alignment',                        group: 'Market Context' },
  { id: 'ema_slope_check',   label: 'EMA 5m Slope Check',   desc: 'EMA slope direction check',                          group: 'Market Context' },
  { id: 'vix_21_200',        label: 'VIX 21 < 200 EMA (5m)', desc: 'VIX long-term trend filter',                        group: 'Market Context' },
  { id: 'adx_5m',            label: 'ADX > 20 (5m)',        desc: 'Trend strength filter',                              group: 'Market Context' },
  { id: 'stoch_10m',         label: 'Stoch Fast > Slow (10m)', desc: 'Stochastic momentum alignment',                   group: 'Market Context' },
  { id: 'es_ema',            label: 'ES 5 > 12 EMA (10m)',  desc: 'ES futures momentum',                                group: 'Market Context' },
  { id: 'nq_ema',            label: 'NQ 5 > 12 EMA (10m)',  desc: 'NQ futures momentum',                                group: 'Market Context' },
  { id: 'qqq_ema',           label: 'QQQ 5 > 12 EMA (10m)', desc: 'QQQ momentum',                                       group: 'Market Context' },
  { id: 'vix_12_5',          label: 'VIX 12 > 5 EMA (10m)', desc: 'VIX short-term momentum',                           group: 'Market Context' },
] as const

type VeeraHLRuleId = typeof VEERA_HL_RULE_LIBRARY[number]['id']

const ENGINE_DEFAULT_RULES: Record<string, VeeraHLRuleId[]> = {
  veera_hl:             ['rsi_filter', 'ema_slope_5m', 'ema_slope_10m', 'macd_slope', 'smi_slope', 'price_vs_ema21', 'smi_cross_2m', 'price_cross_ema12', 'smi_cross_10m'],
  context_plus_trigger: [],
  ema_pullback:         ['candle_touch_ema21'],
  ema_retest:           ['price_vs_ema21', 'ema_slope_5m'],
  bypass:               [],
  rapid_scalper:        [],
  rapid_test:           [],  // legacy compat
}

interface HLEngine {
  id: string
  name: string
  desc?: string
  description?: string
  builtIn?: boolean
  rules: string[] | VeeraHLRuleId[]
  sort_order?: number
}

function RulePicker({ selected, onChange }: { selected: VeeraHLRuleId[]; onChange: (r: VeeraHLRuleId[]) => void }) {
  const toggle = (id: VeeraHLRuleId) =>
    onChange(selected.includes(id) ? selected.filter(r => r !== id) : [...selected, id])
  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 14 }}>
      {(['2m Chart', 'Market Context'] as const).map(group => (
        <div key={group}>
          <div style={{ fontSize: 10, fontWeight: 700, color: '#64748b', textTransform: 'uppercase', letterSpacing: 0.8, marginBottom: 6 }}>{group}</div>
          <div style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
            {VEERA_HL_RULE_LIBRARY.filter(r => r.group === group).map(rule => {
              const on = selected.includes(rule.id)
              return (
                <label key={rule.id} style={{
                  display: 'flex', alignItems: 'center', gap: 10, padding: '7px 10px',
                  borderRadius: 6, cursor: 'pointer',
                  background: on ? 'rgba(34,197,94,0.07)' : '#0a0f1a',
                  border: `1px solid ${on ? 'rgba(34,197,94,0.25)' : '#1e293b'}`,
                }}>
                  <input type="checkbox" checked={on} onChange={() => toggle(rule.id)}
                    style={{ accentColor: '#22c55e', width: 14, height: 14, cursor: 'pointer', flexShrink: 0 }} />
                  <div style={{ flex: 1 }}>
                    <div style={{ fontSize: 12, fontWeight: on ? 600 : 400, color: on ? '#e2e8f0' : '#94a3b8' }}>{rule.label}</div>
                    <div style={{ fontSize: 10, color: '#475569', marginTop: 1 }}>{rule.desc}</div>
                  </div>
                  {on && <span style={{ fontSize: 9, color: '#22c55e', fontWeight: 700 }}>✓</span>}
                </label>
              )
            })}
          </div>
        </div>
      ))}
    </div>
  )
}

function HLEnginesTabContent({ env, showToast, onEnginesChange }: { env: string; showToast: (tone: 'ok' | 'err', msg: string) => void; onEnginesChange: (engines: HLEngine[]) => void }) {
  const { data, isLoading } = useHLEngines(env)
  const createMutation = useCreateHLEngine(env)
  const updateMutation = useUpdateHLEngine(env)
  const deleteMutation = useDeleteHLEngine(env)

  const engines: HLEngine[] = data?.data?.engines ?? []

  // Sync live engines to context whenever API data changes
  React.useEffect(() => {
    if (engines.length > 0) onEnginesChange(engines)
  }, [engines])

  const ENGINE_COLOR: Record<string, string> = {
    veera_hl: '#a855f7', context_plus_trigger: '#22c55e',
    ema_pullback: '#3b82f6', ema_retest: '#06b6d4',
    bypass: '#f59e0b', rapid_scalper: '#f59e0b', rapid_test: '#475569',
  }
  const [mode, setMode] = useState<'list' | 'create' | 'edit'>('list')
  const [editingId, setEditingId] = useState<string | null>(null)
  const [deleteConfirmId, setDeleteConfirmId] = useState<string | null>(null)
  const [formName, setFormName] = useState('')
  const [formDesc, setFormDesc] = useState('')
  const [formRules, setFormRules] = useState<VeeraHLRuleId[]>([])

  const openCreate = () => { setFormName(''); setFormDesc(''); setFormRules([]); setMode('create') }
  const openEdit = (engine: HLEngine) => {
    setEditingId(engine.id)
    setFormName(engine.name)
    setFormDesc(engine.description ?? engine.desc ?? '')
    setFormRules((engine.rules ?? []) as VeeraHLRuleId[])
    setMode('edit')
  }
  const cancelForm = () => { setMode('list'); setEditingId(null) }

  const saveCreate = async () => {
    if (!formName.trim()) return
    const id = formName.toLowerCase().replace(/[^a-z0-9]+/g, '_').replace(/^_|_$/g, '')
    try {
      await createMutation.mutateAsync({ id, name: formName.trim(), description: formDesc.trim(), rules: formRules })
      setMode('list')
      showToast('ok', `Engine "${formName.trim()}" created`)
    } catch (e: unknown) {
      showToast('err', (e as Error).message || 'Create failed')
    }
  }

  const saveEdit = async () => {
    if (!editingId) return
    try {
      await updateMutation.mutateAsync({ id: editingId, data: { name: formName.trim(), description: formDesc.trim(), rules: formRules } })
      showToast('ok', `Engine "${formName.trim()}" saved`)
      setMode('list'); setEditingId(null)
    } catch (e: unknown) {
      showToast('err', (e as Error).message || 'Save failed')
    }
  }

  const doDelete = async () => {
    if (!deleteConfirmId) return
    const engine = engines.find(e => e.id === deleteConfirmId)
    try {
      await deleteMutation.mutateAsync(deleteConfirmId)
      showToast('ok', `Engine "${engine?.name}" deleted`)
      setDeleteConfirmId(null)
    } catch (e: unknown) {
      showToast('err', (e as Error).message || 'Delete failed')
      setDeleteConfirmId(null)
    }
  }

  if (mode === 'create' || mode === 'edit') {
    const isEdit = mode === 'edit'
    const editingEngine = isEdit ? engines.find(e => e.id === editingId) : null
    const isPending = createMutation.isPending || updateMutation.isPending
    return (
      <div style={{ display: 'flex', flexDirection: 'column', gap: 14 }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
          <button onClick={cancelForm} style={{ background: 'none', border: 'none', color: '#64748b', cursor: 'pointer', fontSize: 18, padding: 0, lineHeight: 1 }}>←</button>
          <div style={{ fontSize: 14, fontWeight: 700, color: '#e2e8f0' }}>
            {isEdit ? `Edit: ${editingEngine?.name}` : 'New HL Engine'}
          </div>
        </div>

        <div style={{ display: 'flex', flexDirection: 'column', gap: 10, padding: 14, background: '#0f172a', borderRadius: 8, border: '1px solid #1e293b' }}>
          <div>
            <label style={{ fontSize: 11, color: '#94a3b8', display: 'block', marginBottom: 4 }}>Engine Name</label>
            <input type="text" value={formName} onChange={e => setFormName(e.target.value)}
              placeholder="e.g. My Custom Engine"
              style={{ width: '100%', padding: '8px 10px', background: '#1e293b', border: '1px solid #334155', borderRadius: 6, color: '#e2e8f0', fontSize: 13, boxSizing: 'border-box' }} />
          </div>
          <div>
            <label style={{ fontSize: 11, color: '#94a3b8', display: 'block', marginBottom: 4 }}>What does it look for on the 2m chart?</label>
            <input type="text" value={formDesc} onChange={e => setFormDesc(e.target.value)}
              placeholder="e.g. Waits for EMA pullback + RSI confirmation"
              style={{ width: '100%', padding: '8px 10px', background: '#1e293b', border: '1px solid #334155', borderRadius: 6, color: '#e2e8f0', fontSize: 13, boxSizing: 'border-box' }} />
          </div>
        </div>

        <div style={{ padding: 14, background: '#0f172a', borderRadius: 8, border: '1px solid #1e293b' }}>
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 12 }}>
            <div>
              <div style={{ fontSize: 12, fontWeight: 700, color: '#e2e8f0' }}>Attach Veera HL Rules</div>
              <div style={{ fontSize: 11, color: '#64748b', marginTop: 2 }}>
                {formRules.length === 0 ? 'No rules attached' : `${formRules.length} rule${formRules.length > 1 ? 's' : ''} attached`}
              </div>
            </div>
            {formRules.length > 0 && (
              <button onClick={() => setFormRules([])} style={{ fontSize: 11, color: '#64748b', background: 'none', border: 'none', cursor: 'pointer', textDecoration: 'underline' }}>Clear all</button>
            )}
          </div>
          <RulePicker selected={formRules} onChange={setFormRules} />
        </div>

        <div style={{ display: 'flex', gap: 8, justifyContent: 'flex-end' }}>
          <button onClick={cancelForm}
            style={{ padding: '8px 16px', background: 'transparent', border: '1px solid #334155', borderRadius: 6, color: '#64748b', cursor: 'pointer', fontSize: 13 }}>
            Cancel
          </button>
          <button onClick={isEdit ? saveEdit : saveCreate} disabled={!formName.trim() || isPending}
            style={{ padding: '8px 18px', background: formName.trim() && !isPending ? '#22c55e' : '#334155', color: '#fff', border: 'none', borderRadius: 6, cursor: 'pointer', fontSize: 13, fontWeight: 600 }}>
            {isPending ? 'Saving...' : isEdit ? 'Save Changes' : 'Create Engine'}
          </button>
        </div>
      </div>
    )
  }

  // ── ENGINE LIST ─────────────────────────────────────────────────
  if (isLoading) return <div className="scanner-loading">Loading engines...</div>

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
      <div style={{ fontSize: 12, color: '#64748b', lineHeight: 1.6, padding: '10px 14px', background: '#0a0f1a', borderRadius: 8, border: '1px solid #1e293b' }}>
        <strong style={{ color: '#94a3b8' }}>HunterLoop</strong> watches the 2-min chart after a strategy fires and waits for the best entry. Each engine defines what it looks for. Attach Veera HL rules to any engine to add extra confirmation checks.
      </div>

      <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
        {engines.map(engine => {
          const color = ENGINE_COLOR[engine.id] || '#64748b'
          const isPaperOnly = false  // rapid_scalper is a live strategy
          const attachedRules = (engine.rules ?? []).map(id => VEERA_HL_RULE_LIBRARY.find(r => r.id === id)).filter(Boolean)
          return (
            <div key={engine.id} style={{ background: '#0f172a', border: '1px solid #1e293b', borderLeft: `3px solid ${color}`, borderRadius: 8, padding: '12px 14px' }}>
              <div style={{ display: 'flex', alignItems: 'flex-start', gap: 12 }}>
                <div style={{ flex: 1, minWidth: 0 }}>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 3 }}>
                    <span style={{ fontSize: 13, fontWeight: 600, color: '#e2e8f0' }}>{engine.name}</span>
                    {isPaperOnly && <span style={{ fontSize: 9, padding: '1px 5px', borderRadius: 3, background: '#1e293b', color: '#475569' }}>paper only</span>}
                  </div>
                  <div style={{ fontSize: 11, color: '#64748b' }}>{engine.description}</div>
                  {attachedRules.length > 0 ? (
                    <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4, marginTop: 8 }}>
                      {attachedRules.map(rule => rule && (
                        <span key={rule.id} style={{ fontSize: 10, padding: '2px 7px', borderRadius: 4, background: 'rgba(34,197,94,0.1)', color: '#4ade80', border: '1px solid rgba(34,197,94,0.2)' }}>
                          {rule.label}
                        </span>
                      ))}
                    </div>
                  ) : (
                    <div style={{ fontSize: 10, color: '#334155', marginTop: 6, fontStyle: 'italic' }}>No rules attached</div>
                  )}
                </div>
                <div style={{ display: 'flex', gap: 6, flexShrink: 0 }}>
                  <button onClick={() => openEdit(engine)}
                    style={{ padding: '4px 10px', background: 'transparent', border: '1px solid #334155', borderRadius: 5, color: '#94a3b8', cursor: 'pointer', fontSize: 11 }}>
                    Edit
                  </button>
                  <button onClick={() => setDeleteConfirmId(engine.id)}
                    style={{ padding: '4px 10px', background: 'transparent', border: '1px solid rgba(239,68,68,0.3)', borderRadius: 5, color: '#ef4444', cursor: 'pointer', fontSize: 11 }}>
                    Delete
                  </button>
                </div>
              </div>
            </div>
          )
        })}
      </div>

      <button onClick={openCreate}
        style={{ padding: '9px 14px', background: 'transparent', border: '1px dashed #334155', borderRadius: 7, color: '#64748b', cursor: 'pointer', fontSize: 12, width: '100%' }}
        onMouseEnter={e => { e.currentTarget.style.borderColor = '#22c55e'; e.currentTarget.style.color = '#22c55e' }}
        onMouseLeave={e => { e.currentTarget.style.borderColor = '#334155'; e.currentTarget.style.color = '#64748b' }}>
        + Add Engine
      </button>

      {deleteConfirmId && (() => {
        const engine = engines.find(e => e.id === deleteConfirmId)
        return (
          <div style={{ position: 'fixed', inset: 0, background: 'rgba(0,0,0,0.65)', display: 'flex', alignItems: 'center', justifyContent: 'center', zIndex: 9999 }}>
            <div style={{ background: '#1e293b', border: '1px solid #334155', borderRadius: 10, padding: 22, maxWidth: 360, width: '90%' }}>
              <div style={{ fontSize: 14, fontWeight: 700, color: '#e2e8f0', marginBottom: 8 }}>Delete "{engine?.name}"?</div>
              <p style={{ color: '#94a3b8', fontSize: 12, margin: '0 0 16px', lineHeight: 1.6 }}>
                Any strategy or lane using this engine will fall back to the default. This cannot be undone.
              </p>
              <div style={{ display: 'flex', gap: 8, justifyContent: 'flex-end' }}>
                <button onClick={() => setDeleteConfirmId(null)}
                  style={{ padding: '7px 14px', background: 'transparent', border: '1px solid #334155', borderRadius: 6, color: '#64748b', cursor: 'pointer', fontSize: 12 }}>
                  Cancel
                </button>
                <button onClick={doDelete} disabled={deleteMutation.isPending}
                  style={{ padding: '7px 14px', background: '#ef4444', color: '#fff', border: 'none', borderRadius: 6, cursor: 'pointer', fontSize: 12, fontWeight: 600, opacity: deleteMutation.isPending ? 0.6 : 1 }}>
                  {deleteMutation.isPending ? 'Deleting...' : 'Delete'}
                </button>
              </div>
            </div>
          </div>
        )
      })()}
    </div>
  )
}

// ═══════════════════════════════════════════════════════════════════
// VEERA STRATEGIES SECTION
// ═══════════════════════════════════════════════════════════════════

function VeeraStrategiesSection({ env, onConfigChanged, showToast, onNavigateSection, registerSave }: ConfigSectionProps) {
  const { data, isLoading } = useVeeraStrategies(env)
  const saveStrategyMutation = useSaveVeeraStrategy(env)
  const saveScannerMutation = useSaveScanner(env)
  const createStrategyMutation = useCreateVeeraStrategy(env)
  const deleteStrategyMutation = useDeleteVeeraStrategy(env)
  const resetStateMutation = useResetVeeraStrategyState(env)
  const { data: scannerData } = useScanners(env)
  const [drafts, setDrafts] = useState<Record<string, Partial<VeeraStrategy>>>({})
  const { data: wealthDomain } = useConfigDomain('wealth', env)
  const wealthModels = Object.keys((wealthDomain?.data?.values?.models || {}) as Record<string, unknown>)
  const queryClient = useQueryClient()
  // Doc cards open state
  const [openDocCards, setOpenDocCards] = useState<Record<string, boolean>>({})

  // Create form state
  const [showCreateForm, setShowCreateForm] = useState(false)
  const [newStrategyName, setNewStrategyName] = useState('')
  const [selectedCallScanners, setSelectedCallScanners] = useState<string[]>([])
  const [selectedPutScanners, setSelectedPutScanners] = useState<string[]>([])
  const [confirmationWindow, setConfirmationWindow] = useState('5')
  const [scannerSearch, setScannerSearch] = useState('')

  // Delete confirmation state
  const [deleteConfirmId, setDeleteConfirmId] = useState<string | null>(null)

  const allScannerNames = [...new Set(Object.keys(scannerData?.data?.scanners || {}))].sort()
  const callScanners = allScannerNames.filter(n => n.endsWith('_CALL'))
  const putScanners = allScannerNames.filter(n => n.endsWith('_PUT'))
  const neutralScanners = allScannerNames.filter(n => !n.endsWith('_CALL') && !n.endsWith('_PUT'))
  const _sq = scannerSearch.toUpperCase()
  const filteredCallScanners = _sq ? callScanners.filter(n => n.includes(_sq)) : callScanners
  const filteredPutScanners = _sq ? putScanners.filter(n => n.includes(_sq)) : putScanners
  const filteredNeutralScanners = _sq ? neutralScanners.filter(n => n.toUpperCase().includes(_sq)) : neutralScanners

  const strategies = [...(data?.data?.strategies || [])].sort((a, b) => (a.priority ?? Number.MAX_SAFE_INTEGER) - (b.priority ?? Number.MAX_SAFE_INTEGER))
  const enabledCount = strategies.filter(strategy => drafts[strategy.strategy_id]?.enabled ?? strategy.enabled).length
  const armedCount = strategies.reduce((sum, strategy) => sum + countArmedDirections(strategy, drafts[strategy.strategy_id]?.enabled ?? strategy.enabled), 0)
  const isDirty = Object.keys(drafts).length > 0

  useEffect(() => {
    setDrafts({})
  }, [env])

  // Register save for "Save & Apply"
  const saveAllRef = useRef<() => Promise<void>>(() => Promise.resolve())
  useEffect(() => { saveAllRef.current = saveAllChanges })
  useEffect(() => {
    if (!registerSave) return
    registerSave('veera_strategies', isDirty ? () => saveAllRef.current() : null)
    return () => { registerSave('veera_strategies', null) }
  }, [isDirty, registerSave])

  const updateDraft = (id: string, field: keyof VeeraStrategy, value: unknown) => {
    setDrafts(current => ({ ...current, [id]: { ...current[id], [field]: value } }))
  }

  const saveAllChanges = async () => {
    const pending = Object.entries(drafts).filter(([, value]) => Object.keys(value).length > 0)
    if (pending.length === 0) return
    try {
      await Promise.all(pending.map(([id, value]) => saveStrategyMutation.mutateAsync({ id, data: value })))
      setDrafts({})
      // Invalidate ONCE after entire batch completes (prevents flicker)
      queryClient.invalidateQueries({ queryKey: ['veera-strategies', env ?? 'default'] })
      queryClient.invalidateQueries({ queryKey: ['config-export', env ?? 'default'] })
      onConfigChanged()
      showToast('ok', `Saved ${pending.length} Veera strateg${pending.length === 1 ? 'y' : 'ies'}`)
    } catch (error: unknown) {
      showToast('err', (error as Error).message || 'Failed to save Veera strategies')
    }
  }

  const resetState = async (id: string, direction: string) => {
    if (!confirm(`Reset first-touch for ${id} ${direction}? This will make the first-touch opportunity available again.`)) return
    try {
      await resetStateMutation.mutateAsync({ id, direction })
      showToast('ok', `First-touch reset for ${direction}`)
    } catch (error: unknown) {
      showToast('err', (error as Error).message || 'Reset failed')
    }
  }

  const resetCreateForm = () => {
    setNewStrategyName('')
    setSelectedCallScanners([])
    setSelectedPutScanners([])
    setConfirmationWindow('5')
    setShowCreateForm(false)
  }

  const handleCreateStrategy = async () => {
    const name = newStrategyName.trim()
    if (!name) {
      showToast('err', 'Strategy name is required')
      return
    }
    if (selectedCallScanners.length === 0 && selectedPutScanners.length === 0) {
      showToast('err', 'Select at least one scanner for CALL or PUT side')
      return
    }
    const id = 'veera_' + name.toLowerCase().replace(/[^a-z0-9]+/g, '_').replace(/^_|_$/g, '').slice(0, 40)
    const callPatterns = selectedCallScanners.map(s => `${s}.*`)
    const putPatterns = selectedPutScanners.map(s => `${s}.*`)
    const windowMin = parseInt(confirmationWindow, 10) || 5
    try {
      await createStrategyMutation.mutateAsync({
        strategy_id: id,
        name,
        scanner_patterns_call: callPatterns,
        scanner_patterns_put: putPatterns,
        scanner_confirmation_window_minutes: windowMin,
        enabled: true,
      })
      resetCreateForm()
      onConfigChanged()
      const totalScanners = selectedCallScanners.length + selectedPutScanners.length
      showToast('ok', `Veera strategy "${name}" created with ${totalScanners} scanner(s)`)
    } catch (error: unknown) {
      const msg = (error as Error).message || 'Failed to create strategy'
      showToast('err', msg.includes('already exists') ? `A strategy with a similar name already exists` : msg)
    }
  }

  const handleDeleteStrategy = async (strategyId: string) => {
    try {
      await deleteStrategyMutation.mutateAsync(strategyId)
      setDeleteConfirmId(null)
      drafts[strategyId] && setDrafts(current => { const next = { ...current }; delete next[strategyId]; return next })
      onConfigChanged()
      showToast('ok', `Veera strategy "${strategyId}" deleted`)
    } catch (error: unknown) {
      showToast('err', (error as Error).message || 'Failed to delete strategy')
      setDeleteConfirmId(null)
    }
  }

  if (isLoading) return <div className="scanner-loading">Loading strategies...</div>

  if (strategies.length === 0 && !showCreateForm) {
    return (
      <div className="config-empty-state" style={{ textAlign: 'center', padding: '40px 20px' }}>
        <div style={{ fontSize: 32, marginBottom: 12 }}>⭐</div>
        <div style={{ color: '#e2e8f0', fontSize: 15, fontWeight: 600, marginBottom: 6 }}>No Veera Strategies Defined</div>
        <div style={{ color: '#64748b', fontSize: 13, marginBottom: 16 }}>Create a strategy by selecting scanners for CALL and PUT sides. Veera strategies are evaluated before lanes.</div>
        <button
          onClick={() => setShowCreateForm(true)}
          style={{ padding: '8px 20px', background: '#a855f7', color: '#fff', border: 'none', borderRadius: 8, cursor: 'pointer', fontSize: 13, fontWeight: 600 }}
        >
          + Add Strategy
        </button>
      </div>
    )
  }

  const handleEnableAll = () => {
    strategies.forEach(s => { updateDraft(s.strategy_id, 'enabled', true) })
  }
  const handleDisableAll = () => {
    strategies.forEach(s => { updateDraft(s.strategy_id, 'enabled', false) })
  }
  const handleDeleteAll = async () => {
    if (!confirm(`⚠️ Delete ALL ${strategies.length} Veera strategies? This cannot be undone.`)) return
    try {
      await Promise.all(strategies.map(s => deleteStrategyMutation.mutateAsync(s.strategy_id)))
      setDrafts({})
      onConfigChanged()
      showToast('ok', `Deleted all ${strategies.length} Veera strategies`)
    } catch (error: unknown) {
      showToast('err', (error as Error).message || 'Failed to delete all strategies')
    }
  }

  return (
    <div className="veera-section">
      <div className="veera-section-note">⭐ Veera strategies are evaluated BEFORE all strategy lanes. High-conviction, stateful setups.</div>
      <div className="config-toolbar">
        <div className="lane-stats-bar" style={{ flex: 1 }}>
          <div className="lane-stat"><div className="lane-stat-num">{strategies.length}</div><div className="lane-stat-label">Total</div></div>
          <div className="lane-stat"><div className="lane-stat-num" style={{ color: '#22c55e' }}>{enabledCount}</div><div className="lane-stat-label">Enabled</div></div>
          <div className="lane-stat"><div className="lane-stat-num" style={{ color: '#a78bfa' }}>{armedCount}</div><div className="lane-stat-label">Armed</div></div>
        </div>
        {/* Bulk Actions */}
        <div style={{ display: 'flex', gap: 4, marginRight: 8 }}>
          <button
            onClick={handleEnableAll}
            disabled={enabledCount === strategies.length}
            title="Enable all strategies"
            style={{ padding: '5px 10px', background: enabledCount === strategies.length ? '#1e293b' : 'rgba(34, 197, 94, 0.15)', color: enabledCount === strategies.length ? '#475569' : '#22c55e', border: '1px solid', borderColor: enabledCount === strategies.length ? '#334155' : 'rgba(34, 197, 94, 0.3)', borderRadius: 5, cursor: enabledCount === strategies.length ? 'default' : 'pointer', fontSize: 11, fontWeight: 600 }}
          >
            ✓ Enable All
          </button>
          <button
            onClick={handleDisableAll}
            disabled={enabledCount === 0}
            title="Disable all strategies"
            style={{ padding: '5px 10px', background: enabledCount === 0 ? '#1e293b' : 'rgba(249, 115, 22, 0.15)', color: enabledCount === 0 ? '#475569' : '#f97316', border: '1px solid', borderColor: enabledCount === 0 ? '#334155' : 'rgba(249, 115, 22, 0.3)', borderRadius: 5, cursor: enabledCount === 0 ? 'default' : 'pointer', fontSize: 11, fontWeight: 600 }}
          >
            ✗ Disable All
          </button>
          <button
            onClick={handleDeleteAll}
            disabled={strategies.length === 0 || deleteStrategyMutation.isPending}
            title="Delete all strategies"
            style={{ padding: '5px 10px', background: strategies.length === 0 ? '#1e293b' : 'rgba(239, 68, 68, 0.15)', color: strategies.length === 0 ? '#475569' : '#ef4444', border: '1px solid', borderColor: strategies.length === 0 ? '#334155' : 'rgba(239, 68, 68, 0.3)', borderRadius: 5, cursor: strategies.length === 0 ? 'default' : 'pointer', fontSize: 11, fontWeight: 600 }}
          >
            🗑 Delete All
          </button>
        </div>
        <button
          onClick={() => setShowCreateForm(f => !f)}
          style={{ padding: '6px 14px', background: showCreateForm ? '#475569' : '#a855f7', color: '#fff', border: 'none', borderRadius: 6, cursor: 'pointer', fontSize: 12, fontWeight: 600, marginRight: 8 }}
        >
          {showCreateForm ? 'Cancel' : '+ Add Strategy'}
        </button>
        <LegacySaveArea isDirty={isDirty} onSave={saveAllChanges} disabled={saveStrategyMutation.isPending} pending={saveStrategyMutation.isPending} />
      </div>

      {/* Create Strategy Form */}
      {showCreateForm && (
        <div style={{ margin: '12px 0', padding: 16, background: 'rgba(168, 85, 247, 0.08)', border: '1px solid rgba(168, 85, 247, 0.25)', borderRadius: 10 }}>
          <div style={{ fontSize: 13, fontWeight: 700, color: '#e2e8f0', marginBottom: 12 }}>New Veera Strategy</div>
          <div style={{ marginBottom: 10 }}>
            <label style={{ fontSize: 11, color: '#94a3b8', display: 'block', marginBottom: 4 }}>Strategy Name</label>
            <input
              type="text"
              value={newStrategyName}
              onChange={e => setNewStrategyName(e.target.value)}
              placeholder="e.g. SPX EMA Cross Combo"
              style={{ width: '100%', padding: '8px 10px', background: '#1e293b', border: '1px solid #334155', borderRadius: 6, color: '#e2e8f0', fontSize: 13 }}
            />
          </div>
          <ScannerDirectionalPicker
            allScannerNames={allScannerNames}
            selectedCall={selectedCallScanners}
            selectedPut={selectedPutScanners}
            onCallChange={setSelectedCallScanners}
            onPutChange={setSelectedPutScanners}
          />
          {/* Confirmation Window */}
          {(selectedCallScanners.length >= 2 || selectedPutScanners.length >= 2) && (
            <div style={{ marginBottom: 12, display: 'flex', alignItems: 'center', gap: 10 }}>
              <label style={{ fontSize: 11, color: '#94a3b8', whiteSpace: 'nowrap' }}>Scanner confirmation window:</label>
              <select value={confirmationWindow} onChange={e => setConfirmationWindow(e.target.value)}
                style={{ padding: '6px 10px', background: '#1e293b', border: '1px solid #334155', borderRadius: 6, color: '#e2e8f0', fontSize: 12 }}>
                {[1, 2, 3, 5, 10, 15, 20, 30].map(m => (<option key={m} value={m}>{m} min</option>))}
              </select>
              <span style={{ fontSize: 11, color: '#64748b' }}>All scanners per side must fire within this window</span>
            </div>
          )}
          <div style={{ display: 'flex', gap: 8, justifyContent: 'flex-end' }}>
            <button onClick={resetCreateForm}
              style={{ padding: '6px 14px', background: '#334155', color: '#94a3b8', border: 'none', borderRadius: 6, cursor: 'pointer', fontSize: 12 }}>Cancel</button>
            <button onClick={handleCreateStrategy}
              disabled={!newStrategyName.trim() || (selectedCallScanners.length === 0 && selectedPutScanners.length === 0) || createStrategyMutation.isPending}
              style={{ padding: '6px 16px',
                background: !newStrategyName.trim() || (selectedCallScanners.length === 0 && selectedPutScanners.length === 0) ? '#334155' : '#a855f7',
                color: '#fff', border: 'none', borderRadius: 6, cursor: 'pointer', fontSize: 12, fontWeight: 600,
                opacity: createStrategyMutation.isPending ? 0.6 : 1 }}>
              {createStrategyMutation.isPending ? 'Creating...' : 'Create Strategy'}
            </button>
          </div>
        </div>
      )}

      <div className="veera-cards-grid">
        {strategies.map(strategy => {
          const draft = drafts[strategy.strategy_id] || {}
          const enabled = draft.enabled ?? strategy.enabled
          const hunterloop = getHunterLoopConfig((draft.hunterloop ?? strategy.hunterloop) as { mode?: string; profile?: string; engine?: string } | null)
          const blockedReason = getVeeraBlockedReason(strategy, enabled)
          const state = strategy.state || {}

          return (
            <div key={strategy.strategy_id} className={`veera-card ${enabled ? '' : 'disabled'}`}>
              <div className="veera-card-header">
                <div className="veera-card-title">
                  <label className="toggle">
                    <input type="checkbox" checked={enabled} onChange={e => updateDraft(strategy.strategy_id, 'enabled', e.target.checked)} />
                    <span className="slider" />
                  </label>
                  <span className="veera-card-name">{strategy.name || strategy.strategy_id}</span>
                  <StrategyInfoTrigger
                    strategyId={strategy.strategy_id}
                    open={openDocCards[strategy.strategy_id] ?? false}
                    onToggle={() => setOpenDocCards(prev => ({ ...prev, [strategy.strategy_id]: !(prev[strategy.strategy_id] ?? false) }))}
                  />
                  {/* Validation status badge */}
                  {strategy.strategy_id === 'veera_dna_strong_trend' && (
                    <span style={{
                      fontSize: 9, fontWeight: 700, padding: '2px 7px', borderRadius: 4,
                      background: enabled ? '#0d2010' : '#1a1208',
                      color: enabled ? '#4ade80' : '#f59e0b',
                      border: `1px solid ${enabled ? '#4ade8044' : '#f59e0b44'}`,
                      marginLeft: 4,
                    }}>
                      {enabled ? '✅ LIVE' : '⏳ AWAITING VALIDATION'}
                    </span>
                  )}
                </div>
                <div style={{ display: 'flex', gap: 6, alignItems: 'center' }}>
                  <select
                    className="lane-priority-badge"
                    value={draft.priority ?? strategy.priority ?? 50}
                    onChange={e => updateDraft(strategy.strategy_id, 'priority' as keyof VeeraStrategy, parseInt(e.target.value, 10))}
                    style={{ appearance: 'none', padding: '2px 8px', fontSize: 11, fontWeight: 700, background: '#1e293b', color: '#94a3b8', border: '1px solid #334155', borderRadius: 4, cursor: 'pointer', textAlign: 'center', width: 48 }}
                    title="Priority (lower = evaluated first)"
                  >
                    {/* Must include the STORED value — 13 of 22 live strategies
                        have a priority outside this preset list (4/8/9/15/16/21/
                        22/23/24/100/101) and every one of them rendered as "P1",
                        hiding the real evaluation order. */}
                    {priorityOptions(draft.priority ?? strategy.priority ?? 50).map(o => (
                      <option key={o.value} value={o.value}>{o.label}</option>
                    ))}
                  </select>
                  <button
                    onClick={() => setDeleteConfirmId(strategy.strategy_id)}
                    title={`Delete strategy "${strategy.name}"`}
                    style={{ padding: '3px 8px', background: 'rgba(239, 68, 68, 0.1)', border: '1px solid rgba(239, 68, 68, 0.4)', borderRadius: 4, color: '#ef4444', cursor: 'pointer', fontSize: 12, opacity: 1, transition: 'all 0.15s', lineHeight: 1 }}
                    onMouseEnter={e => { e.currentTarget.style.background = 'rgba(239, 68, 68, 0.2)'; e.currentTarget.style.borderColor = 'rgba(239, 68, 68, 0.7)' }}
                    onMouseLeave={e => { e.currentTarget.style.background = 'rgba(239, 68, 68, 0.1)'; e.currentTarget.style.borderColor = 'rgba(239, 68, 68, 0.4)' }}
                  >
                    <span style={{ fontSize: 13 }}>🗑</span>
                  </button>
                </div>
              </div>

              {/* Validation guide for unproven DNA strategy */}
              {strategy.strategy_id === 'veera_dna_strong_trend' && !enabled && (
                <div style={{
                  margin: '8px 0', padding: '10px 12px',
                  background: '#1a1208', border: '1px solid #f59e0b44',
                  borderRadius: 7, fontSize: 10,
                }}>
                  <div style={{ color: '#f59e0b', fontWeight: 700, marginBottom: 6 }}>
                    🔬 How to validate and enable this strategy:
                  </div>
                  <div style={{ color: '#94a3b8', lineHeight: 1.7 }}>
                    <span style={{ color: '#c9a84c' }}>1.</span> Go to <strong style={{ color: '#e2e8f0' }}>Backtest Simulator</strong><br/>
                    <span style={{ color: '#c9a84c' }}>2.</span> Click <strong style={{ color: '#f59e0b' }}>⭐ DNA</strong> filter → selects both CALL + PUT scanners<br/>
                    <span style={{ color: '#c9a84c' }}>3.</span> Set Target=0.10%, Stop=0.14%, enable all Elite Filters<br/>
                    <span style={{ color: '#c9a84c' }}>4.</span> Click <strong style={{ color: '#e2e8f0' }}>▶ Run Backtest</strong> (2yr replay, ~15 min)<br/>
                    <span style={{ color: '#c9a84c' }}>5.</span> Click <strong style={{ color: '#e2e8f0' }}>🛡️ Validate</strong> → check Confidence Score ≥ 70<br/>
                    <span style={{ color: '#c9a84c' }}>6.</span> Click <strong style={{ color: '#c9a84c' }}>🏆 Onboard Genome</strong> → then enable here
                  </div>
                </div>
              )}

              <div className="veera-card-body">
                {openDocCards[strategy.strategy_id] && (
                  <StrategyDocCard
                    strategyId={strategy.strategy_id}
                    onClose={() => setOpenDocCards(prev => ({ ...prev, [strategy.strategy_id]: false }))}
                  />
                )}
                {strategy.description && <div className="veera-desc">{strategy.description}</div>}

                <DirectionalScannerEditor
                  callPatterns={getLanePatterns((draft.scanner_patterns_call ?? strategy.scanner_patterns_call) as string[] | string || [])}
                  putPatterns={getLanePatterns((draft.scanner_patterns_put ?? strategy.scanner_patterns_put) as string[] | string || [])}
                  allScannerNames={allScannerNames}
                  onCallChange={p => updateDraft(strategy.strategy_id, 'scanner_patterns_call' as keyof VeeraStrategy, p)}
                  onPutChange={p => updateDraft(strategy.strategy_id, 'scanner_patterns_put' as keyof VeeraStrategy, p)}
                  onRegisterScanner={async (name) => {
                    try {
                      await saveScannerMutation.mutateAsync({ name, data: { enabled: true, telegram: false, email: false, owner: 'Veera' } })
                      onConfigChanged()
                      showToast('ok', `Scanner "${name}" registered`)
                    } catch { showToast('err', `Failed to register "${name}"`) }
                  }}
                />

                <VeeraRuleRows
                  enabled={Boolean(draft.veera_rules_enabled ?? strategy.veera_rules_enabled)}
                  getValue={field => Boolean(draft[field] ?? strategy[field])}
                  getFloat={field => {
                    const v = draft[field as keyof typeof draft] ?? strategy[field as keyof typeof strategy]
                    return typeof v === 'number' ? v : 0.0
                  }}
                  onEnabledChange={next => updateDraft(strategy.strategy_id, 'veera_rules_enabled', next)}
                  onToggle={(field, next) => updateDraft(strategy.strategy_id, field, next)}
                  onUpdateFloat={(field, next) => updateDraft(strategy.strategy_id, field as keyof VeeraStrategy, next)}
                  engineId={hunterloop.engine}
                />

                {/* Option Gateway — per-strategy configuration */}
                <OptionGatewayRows
                  entityId={strategy.strategy_id}
                  getValue={field => draft[field as keyof typeof draft] ?? (strategy as any)[field]}
                  onUpdate={(field, value) => updateDraft(strategy.strategy_id, field as keyof VeeraStrategy, value)}
                />

                <GatesPanel
                  value={(draft.gates as StrategyGates | undefined) ?? strategy.gates ?? {}}
                  onChange={next => updateDraft(strategy.strategy_id, 'gates' as keyof VeeraStrategy, next)}
                  strategyId={strategy.strategy_id}
                />

                {/* Wealth + Shield row */}
                <div style={{ display: 'flex', gap: 8, alignItems: 'center', flexWrap: 'wrap' }}>
                  {wealthModels.length > 0 && (
                    <div style={{ display: 'flex', alignItems: 'center', gap: 6, flex: 1, minWidth: 140 }}>
                      <span style={{ fontSize: 9, color: '#64748b', whiteSpace: 'nowrap' }}>💰</span>
                      <select
                        className="lane-hunter-select"
                        value={draft.wealth_model ?? strategy.wealth_model ?? ''}
                        onChange={e => updateDraft(strategy.strategy_id, 'wealth_model' as keyof VeeraStrategy, e.target.value || null)}
                        style={{ flex: 1 }}
                      >
                        <option value="">Global Default</option>
                        {wealthModels.map(m => (
                          <option key={m} value={m}>{m}</option>
                        ))}
                      </select>
                    </div>
                  )}
                  <div style={{ display: 'flex', alignItems: 'center', gap: 6, flex: 1, minWidth: 140 }}>
                    <span style={{ fontSize: 9, color: '#64748b', whiteSpace: 'nowrap' }}>🛡️</span>
                    <select
                      className="lane-hunter-select"
                      value={shieldChoice(draft.shield ?? strategy.shield)}
                      onChange={e => updateDraft(strategy.strategy_id, 'shield' as keyof VeeraStrategy, (e.target.value || 'day_shield') as any)}
                      style={{ flex: 1 }}
                    >
                      <option value="day_shield">🌅 Day Shield</option>
                      <option value="rapid_shield">⚡ Rapid Shield</option>
                    </select>
                  </div>
                </div>

                <StrategyCustomErrorBoundary>
                  <StrategyCustomCard
                    value={(draft.strategy_custom ?? strategy.strategy_custom) as any}
                    onChange={next => updateDraft(strategy.strategy_id, 'strategy_custom' as keyof VeeraStrategy, next)}
                  />
                </StrategyCustomErrorBoundary>

                {/* ── Spread Execution Mode ── */}
                <SpreadExecutionCard
                  executionType={(draft.execution_type ?? strategy.execution_type ?? 'single') as string}
                  spreadConfigJson={(draft.spread_config_json ?? strategy.spread_config_json ?? null) as string | null}
                  onExecutionTypeChange={next => updateDraft(strategy.strategy_id, 'execution_type' as keyof VeeraStrategy, next)}
                  onSpreadConfigChange={next => updateDraft(strategy.strategy_id, 'spread_config_json' as keyof VeeraStrategy, next)}
                />

              </div>
            </div>
          )
        })}
      </div>

      {/* Delete Confirmation Dialog */}
      {deleteConfirmId && (
        <div style={{
          position: 'fixed', inset: 0, background: 'rgba(0,0,0,0.6)', display: 'flex',
          alignItems: 'center', justifyContent: 'center', zIndex: 9999,
        }}>
          <div style={{
            background: '#1e293b', border: '1px solid #334155', borderRadius: 12,
            padding: 24, maxWidth: 400, width: '90%',
          }}>
            <div style={{ fontSize: 15, fontWeight: 700, color: '#e2e8f0', marginBottom: 8 }}>
              Delete Veera Strategy
            </div>
            <p style={{ color: '#94a3b8', fontSize: 13, margin: '0 0 16px', lineHeight: 1.5 }}>
              Are you sure you want to delete <span style={{ color: '#ef4444', fontWeight: 600 }}>"{deleteConfirmId}"</span>?
              This will also remove its first-touch state. Cannot be undone.
            </p>
            <div style={{ display: 'flex', gap: 8, justifyContent: 'flex-end' }}>
              <button
                onClick={() => setDeleteConfirmId(null)}
                style={{ padding: '8px 16px', background: '#334155', color: '#94a3b8', border: 'none', borderRadius: 6, cursor: 'pointer', fontSize: 13 }}
              >
                Cancel
              </button>
              <button
                onClick={() => handleDeleteStrategy(deleteConfirmId)}
                disabled={deleteStrategyMutation.isPending}
                style={{
                  padding: '8px 16px', background: '#ef4444', color: '#fff', border: 'none',
                  borderRadius: 6, cursor: 'pointer', fontSize: 13, fontWeight: 600,
                  opacity: deleteStrategyMutation.isPending ? 0.6 : 1,
                }}
              >
                {deleteStrategyMutation.isPending ? 'Deleting...' : 'Delete'}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  )
}

// ═══════════════════════════════════════════════════════════════════
// STRATEGY LANES SECTION
// ═══════════════════════════════════════════════════════════════════

function StrategyLanesSection({ env, onConfigChanged, showToast, onNavigateSection, registerSave }: ConfigSectionProps) {
  const { data, isLoading } = useStrategyLanes(env)
  const saveLaneMutation = useSaveStrategyLane(env)
  const createLaneMutation = useCreateStrategyLane(env)
  const deleteLaneMutation = useDeleteStrategyLane(env)
  const { data: scannerData } = useScanners(env)
  const saveScannerMutation = useSaveScanner(env)
  const [drafts, setDrafts] = useState<Record<string, Partial<StrategyLane>>>({})
  const { data: wealthDomain } = useConfigDomain('wealth', env)
  const wealthModels = Object.keys((wealthDomain?.data?.values?.models || {}) as Record<string, unknown>)
  const queryClient = useQueryClient()
  // Doc cards open state
  const [openDocCards, setOpenDocCards] = useState<Record<string, boolean>>({})

  // Create lane form state
  const [showCreateForm, setShowCreateForm] = useState(false)
  const [newLaneName, setNewLaneName] = useState('')
  const [newLanePriority, setNewLanePriority] = useState('99')
  const [newLaneDescription, setNewLaneDescription] = useState('')
  const [selectedCallScanners, setSelectedCallScanners] = useState<string[]>([])
  const [selectedPutScanners, setSelectedPutScanners] = useState<string[]>([])
  const [confirmationWindow, setConfirmationWindow] = useState('5')
  const [scannerSearch, setScannerSearch] = useState('')

  // Delete confirmation state
  const [deleteConfirmId, setDeleteConfirmId] = useState<string | null>(null)

  const allScannerNames = [...new Set(Object.keys(scannerData?.data?.scanners || {}))].sort()
  const callScanners = allScannerNames.filter(n => n.endsWith('_CALL'))
  const putScanners = allScannerNames.filter(n => n.endsWith('_PUT'))
  const neutralScanners = allScannerNames.filter(n => !n.endsWith('_CALL') && !n.endsWith('_PUT'))
  const _sq = scannerSearch.toUpperCase()
  const filteredCallScanners = _sq ? callScanners.filter(n => n.includes(_sq)) : callScanners
  const filteredPutScanners = _sq ? putScanners.filter(n => n.includes(_sq)) : putScanners
  const filteredNeutralScanners = _sq ? neutralScanners.filter(n => n.toUpperCase().includes(_sq)) : neutralScanners

  const lanes = [...(data?.data?.lanes || [])].sort((a, b) => a.priority - b.priority)
  const enabledCount = lanes.filter(lane => drafts[lane.lane_id]?.enabled ?? lane.enabled).length
  const disabledCount = lanes.length - enabledCount
  const timeGateCount = lanes.filter(lane => lane.time_gate_enabled).length
  const isDirty = Object.keys(drafts).length > 0

  useEffect(() => {
    setDrafts({})
  }, [env])

  // Register save for "Save & Apply"
  const saveAllRef = useRef<() => Promise<void>>(() => Promise.resolve())
  useEffect(() => { saveAllRef.current = saveAllChanges })
  useEffect(() => {
    if (!registerSave) return
    registerSave('strategy_lanes', isDirty ? () => saveAllRef.current() : null)
    return () => { registerSave('strategy_lanes', null) }
  }, [isDirty, registerSave])

  const updateDraft = (laneId: string, field: keyof StrategyLane, value: unknown) => {
    setDrafts(current => ({ ...current, [laneId]: { ...current[laneId], [field]: value } }))
  }

  const saveAllChanges = async () => {
    const pending = Object.entries(drafts).filter(([, value]) => Object.keys(value).length > 0)
    if (pending.length === 0) return
    try {
      await Promise.all(pending.map(([id, value]) => saveLaneMutation.mutateAsync({ id, data: value })))
      setDrafts({})
      // Invalidate ONCE after entire batch completes (prevents flicker)
      queryClient.invalidateQueries({ queryKey: ['strategy-lanes', env ?? 'default'] })
      queryClient.invalidateQueries({ queryKey: ['config-export', env ?? 'default'] })
      onConfigChanged()
      showToast('ok', `Saved ${pending.length} lane${pending.length === 1 ? '' : 's'}`)
    } catch (error: unknown) {
      showToast('err', (error as Error).message || 'Failed to save strategy lanes')
    }
  }

  const resetCreateForm = () => {
    setNewLaneName('')
    setNewLanePriority('99')
    setNewLaneDescription('')
    setSelectedCallScanners([])
    setSelectedPutScanners([])
    setConfirmationWindow('5')
    setShowCreateForm(false)
  }

  const handleCreateLane = async () => {
    const name = newLaneName.trim()
    if (!name) {
      showToast('err', 'Lane name is required')
      return
    }
    if (selectedCallScanners.length === 0 && selectedPutScanners.length === 0) {
      showToast('err', 'Select at least one scanner for CALL or PUT side')
      return
    }
    const id = name.toLowerCase().replace(/[^a-z0-9]+/g, '_').replace(/^_|_$/g, '').slice(0, 40)
    const callPatterns = selectedCallScanners.map(s => `.*${s}.*`)
    const putPatterns = selectedPutScanners.map(s => `.*${s}.*`)
    const windowMin = parseInt(confirmationWindow, 10) || 5
    try {
      await createLaneMutation.mutateAsync({
        lane_id: id,
        name,
        priority: parseInt(newLanePriority, 10) || 99,
        edge_description: newLaneDescription.trim(),
        scanner_patterns_call: callPatterns,
        scanner_patterns_put: putPatterns,
        scanner_confirmation_window_minutes: windowMin,
        enabled: true,
      })
      resetCreateForm()
      onConfigChanged()
      const totalScanners = selectedCallScanners.length + selectedPutScanners.length
      showToast('ok', `Lane "${name}" created with ${totalScanners} scanner(s)`)
    } catch (error: unknown) {
      const msg = (error as Error).message || 'Failed to create lane'
      showToast('err', msg.includes('already exists') ? `A lane with a similar name already exists` : msg)
    }
  }

  const handleDeleteLane = async (laneId: string) => {
    try {
      await deleteLaneMutation.mutateAsync(laneId)
      setDeleteConfirmId(null)
      drafts[laneId] && setDrafts(current => { const next = { ...current }; delete next[laneId]; return next })
      onConfigChanged()
      showToast('ok', `Lane "${laneId}" deleted`)
    } catch (error: unknown) {
      showToast('err', (error as Error).message || 'Failed to delete lane')
      setDeleteConfirmId(null)
    }
  }

  if (isLoading) return <div className="scanner-loading">Loading lanes...</div>

  if (lanes.length === 0 && !showCreateForm) {
    return (
      <div className="config-empty-state" style={{ textAlign: 'center', padding: '40px 20px' }}>
        <div style={{ fontSize: 32, marginBottom: 12 }}>⚡</div>
        <div style={{ color: '#e2e8f0', fontSize: 15, fontWeight: 600, marginBottom: 6 }}>No Strategy Lanes Defined</div>
        <div style={{ color: '#64748b', fontSize: 13, marginBottom: 16 }}>Create a lane by selecting scanners for CALL and PUT sides. Lanes are evaluated by priority after Veera strategies.</div>
        <button
          onClick={() => setShowCreateForm(true)}
          style={{ padding: '8px 20px', background: '#3b82f6', color: '#fff', border: 'none', borderRadius: 8, cursor: 'pointer', fontSize: 13, fontWeight: 600 }}
        >
          + Add Lane
        </button>
      </div>
    )
  }

  const handleEnableAllLanes = () => {
    lanes.forEach(l => { updateDraft(l.lane_id, 'enabled', true) })
  }
  const handleDisableAllLanes = () => {
    lanes.forEach(l => { updateDraft(l.lane_id, 'enabled', false) })
  }
  const handleDeleteAllLanes = async () => {
    if (!confirm(`⚠️ Delete ALL ${lanes.length} strategy lanes? This cannot be undone.`)) return
    try {
      await Promise.all(lanes.map(l => deleteLaneMutation.mutateAsync(l.lane_id)))
      setDrafts({})
      onConfigChanged()
      showToast('ok', `Deleted all ${lanes.length} strategy lanes`)
    } catch (error: unknown) {
      showToast('err', (error as Error).message || 'Failed to delete all lanes')
    }
  }

  return (
    <div className="lanes-section">
      <div className="lane-section-note">⚡ Matching rule: first enabled lane by priority wins. Lower priority number = evaluated first.</div>
      <div className="config-toolbar">
        <div className="lane-stats-bar" style={{ flex: 1 }}>
          <div className="lane-stat"><div className="lane-stat-num">{lanes.length}</div><div className="lane-stat-label">Total</div></div>
          <div className="lane-stat"><div className="lane-stat-num" style={{ color: '#22c55e' }}>{enabledCount}</div><div className="lane-stat-label">Enabled</div></div>
          <div className="lane-stat"><div className="lane-stat-num" style={{ color: '#ef4444' }}>{disabledCount}</div><div className="lane-stat-label">Disabled</div></div>
          <div className="lane-stat"><div className="lane-stat-num" style={{ color: '#eab308' }}>{timeGateCount}</div><div className="lane-stat-label">With Time Gate</div></div>
        </div>
        {/* Bulk Actions */}
        <div style={{ display: 'flex', gap: 4, marginRight: 8 }}>
          <button
            onClick={handleEnableAllLanes}
            disabled={enabledCount === lanes.length}
            title="Enable all lanes"
            style={{ padding: '5px 10px', background: enabledCount === lanes.length ? '#1e293b' : 'rgba(34, 197, 94, 0.15)', color: enabledCount === lanes.length ? '#475569' : '#22c55e', border: '1px solid', borderColor: enabledCount === lanes.length ? '#334155' : 'rgba(34, 197, 94, 0.3)', borderRadius: 5, cursor: enabledCount === lanes.length ? 'default' : 'pointer', fontSize: 11, fontWeight: 600 }}
          >
            ✓ Enable All
          </button>
          <button
            onClick={handleDisableAllLanes}
            disabled={enabledCount === 0}
            title="Disable all lanes"
            style={{ padding: '5px 10px', background: enabledCount === 0 ? '#1e293b' : 'rgba(249, 115, 22, 0.15)', color: enabledCount === 0 ? '#475569' : '#f97316', border: '1px solid', borderColor: enabledCount === 0 ? '#334155' : 'rgba(249, 115, 22, 0.3)', borderRadius: 5, cursor: enabledCount === 0 ? 'default' : 'pointer', fontSize: 11, fontWeight: 600 }}
          >
            ✗ Disable All
          </button>
          <button
            onClick={handleDeleteAllLanes}
            disabled={lanes.length === 0 || deleteLaneMutation.isPending}
            title="Delete all lanes"
            style={{ padding: '5px 10px', background: lanes.length === 0 ? '#1e293b' : 'rgba(239, 68, 68, 0.15)', color: lanes.length === 0 ? '#475569' : '#ef4444', border: '1px solid', borderColor: lanes.length === 0 ? '#334155' : 'rgba(239, 68, 68, 0.3)', borderRadius: 5, cursor: lanes.length === 0 ? 'default' : 'pointer', fontSize: 11, fontWeight: 600 }}
          >
            🗑 Delete All
          </button>
        </div>
        <button
          onClick={() => setShowCreateForm(f => !f)}
          style={{ padding: '6px 14px', background: showCreateForm ? '#475569' : '#3b82f6', color: '#fff', border: 'none', borderRadius: 6, cursor: 'pointer', fontSize: 12, fontWeight: 600, marginRight: 8 }}
        >
          {showCreateForm ? 'Cancel' : '+ Add Lane'}
        </button>
        <LegacySaveArea isDirty={isDirty} onSave={saveAllChanges} disabled={saveLaneMutation.isPending} pending={saveLaneMutation.isPending} />
      </div>

      {/* Create Lane Form */}
      {showCreateForm && (
        <div style={{ margin: '12px 0', padding: 16, background: 'rgba(59, 130, 246, 0.08)', border: '1px solid rgba(59, 130, 246, 0.25)', borderRadius: 10 }}>
          <div style={{ fontSize: 13, fontWeight: 700, color: '#e2e8f0', marginBottom: 12 }}>New Strategy Lane</div>
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr 1fr', gap: 10, marginBottom: 10 }}>
            <div>
              <label style={{ fontSize: 11, color: '#94a3b8', display: 'block', marginBottom: 4 }}>Lane Name</label>
              <input type="text" value={newLaneName} onChange={e => setNewLaneName(e.target.value)} placeholder="e.g. Morning Breakout"
                style={{ width: '100%', padding: '8px 10px', background: '#1e293b', border: '1px solid #334155', borderRadius: 6, color: '#e2e8f0', fontSize: 13 }} />
            </div>
            <div>
              <label style={{ fontSize: 11, color: '#94a3b8', display: 'block', marginBottom: 4 }}>Priority (lower = first)</label>
              <input type="number" value={newLanePriority} onChange={e => setNewLanePriority(e.target.value)} min={1} max={999}
                style={{ width: '100%', padding: '8px 10px', background: '#1e293b', border: '1px solid #334155', borderRadius: 6, color: '#e2e8f0', fontSize: 13 }} />
            </div>
            <div>
              <label style={{ fontSize: 11, color: '#94a3b8', display: 'block', marginBottom: 4 }}>Edge Description (optional)</label>
              <input type="text" value={newLaneDescription} onChange={e => setNewLaneDescription(e.target.value)} placeholder="e.g. Catches opening momentum"
                style={{ width: '100%', padding: '8px 10px', background: '#1e293b', border: '1px solid #334155', borderRadius: 6, color: '#e2e8f0', fontSize: 13 }} />
            </div>
          </div>
          <ScannerDirectionalPicker
            allScannerNames={allScannerNames}
            selectedCall={selectedCallScanners}
            selectedPut={selectedPutScanners}
            onCallChange={setSelectedCallScanners}
            onPutChange={setSelectedPutScanners}
          />
          {/* Confirmation Window */}
          {(selectedCallScanners.length >= 2 || selectedPutScanners.length >= 2) && (
            <div style={{ marginBottom: 12, display: 'flex', alignItems: 'center', gap: 10 }}>
              <label style={{ fontSize: 11, color: '#94a3b8', whiteSpace: 'nowrap' }}>Scanner confirmation window:</label>
              <select value={confirmationWindow} onChange={e => setConfirmationWindow(e.target.value)}
                style={{ padding: '6px 10px', background: '#1e293b', border: '1px solid #334155', borderRadius: 6, color: '#e2e8f0', fontSize: 12 }}>
                {[1, 2, 3, 5, 10, 15, 20, 30].map(m => (<option key={m} value={m}>{m} min</option>))}
              </select>
              <span style={{ fontSize: 11, color: '#64748b' }}>All scanners per side must fire within this window</span>
            </div>
          )}
          <div style={{ display: 'flex', gap: 8, justifyContent: 'flex-end' }}>
            <button onClick={resetCreateForm}
              style={{ padding: '6px 14px', background: '#334155', color: '#94a3b8', border: 'none', borderRadius: 6, cursor: 'pointer', fontSize: 12 }}>Cancel</button>
            <button onClick={handleCreateLane}
              disabled={!newLaneName.trim() || (selectedCallScanners.length === 0 && selectedPutScanners.length === 0) || createLaneMutation.isPending}
              style={{ padding: '6px 16px',
                background: !newLaneName.trim() || (selectedCallScanners.length === 0 && selectedPutScanners.length === 0) ? '#334155' : '#22c55e',
                color: '#fff', border: 'none', borderRadius: 6, cursor: 'pointer', fontSize: 12, fontWeight: 600,
                opacity: createLaneMutation.isPending ? 0.6 : 1 }}>
              {createLaneMutation.isPending ? 'Creating...' : 'Create Lane'}
            </button>
          </div>
        </div>
      )}


      <div className="lane-cards-grid">
        {lanes.map(lane => {
          const draft = drafts[lane.lane_id] || {}
          const enabled = draft.enabled ?? lane.enabled
          const mergedLane = { ...lane, ...draft }
          const hunterloop = getHunterLoopConfig((draft.hunterloop ?? lane.hunterloop) as { mode?: string; profile?: string; engine?: string } | null)
          const patterns = getLanePatterns(mergedLane.scanner_patterns)
          const status = getLaneStatus(mergedLane, enabled)
          const timeGateStart = formatEtMinutes(lane.time_gate_start_minutes)
          const timeGateEnd = formatEtMinutes(lane.time_gate_end_minutes)

          return (
            <div key={lane.lane_id} className={`lane-card ${enabled ? '' : 'disabled'}`}>
              <div className="lane-card-header">
                <div className="lane-card-title">
                  <label className="toggle">
                    <input type="checkbox" checked={enabled} onChange={e => updateDraft(lane.lane_id, 'enabled', e.target.checked)} />
                    <span className="slider" />
                  </label>
                  <span className="lane-card-name">{lane.name}</span>
                  <StrategyInfoTrigger
                    strategyId={lane.lane_id}
                    open={openDocCards[lane.lane_id] ?? false}
                    onToggle={() => setOpenDocCards(prev => ({ ...prev, [lane.lane_id]: !(prev[lane.lane_id] ?? false) }))}
                  />
                  <span className={`lane-status-badge ${status.className}`}>{status.label}</span>
                  {lane.time_gate_enabled && timeGateStart && timeGateEnd && (
                    <span style={{ fontSize: 9, padding: '2px 6px', borderRadius: 4, background: 'rgba(251,191,36,0.08)', border: '1px solid rgba(251,191,36,0.2)', color: '#fbbf24', fontWeight: 600, whiteSpace: 'nowrap' }}>
                      ⏰{timeGateStart}–{timeGateEnd}
                    </span>
                  )}
                </div>
                <div style={{ display: 'flex', gap: 6, alignItems: 'center' }}>
                  <select
                    className="lane-priority-badge"
                    value={draft.priority ?? lane.priority}
                    onChange={e => updateDraft(lane.lane_id, 'priority', parseInt(e.target.value, 10))}
                    style={{ appearance: 'none', padding: '2px 8px', fontSize: 11, fontWeight: 700, background: '#1e293b', color: '#94a3b8', border: '1px solid #334155', borderRadius: 4, cursor: 'pointer', textAlign: 'center', width: 48 }}
                    title="Priority (lower = evaluated first)"
                  >
                    {/* Must include the STORED value — 13 of 22 live strategies
                        have a priority outside this preset list (4/8/9/15/16/21/
                        22/23/24/100/101) and every one of them rendered as "P1",
                        hiding the real evaluation order. */}
                    {priorityOptions(draft.priority ?? lane.priority).map(o => (
                      <option key={o.value} value={o.value}>{o.label}</option>
                    ))}
                  </select>
                  <button
                    onClick={() => setDeleteConfirmId(lane.lane_id)}
                    title={`Delete lane "${lane.name}"`}
                    style={{ padding: '3px 8px', background: 'rgba(239, 68, 68, 0.1)', border: '1px solid rgba(239, 68, 68, 0.4)', borderRadius: 4, color: '#ef4444', cursor: 'pointer', fontSize: 12, opacity: 1, transition: 'all 0.15s', lineHeight: 1 }}
                    onMouseEnter={e => { e.currentTarget.style.background = 'rgba(239, 68, 68, 0.2)'; e.currentTarget.style.borderColor = 'rgba(239, 68, 68, 0.7)' }}
                    onMouseLeave={e => { e.currentTarget.style.background = 'rgba(239, 68, 68, 0.1)'; e.currentTarget.style.borderColor = 'rgba(239, 68, 68, 0.4)' }}
                  >
                    <span style={{ fontSize: 13 }}>🗑</span>
                  </button>
                </div>
              </div>

              <div className="lane-card-body">
                {openDocCards[lane.lane_id] && (
                  <StrategyDocCard
                    strategyId={lane.lane_id}
                    onClose={() => setOpenDocCards(prev => ({ ...prev, [lane.lane_id]: false }))}
                  />
                )}

                <div className="lane-scanners">
                  <DirectionalScannerEditor
                    callPatterns={getLanePatterns((draft.scanner_patterns_call ?? lane.scanner_patterns_call) as string[] | string || [])}
                    putPatterns={getLanePatterns((draft.scanner_patterns_put ?? lane.scanner_patterns_put) as string[] | string || [])}
                    allScannerNames={allScannerNames}
                    onCallChange={p => updateDraft(lane.lane_id, 'scanner_patterns_call' as keyof StrategyLane, p)}
                    onPutChange={p => updateDraft(lane.lane_id, 'scanner_patterns_put' as keyof StrategyLane, p)}
                    onRegisterScanner={async (name) => {
                      try {
                        await saveScannerMutation.mutateAsync({ name, data: { enabled: true, telegram: false, email: false, owner: 'Veera' } })
                        onConfigChanged()
                        showToast('ok', `Scanner "${name}" registered`)
                      } catch { showToast('err', `Failed to register "${name}"`) }
                    }}
                  />
                </div>

                <VeeraRuleRows
                  enabled={Boolean(draft.veera_rules_enabled ?? lane.veera_rules_enabled)}
                  getValue={field => Boolean(draft[field] ?? lane[field])}
                  getFloat={field => {
                    const v = draft[field as keyof typeof draft] ?? lane[field as keyof typeof lane]
                    return typeof v === 'number' ? v : 0.0
                  }}
                  onEnabledChange={next => updateDraft(lane.lane_id, 'veera_rules_enabled', next)}
                  onToggle={(field, next) => updateDraft(lane.lane_id, field, next)}
                  onUpdateFloat={(field, next) => updateDraft(lane.lane_id, field as keyof StrategyLane, next)}
                  engineId={hunterloop.engine}
                />

                {/* Option Gateway — per-lane override (NULL = inherit from strategy) */}
                <OptionGatewayRows
                  entityId={lane.lane_id}
                  getValue={field => draft[field as keyof typeof draft] ?? (lane as any)[field]}
                  onUpdate={(field, value) => updateDraft(lane.lane_id, field as keyof StrategyLane, value)}
                />

                <GatesPanel
                  value={(draft.gates as StrategyGates | undefined) ?? lane.gates ?? {}}
                  onChange={next => updateDraft(lane.lane_id, 'gates' as keyof StrategyLane, next)}
                  strategyId={lane.lane_id}
                />
                {/* Wealth + Shield row */}
                <div style={{ display: 'flex', gap: 8, alignItems: 'center', flexWrap: 'wrap' }}>
                  {wealthModels.length > 0 && (
                    <div style={{ display: 'flex', alignItems: 'center', gap: 6, flex: 1, minWidth: 140 }}>
                      <span style={{ fontSize: 9, color: '#64748b', whiteSpace: 'nowrap' }}>💰</span>
                      <select
                        className="lane-hunter-select"
                        value={draft.wealth_model ?? lane.wealth_model ?? ''}
                        onChange={e => updateDraft(lane.lane_id, 'wealth_model' as keyof StrategyLane, e.target.value || null)}
                        style={{ flex: 1 }}
                      >
                        <option value="">Global Default</option>
                        {wealthModels.map(m => (
                          <option key={m} value={m}>{m}</option>
                        ))}
                      </select>
                    </div>
                  )}
                  <div style={{ display: 'flex', alignItems: 'center', gap: 6, flex: 1, minWidth: 140 }}>
                    <span style={{ fontSize: 9, color: '#64748b', whiteSpace: 'nowrap' }}>🛡️</span>
                    <select
                      className="lane-hunter-select"
                      value={shieldChoice(draft.shield ?? lane.shield)}
                      onChange={e => updateDraft(lane.lane_id, 'shield' as keyof StrategyLane, (e.target.value || 'day_shield') as any)}
                      style={{ flex: 1 }}
                    >
                      <option value="day_shield">🌅 Day Shield</option>
                      <option value="rapid_shield">⚡ Rapid Shield</option>
                    </select>
                  </div>
                </div>

                <StrategyCustomErrorBoundary>
                  <StrategyCustomCard
                    value={(draft.strategy_custom ?? lane.strategy_custom) as any}
                    onChange={next => updateDraft(lane.lane_id, 'strategy_custom' as keyof StrategyLane, next)}
                  />
                </StrategyCustomErrorBoundary>

                {/* ── Spread Execution Mode ── */}
                <SpreadExecutionCard
                  executionType={(draft.execution_type ?? lane.execution_type ?? 'single') as string}
                  spreadConfigJson={(draft.spread_config_json ?? lane.spread_config_json ?? null) as string | null}
                  onExecutionTypeChange={next => updateDraft(lane.lane_id, 'execution_type' as keyof StrategyLane, next)}
                  onSpreadConfigChange={next => updateDraft(lane.lane_id, 'spread_config_json' as keyof StrategyLane, next)}
                />
              </div>
            </div>
          )
        })}
      </div>

      {/* Delete Confirmation Dialog */}
      {deleteConfirmId && (
        <div style={{
          position: 'fixed', inset: 0, background: 'rgba(0,0,0,0.6)', display: 'flex',
          alignItems: 'center', justifyContent: 'center', zIndex: 9999,
        }}>
          <div style={{
            background: '#1e293b', border: '1px solid #334155', borderRadius: 12,
            padding: 24, maxWidth: 400, width: '90%',
          }}>
            <div style={{ fontSize: 15, fontWeight: 700, color: '#e2e8f0', marginBottom: 8 }}>
              Delete Lane
            </div>
            <p style={{ color: '#94a3b8', fontSize: 13, margin: '0 0 16px', lineHeight: 1.5 }}>
              Are you sure you want to delete <span style={{ color: '#ef4444', fontWeight: 600 }}>"{deleteConfirmId}"</span>?
              This cannot be undone.
            </p>
            <div style={{ display: 'flex', gap: 8, justifyContent: 'flex-end' }}>
              <button
                onClick={() => setDeleteConfirmId(null)}
                style={{ padding: '8px 16px', background: '#334155', color: '#94a3b8', border: 'none', borderRadius: 6, cursor: 'pointer', fontSize: 13 }}
              >
                Cancel
              </button>
              <button
                onClick={() => handleDeleteLane(deleteConfirmId)}
                disabled={deleteLaneMutation.isPending}
                style={{
                  padding: '8px 16px', background: '#ef4444', color: '#fff', border: 'none',
                  borderRadius: 6, cursor: 'pointer', fontSize: 13, fontWeight: 600,
                  opacity: deleteLaneMutation.isPending ? 0.6 : 1,
                }}
              >
                {deleteLaneMutation.isPending ? 'Deleting...' : 'Delete'}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  )
}

// ═══════════════════════════════════════════════════════════════════
// HUNTER PROFILES SECTION
// ═══════════════════════════════════════════════════════════════════

function HunterProfilesTabContent({ env, onConfigChanged, showToast: _showToast, registerSave }: ConfigSectionProps) {
  const { data, isLoading } = useHunters(env)
  const saveMutation = useSaveHunters(env)
  const [statDays, setStatDays] = useState(30)
  const { data: statsData } = useHunterStats(statDays)
  const stats = (statsData?.data?.stats ?? {}) as Record<string, import('../../services/api').HunterStatEntry>

  // Fetch HunterLoop optimizer config to check lane_pattern_bypass status
  const { data: hlData } = useConfigDomain('hunter_optimizer', env)
  const hlConfig = (hlData?.data ?? {}) as Record<string, unknown>
  const lanePatternBypassed = hlConfig.lane_pattern_bypass !== false && hlConfig.lane_pattern_bypass !== 0

  const [expandedProfile, setExpandedProfile] = useState<string | null>(null)
  const [showYaml, setShowYaml] = useState(false)
  const [search, setSearch] = useState('')
  const [profilesDraft, setProfilesDraft] = useState<Record<string, Record<string, any>>>({})
  const [timeoutDrafts, setTimeoutDrafts] = useState<Record<string, string>>({})
  const [yamlDraft, setYamlDraft] = useState('')
  const [profilesDirty, setProfilesDirty] = useState(false)
  const [yamlDirty, setYamlDirty] = useState(false)

  const sourceProfiles = (data?.data?.full_profiles || {}) as Record<string, Record<string, any>>
  const sourceYaml = typeof data?.data?.yaml_text === 'string' ? data.data.yaml_text : ''

  const profileEntries = Object.entries(profilesDraft)
  const enabledCount = profileEntries.filter(([, profile]) => profile?.enabled !== false).length
  const totalPatterns = profileEntries.reduce((sum, [, profile]) => sum + ((profile?.patterns as unknown[])?.length || 0), 0)
  const totalConditions = profileEntries.reduce(
    (sum, [, profile]) => sum + ((profile?.patterns as Array<{ conditions?: unknown[] }>) || []).reduce((inner, pattern) => inner + (pattern.conditions?.length || 0), 0),
    0,
  )
  const filteredProfiles = profileEntries.filter(([name]) => name.toLowerCase().includes(search.trim().toLowerCase()))

  useEffect(() => {
    if (!profilesDirty && data?.data?.full_profiles) {
      setProfilesDraft(deepClone(data.data.full_profiles))
      setTimeoutDrafts(
        Object.fromEntries(
          Object.entries(data.data.full_profiles).map(([name, profile]) => [name, String(profile.timeout_seconds || 900)]),
        ),
      )
    }
    if (!yamlDirty && typeof data?.data?.yaml_text === 'string') {
      setYamlDraft(data.data.yaml_text)
    }
  }, [data?.data?.full_profiles, data?.data?.yaml_text, profilesDirty, yamlDirty])

  useEffect(() => {
    setExpandedProfile(null)
    setShowYaml(false)
    setSearch('')
    setProfilesDraft({})
    setTimeoutDrafts({})
    setYamlDraft('')
    setProfilesDirty(false)
    setYamlDirty(false)
  }, [env])

  // Register save for "Save & Apply"
  const hunterIsDirty = profilesDirty || yamlDirty

  const saveProfiles = async () => {
    try {
      await saveMutation.mutateAsync({ full_profiles: profilesDraft })
      setProfilesDirty(false)
      onConfigChanged()
      _showToast('ok', 'Hunter profiles saved')
    } catch (e: unknown) {
      _showToast('err', (e as Error).message || 'Hunter profile save failed')
    }
  }

  const saveProfilesRef = useRef(saveProfiles)
  useEffect(() => { saveProfilesRef.current = saveProfiles })
  useEffect(() => {
    if (!registerSave) return
    registerSave('hunters', hunterIsDirty ? () => saveProfilesRef.current() : null)
    return () => { registerSave('hunters', null) }
  }, [hunterIsDirty, registerSave])

  const saveYaml = async () => {
    try {
      await saveMutation.mutateAsync({ yaml_text: yamlDraft })
      setYamlDirty(false)
      onConfigChanged()
      _showToast('ok', 'Hunter profiles saved')
    } catch (e: unknown) {
      _showToast('err', (e as Error).message || 'Hunter profile save failed')
    }
  }

  const updateTimeout = (profileName: string, timeoutSeconds: number) => {
    const nextProfiles = deepClone(profilesDraft)
    const clamped = Math.min(7200, Math.max(60, Number.isFinite(timeoutSeconds) ? timeoutSeconds : 900))
    setTimeoutDrafts(d => ({ ...d, [profileName]: String(clamped) }))
    nextProfiles[profileName] = { ...nextProfiles[profileName], timeout_seconds: clamped }
    setProfilesDraft(nextProfiles)
    setProfilesDirty(true)
  }

  const togglePattern = (profileName: string, patternIndex: number, enabled: boolean) => {
    const nextProfiles = deepClone(profilesDraft)
    if (nextProfiles[profileName]?.patterns?.[patternIndex]) {
      nextProfiles[profileName].patterns[patternIndex].enabled = enabled
      setProfilesDraft(nextProfiles)
      setProfilesDirty(true)
    }
  }

  const toggleCondition = (profileName: string, patternIndex: number, conditionIndex: number, enabled: boolean) => {
    const nextProfiles = deepClone(profilesDraft)
    if (nextProfiles[profileName]?.patterns?.[patternIndex]?.conditions?.[conditionIndex]) {
      nextProfiles[profileName].patterns[patternIndex].conditions[conditionIndex].enabled = enabled
      setProfilesDraft(nextProfiles)
      setProfilesDirty(true)
    }
  }

  // Timeout preset buttons
  const TIMEOUT_PRESETS = [
    { label: '5m',  sec: 300 },
    { label: '10m', sec: 600 },
    { label: '15m', sec: 900 },
    { label: '20m', sec: 1200 },
    { label: '30m', sec: 1800 },
  ]

  const fmtDuration = (sec: number | null) => {
    if (!sec) return '—'
    if (sec < 60) return `${sec}s`
    return `${Math.round(sec / 60)}m`
  }

  if (isLoading) return <div className="scanner-loading">Loading hunters...</div>

  return (
    <div className="hunters-section">
      {/* Bypass Status Banner */}
      {lanePatternBypassed ? (
        <div style={{
          background: 'linear-gradient(135deg, #1e293b 0%, #0f172a 100%)',
          border: '1px solid #334155',
          borderRadius: 8,
          padding: '10px 16px',
          marginBottom: 12,
          display: 'flex',
          alignItems: 'center',
          gap: 10,
        }}>
          <span style={{ fontSize: 16 }}>ℹ️</span>
          <div style={{ flex: 1 }}>
            <div style={{ fontSize: 11, color: '#94a3b8', fontWeight: 600 }}>
              These profiles are for legacy strategies only
            </div>
            <div style={{ fontSize: 10, color: '#64748b', marginTop: 2 }}>
              Veera &amp; Lane strategies bypass these patterns — entry is decided by the HunterLoop Engine
              (Veera HL, Context+Trigger, etc.). Change this in HunterLoop → <code style={{ color: '#c9a84c', fontSize: 10 }}>lane_pattern_bypass</code>
            </div>
          </div>
          <span style={{
            fontSize: 9,
            color: '#22c55e',
            background: '#14532d33',
            padding: '3px 8px',
            borderRadius: 4,
            fontWeight: 600,
            whiteSpace: 'nowrap',
          }}>ENGINE PASSTHROUGH</span>
        </div>
      ) : (
        <div style={{
          background: 'linear-gradient(135deg, #1e293b 0%, #0f172a 100%)',
          border: '1px solid #92400e',
          borderRadius: 8,
          padding: '10px 16px',
          marginBottom: 12,
          display: 'flex',
          alignItems: 'center',
          gap: 10,
        }}>
          <span style={{ fontSize: 16 }}>⚠️</span>
          <div style={{ flex: 1 }}>
            <div style={{ fontSize: 11, color: '#fbbf24', fontWeight: 600 }}>
              Pattern gate ACTIVE for all strategies
            </div>
            <div style={{ fontSize: 10, color: '#64748b', marginTop: 2 }}>
              Veera &amp; Lane strategies must pass these patterns before the engine evaluates.
              This adds an extra entry gate. Set <code style={{ color: '#c9a84c', fontSize: 10 }}>lane_pattern_bypass = ON</code> in HunterLoop to let the engine decide alone.
            </div>
          </div>
          <span style={{
            fontSize: 9,
            color: '#fbbf24',
            background: '#92400e33',
            padding: '3px 8px',
            borderRadius: 4,
            fontWeight: 600,
            whiteSpace: 'nowrap',
          }}>PATTERN GATE ON</span>
        </div>
      )}

      {/* Stats Bar */}
      <div className="hunter-stats-bar">
        <div className="hunter-stat"><span className="hunter-stat-num">{profileEntries.length}</span><span className="hunter-stat-label">Profiles</span></div>
        <div className="hunter-stat"><span className="hunter-stat-num" style={{ color: '#22c55e' }}>{enabledCount}</span><span className="hunter-stat-label">Enabled</span></div>
        <div className="hunter-stat"><span className="hunter-stat-num" style={{ color: '#c9a84c' }}>{totalPatterns}</span><span className="hunter-stat-label">Patterns</span></div>
        <div className="hunter-stat"><span className="hunter-stat-num" style={{ color: '#3b82f6' }}>{totalConditions}</span><span className="hunter-stat-label">Conditions</span></div>
        <div className="scanner-search-box" style={{ maxWidth: 200 }}>
          <span className="scanner-search-icon">🔍</span>
          <input type="text" placeholder="Search profiles..." value={search} onChange={e => setSearch(e.target.value)} />
        </div>
        {/* Stats period selector */}
        <div style={{ display: 'flex', alignItems: 'center', gap: 4, marginLeft: 8 }}>
          <span style={{ fontSize: 9, color: '#475569' }}>Stats:</span>
          {[7, 30, 90].map(d => (
            <button key={d} className={`hunter-days-btn ${statDays === d ? 'active' : ''}`} onClick={() => setStatDays(d)}>{d}d</button>
          ))}
        </div>
        <div style={{ marginLeft: 'auto' }}>
          <button className="btn" onClick={() => setShowYaml(v => !v)}>{showYaml ? 'Card View' : 'YAML View'}</button>
        </div>
      </div>

      {showYaml ? (
        <div className="config-domain-form">
          <textarea
            className="config-domain-input"
            style={{ minHeight: 420, width: '100%', fontFamily: 'inherit', lineHeight: 1.5 }}
            value={yamlDraft}
            onChange={e => { setYamlDraft(e.target.value); setYamlDirty(true) }}
          />
          <LegacySaveArea isDirty={yamlDirty || yamlDraft !== sourceYaml} onSave={saveYaml} disabled={saveMutation.isPending} pending={saveMutation.isPending} saveLabel="Save YAML" />
        </div>
      ) : (
        <div className="config-section-stack">
          <div className="hunter-cards-grid">
            {filteredProfiles.map(([name, profile]) => {
              const isExpanded = expandedProfile === name
              const patterns = (profile.patterns as Array<{ name?: string; enabled?: boolean; conditions?: Array<{ type?: string; params?: Record<string, unknown>; enabled?: boolean }> }>) || []
              const timeoutSeconds = Number(profile.timeout_seconds || 900)
              const enabledPatterns = patterns.filter(p => p.enabled !== false).length
              const enabledConditions = patterns.reduce((s, p) => s + (p.conditions?.filter(c => c.enabled !== false).length ?? 0), 0)
              const totalConds = patterns.reduce((s, p) => s + (p.conditions?.length ?? 0), 0)
              const isCall = name.toLowerCase().includes('call')
              const isPut = name.toLowerCase().includes('put')
              const dirIcon = isCall ? '📈' : isPut ? '📉' : '🎯'
              const dirColor = isCall ? '#4ade80' : isPut ? '#f87171' : '#c9a84c'

              // Match stats — try exact name, then partial match
              const profileStats = stats[name] ?? Object.entries(stats).find(([k]) => k.toLowerCase().includes(name.toLowerCase()))?.[1]
              const fireScore = profileStats?.avg_fire_score
              const firePct = profileStats?.fire_rate_pct ?? 0
              const fireColor = firePct >= 60 ? '#4ade80' : firePct >= 30 ? '#c9a84c' : '#f87171'

              return (
                <div key={name} className={`hunter-card ${isExpanded ? 'expanded' : ''}`}>
                  {/* ── Header ── */}
                  <div className="hunter-card-header" onClick={() => setExpandedProfile(isExpanded ? null : name)} style={{ cursor: 'pointer' }}>
                    <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                      <span style={{ fontSize: 14, color: dirColor }}>{dirIcon}</span>
                      <span className="hunter-card-name">{name}</span>
                    </div>
                    <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                      <span style={{ fontSize: 9, color: '#475569' }}>
                        Patience: <strong style={{ color: '#c9a84c' }}>
                          {timeoutSeconds < 600 ? 'Aggressive' : timeoutSeconds <= 900 ? 'Balanced' : timeoutSeconds <= 1500 ? 'Patient' : 'Very Patient'}
                        </strong>
                      </span>
                      <span style={{ color: '#334155', fontSize: 9 }}>({Math.round(timeoutSeconds / 60)}m)</span>
                    </div>
                  </div>

                  {/* ── Patience selector ── */}
                  <div className="hunter-patience-row" onClick={e => e.stopPropagation()}>
                    {TIMEOUT_PRESETS.map(p => {
                      const label = p.sec < 600 ? 'Aggressive' : p.sec <= 900 ? 'Balanced' : p.sec <= 1500 ? 'Patient' : 'Very Patient'
                      const isActive = Number(timeoutDrafts[name] ?? timeoutSeconds) === p.sec
                      return (
                        <button
                          key={p.sec}
                          className={`hunter-patience-btn ${isActive ? 'active' : ''}`}
                          onClick={() => updateTimeout(name, p.sec)}
                          title={`Hunter waits up to ${p.label} on the 2-min chart before giving up`}
                        >
                          <span className="hunter-patience-name">{label}</span>
                          <span className="hunter-patience-time">{p.label}</span>
                        </button>
                      )
                    })}
                  </div>

                  {/* ── Live performance stats ── */}
                  {profileStats ? (
                    <div className="hunter-perf-strip">
                      <div className="hunter-perf-cell">
                        <span className="hunter-perf-val" style={{ color: fireColor }}>{firePct}%</span>
                        <span className="hunter-perf-label">fire rate</span>
                      </div>
                      <div className="hunter-perf-cell">
                        <span className="hunter-perf-val">{profileStats.fires}</span>
                        <span className="hunter-perf-label">fired</span>
                      </div>
                      <div className="hunter-perf-cell">
                        <span className="hunter-perf-val" style={{ color: '#f87171' }}>{profileStats.expires}</span>
                        <span className="hunter-perf-label">expired</span>
                      </div>
                      <div className="hunter-perf-cell">
                        <span className="hunter-perf-val" style={{ color: '#c9a84c' }}>{fireScore ?? '—'}</span>
                        <span className="hunter-perf-label">avg score</span>
                      </div>
                      <div className="hunter-perf-cell">
                        <span className="hunter-perf-val">{fmtDuration(profileStats.avg_fire_duration_sec ?? null)}</span>
                        <span className="hunter-perf-label">avg hunt</span>
                      </div>
                    </div>
                  ) : (
                    <div className="hunter-perf-strip" style={{ justifyContent: 'center' }}>
                      <span style={{ fontSize: 9, color: '#334155' }}>No hunt data for last {statDays}d</span>
                    </div>
                  )}

                  {/* ── Top expire reasons ── */}
                  {profileStats?.top_expire_reasons?.length ? (
                    <div className="hunter-expire-reasons">
                      <span style={{ fontSize: 9, color: '#475569', marginRight: 6 }}>Top expires:</span>
                      {profileStats.top_expire_reasons.map((r: { reason: string; count: number }, i: number) => (
                        <span key={i} className="hunter-expire-tag" title={r.reason}>{r.reason.replace(/_/g, ' ')} ×{r.count}</span>
                      ))}
                    </div>
                  ) : null}

                  {/* ── Pattern / condition summary ── */}
                  <div className="hunter-card-stats" onClick={() => setExpandedProfile(isExpanded ? null : name)} style={{ cursor: 'pointer' }}>
                    <div className="hunter-card-stat">
                      <span className="hunter-card-stat-icon">📋</span>
                      <span className="hunter-card-stat-val">{enabledPatterns}<span style={{ color: '#475569', fontSize: 9 }}>/{patterns.length}</span></span>
                      <span className="hunter-card-stat-label">patterns active</span>
                    </div>
                    <div className="hunter-card-stat">
                      <span className="hunter-card-stat-icon">✓</span>
                      <span className="hunter-card-stat-val">{enabledConditions}<span style={{ color: '#475569', fontSize: 9 }}>/{totalConds}</span></span>
                      <span className="hunter-card-stat-label">conditions active</span>
                    </div>
                    {/* Score gate visual */}
                    <div className="hunter-score-gate">
                      <span style={{ fontSize: 9, color: '#475569' }}>FIRE ≥</span>
                      <span style={{ fontSize: 11, color: '#c9a84c', fontWeight: 700 }}>{profile.min_fire_score ?? 70}</span>
                      <span style={{ fontSize: 9, color: '#334155', margin: '0 4px' }}>|</span>
                      <span style={{ fontSize: 9, color: '#475569' }}>ARM ≥</span>
                      <span style={{ fontSize: 11, color: '#3b82f6', fontWeight: 700 }}>{profile.min_arm_score ?? 55}</span>
                    </div>
                  </div>

                  {/* ── Expanded patterns ── */}
                  {isExpanded && patterns.length > 0 && (
                    <div className="hunter-card-patterns">
                      {patterns.map((pattern, idx) => (
                        <div key={idx} className={`hunter-pattern ${pattern.enabled === false ? 'disabled' : ''}`}>
                          <div className="hunter-pattern-header">
                            <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                              <label className="toggle toggle-sm" onClick={e => e.stopPropagation()}>
                                <input type="checkbox" checked={pattern.enabled !== false}
                                  onChange={e => togglePattern(name, idx, e.target.checked)} />
                                <span className="slider" />
                              </label>
                              <span className="hunter-pattern-name">{pattern.name || `Pattern ${idx + 1}`}</span>
                            </div>
                            <span className="hunter-pattern-conditions">
                              {pattern.conditions?.filter(c => c.enabled !== false).length ?? 0}/{pattern.conditions?.length ?? 0} active
                            </span>
                          </div>
                          {pattern.conditions && (
                            <div className="hunter-pattern-conditions-list" style={pattern.enabled === false ? { opacity: 0.4 } : undefined}>
                              {pattern.conditions.map((cond, cidx: number) => (
                                <div key={cidx} className={`hunter-condition ${cond.enabled === false ? 'disabled' : ''}`}>
                                  <label className="toggle toggle-xs" onClick={e => e.stopPropagation()}>
                                    <input type="checkbox" checked={cond.enabled !== false}
                                      onChange={e => toggleCondition(name, idx, cidx, e.target.checked)} />
                                    <span className="slider" />
                                  </label>
                                  <span className="hunter-condition-type">{cond.type}</span>
                                  <span className="hunter-condition-desc">{formatConditionParams((cond.params as Record<string, unknown>) || {})}</span>
                                </div>
                              ))}
                            </div>
                          )}
                        </div>
                      ))}
                    </div>
                  )}

                  <div className="hunter-card-expand" onClick={() => setExpandedProfile(isExpanded ? null : name)}>
                    {isExpanded ? '▲ Collapse' : '▼ Expand patterns'}
                  </div>
                </div>
              )
            })}
          </div>
          <LegacySaveArea
            isDirty={profilesDirty || JSON.stringify(profilesDraft) !== JSON.stringify(sourceProfiles)}
            onSave={saveProfiles}
            disabled={saveMutation.isPending}
            pending={saveMutation.isPending}
          />
        </div>
      )}
    </div>
  )
}
// HUNTERLOOP SECTION
// ═══════════════════════════════════════════════════════════════════

function HunterToggleRow({
  label,
  help,
  checked,
  onChange,
  color,
  disabled,
}: {
  label: string
  help: string
  checked: boolean
  onChange: (next: boolean) => void
  color?: string
  disabled?: boolean
}) {
  return (
    <div className="strat-toggle-row" style={disabled ? { opacity: 0.5, pointerEvents: 'none' } : undefined}>
      <div className="strat-label" style={color ? { color } : undefined}>
        {label}
        <span className="strat-sublabel">{help}</span>
      </div>
      <label className="toggle">
        <input type="checkbox" checked={checked} onChange={e => onChange(e.target.checked)} />
        <span className="slider" />
      </label>
    </div>
  )
}

function HunterNumberRow({
  label,
  help,
  value,
  onChange,
  unit,
  step = 'any',
  min,
  max,
  disabled,
}: {
  label: string
  help: string
  value: number
  onChange: (next: number) => void
  unit: string
  step?: number | string
  min?: number
  max?: number
  disabled?: boolean
}) {
  return (
    <div className="strat-field-row" style={disabled ? { opacity: 0.5, pointerEvents: 'none' } : undefined}>
      <div className="strat-label">
        {label}
        <span className="strat-sublabel">{help}</span>
      </div>
      <input
        type="number"
        className="strat-input"
        value={value}
        step={step}
        min={min}
        max={max}
        onChange={e => onChange(Number(e.target.value))}
      />
      <span className="strat-unit">{unit}</span>
    </div>
  )
}

function HunterSelectRow({
  label,
  help,
  value,
  onChange,
  options,
  unit = '',
  disabled,
}: {
  label: string
  help: string
  value: string
  onChange: (next: string) => void
  options: Array<{ value: string; label: string }>
  unit?: string
  disabled?: boolean
}) {
  return (
    <div className="strat-field-row" style={disabled ? { opacity: 0.5, pointerEvents: 'none' } : undefined}>
      <div className="strat-label">
        {label}
        <span className="strat-sublabel">{help}</span>
      </div>
      <select className="strat-input" value={value} onChange={e => onChange(e.target.value)}>
        {options.map(option => (
          <option key={option.value} value={option.value}>
            {option.label}
          </option>
        ))}
      </select>
      <span className="strat-unit">{unit}</span>
    </div>
  )
}

function HunterSectionCard({
  title,
  description,
  color,
  enabled,
  onToggle,
  children,
  style,
}: {
  title: string
  description?: string
  color?: string
  enabled?: boolean
  onToggle?: (next: boolean) => void
  children: ReactNode
  style?: CSSProperties
}) {
  return (
    <div className="strat-section" style={style ? style : color ? { borderColor: color } : undefined}>
      <div className="strat-title" style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', color: color || '#c9a84c' }}>
        <span>{title}</span>
        {onToggle && (
          <label className="toggle">
            <input type="checkbox" checked={Boolean(enabled)} onChange={e => onToggle(e.target.checked)} />
            <span className="slider" />
          </label>
        )}
      </div>
      {description && <div style={{ fontSize: 10, color: '#64748b', marginBottom: 10 }}>{description}</div>}
      <div style={onToggle && !enabled ? { opacity: 0.5, pointerEvents: 'none' } : undefined}>{children}</div>
    </div>
  )
}

function HunterOptimizerSection({ env, onConfigChanged, showToast, registerSave, onEnginesChange }: ConfigSectionProps & { onEnginesChange: (engines: HLEngine[]) => void }) {
  const [activeTab, setActiveTab] = useState<'engines' | 'settings'>('engines')

  const { data, isLoading, error } = useConfigDomain('hunter_optimizer', env)
  const saveMutation = useSaveConfigDomain('hunter_optimizer', env)
  const [drafts, setDrafts] = useState<Record<string, unknown>>({})

  // Hunt Capacity panel reads/saves strategy_engine domain
  const { data: seData } = useConfigDomain('strategy_engine', env)
  const seSaveMutation = useSaveConfigDomain('strategy_engine', env)
  const [seDrafts, setSeDrafts] = useState<Record<string, unknown>>({})
  const seValues = (seData?.data?.values || {}) as Record<string, unknown>
  const getSeVal = (key: string) => (seDrafts[key] !== undefined ? seDrafts[key] : seValues[key])
  const getSeNum = (key: string, fallback = 0) => Number(getSeVal(key) ?? fallback)
  const getSeBool = (key: string, fallback = false) => Boolean(getSeVal(key) ?? fallback)
  const updateSeDraft = (key: string, value: unknown) => setSeDrafts(current => ({ ...current, [key]: value }))
  const isSeDirty = Object.keys(seDrafts).length > 0

  const values = (data?.data?.values || {}) as Record<string, unknown>
  const getValue = (key: string) => (drafts[key] !== undefined ? drafts[key] : values[key])
  const getBool = (key: string, fallback = false) => Boolean(getValue(key) ?? fallback)
  const getNum = (key: string, fallback = 0) => Number(getValue(key) ?? fallback)
  const getText = (key: string, fallback = '') => String(getValue(key) ?? fallback)
  const updateDraft = (key: string, value: unknown) => setDrafts(current => ({ ...current, [key]: value }))
  const isDirty = Object.keys(drafts).length > 0
  const seIsDirty = Object.keys(seDrafts).length > 0

  useEffect(() => {
    setDrafts({})
    setSeDrafts({})
  }, [env])

  // Register save for "Save & Apply"
  const combinedIsDirty = isDirty || seIsDirty
  const saveAllRef = useRef(async () => { await save(); if (seIsDirty) await saveHuntCapacity() })
  useEffect(() => { saveAllRef.current = async () => { if (isDirty) await save(); if (seIsDirty) await saveHuntCapacity() } })
  useEffect(() => {
    if (!registerSave) return
    registerSave('hunter_optimizer', combinedIsDirty ? () => saveAllRef.current() : null)
    return () => { registerSave('hunter_optimizer', null) }
  }, [combinedIsDirty, registerSave])

  const save = async () => {
    try {
      const merged = mergePathDrafts(values, drafts)
      await saveMutation.mutateAsync(merged)
      setDrafts({})
      onConfigChanged()
      showToast('ok', 'HunterLoop settings saved')
    } catch (saveError: unknown) {
      showToast('err', (saveError as Error).message || 'HunterLoop save failed')
    }
  }

  const saveHuntCapacity = async () => {
    try {
      const merged = { ...seValues, ...seDrafts }
      await seSaveMutation.mutateAsync(merged)
      setSeDrafts({})
      onConfigChanged()
      showToast('ok', 'Hunt capacity saved')
    } catch (saveError: unknown) {
      showToast('err', (saveError as Error).message || 'Hunt capacity save failed')
    }
  }

  if (isLoading) return <div className="scanner-loading">Loading hunter_optimizer...</div>
  if (error) return <div className="scanner-loading">Unable to load hunter_optimizer: {(error as Error).message}</div>

  const masterEnabled = getBool('hunterloop_enabled', true)
  const confirmationMode = getText('confirmation_mode', 'veera_hl')
  const parallelEnabled = getSeBool('enable_parallel_hunts', true)
  const liveEngines = React.useContext(LiveEnginesContext)

  return (
    <div className="config-domain-form">
      {/* ── Tab Bar ── */}
      <div style={{ display: 'flex', gap: 4, marginBottom: 20, borderBottom: '1px solid #1e293b', paddingBottom: 0 }}>
        {([
          { id: 'engines',  label: '🎯 Engines' },
          { id: 'settings', label: '⚙️ Settings' },
        ] as const).map(tab => (
          <button
            key={tab.id}
            onClick={() => setActiveTab(tab.id)}
            style={{
              padding: '8px 16px',
              background: activeTab === tab.id ? '#1e293b' : 'transparent',
              border: 'none',
              borderBottom: activeTab === tab.id ? '2px solid #c9a84c' : '2px solid transparent',
              borderRadius: '6px 6px 0 0',
              color: activeTab === tab.id ? '#e2e8f0' : '#64748b',
              cursor: 'pointer',
              fontSize: 12,
              fontWeight: activeTab === tab.id ? 700 : 400,
              transition: 'all 0.15s',
              marginBottom: -1,
            }}
          >
            {tab.label}
          </button>
        ))}
      </div>

      {/* ── ENGINES TAB ── */}
      {activeTab === 'engines' && (
        <HLEnginesTabContent env={env} showToast={showToast} onEnginesChange={onEnginesChange} />
      )}

      {/* ── SETTINGS TAB ── */}
      {activeTab === 'settings' && (<>

      {/* ── Hunt Capacity ── */}
      <div className="config-hunter-shared-panel" style={{ marginBottom: 16 }}>
        <div className="config-hunter-shared-header">
          <div>
            <div className="config-hunter-shared-title">🔢 Hunt Capacity</div>
            <div className="config-hunter-shared-copy">Controls how many hunts can run in parallel and how many live positions are allowed</div>
          </div>
        </div>
        <div style={{ padding: '0 16px 12px' }}>
          <ConfigToggleRow
            label="Enable Parallel Hunts"
            help="Allow multiple strategies to hunt in parallel."
            checked={parallelEnabled}
            onChange={next => updateSeDraft('enable_parallel_hunts', next)}
          />
          <ConfigInputRow
            label="Max Concurrent Hunts"
            help="Total hunts that may run at once."
            type="number"
            value={getSeNum('max_concurrent_hunts', 3)}
            onChange={next => updateSeDraft('max_concurrent_hunts', Number(next))}
            suffix={<span className="config-inline-note">hunts</span>}
            disabled={!parallelEnabled}
          />
          <ConfigInputRow
            label="Max Per Direction"
            help="Maximum simultaneous CALL or PUT hunts."
            type="number"
            value={getSeNum('max_hunts_per_direction', 2)}
            onChange={next => updateSeDraft('max_hunts_per_direction', Number(next))}
            suffix={<span className="config-inline-note">per side</span>}
            disabled={!parallelEnabled}
          />
          <ConfigInputRow
            label="Max Per Strategy"
            help="Prevent the same strategy from hunting twice at once."
            type="number"
            value={getSeNum('max_hunts_per_strategy', 1)}
            onChange={next => updateSeDraft('max_hunts_per_strategy', Number(next))}
            suffix={<span className="config-inline-note">per strategy</span>}
            disabled={!parallelEnabled}
          />
          <ConfigInputRow
            label="Max Live Positions"
            help="Capital exposure cap — hunts abort once this many orders are filled."
            type="number"
            value={getSeNum('max_live_positions', 1)}
            onChange={next => updateSeDraft('max_live_positions', Number(next))}
            suffix={<span className="config-inline-note">live positions</span>}
          />
          <div className="config-help-box" style={{ margin: '8px 0 10px' }}>
            Multiple strategies can hunt simultaneously, but only one broker order should stay live. First fill wins and the rest abort.
          </div>

          <div style={{ borderTop: '1px solid #1e293b', marginTop: 12, paddingTop: 12 }}>
            <div style={{ fontSize: 10, fontWeight: 700, color: '#a78bfa', textTransform: 'uppercase', letterSpacing: '0.05em', marginBottom: 8 }}>
              🧪 Rapid Test Budget (separate from real strategies)
            </div>
            <ConfigInputRow
              label="Rapid Test Max Positions"
              help="Positions reserved for rapid test — does not consume real strategy slots."
              type="number"
              value={getSeNum('rapid_test_max_positions' /* rapid_scalper */, 1)}
              onChange={next => updateSeDraft('rapid_test_max_positions' /* rapid_scalper */, Number(next))}
              suffix={<span className="config-inline-note">positions</span>}
            />
            <ConfigInputRow
              label="Rapid Test Max Hunts"
              help="Concurrent hunts reserved for rapid test — does not consume real strategy slots."
              type="number"
              value={getSeNum('rapid_test_max_hunts', 1)}
              onChange={next => updateSeDraft('rapid_test_max_hunts', Number(next))}
              suffix={<span className="config-inline-note">hunts</span>}
            />
            <ConfigInputRow
              label="Rapid Test Cooldown"
              help="Wait time between rapid test trades (seconds)."
              type="number"
              value={getSeNum('rapid_test_cooldown_seconds', 120)}
              onChange={next => updateSeDraft('rapid_test_cooldown_seconds', Number(next))}
              suffix={<span className="config-inline-note">seconds</span>}
            />
          </div>
          {isSeDirty && (
            <button className="config-save-btn" onClick={saveHuntCapacity} disabled={seSaveMutation.isPending}>
              {seSaveMutation.isPending ? 'Saving…' : 'Save Hunt Capacity'}
            </button>
          )}
        </div>
      </div>

      <div className="config-hunter-shared-panel">
        <div className="config-hunter-shared-header">
          <div>
            <div className="config-hunter-shared-title">🎯 Shared HunterLoop Controls</div>
            <div className="config-hunter-shared-copy">These settings apply to all strategies using HunterLoop (configured per-strategy in Strategy Lanes)</div>
          </div>
        </div>
        <div className="config-hunter-shared-grid">
          <div>
            <div className="config-hunter-group-title">Common Guards</div>
            <div className="config-hunter-guard-list">
              {HUNTERLOOP_GUARDS.configurable.map(guard => {
                const checked = getValue(guard.id) !== false
                return (
                  <label key={guard.id} className={`config-hunter-guard ${checked ? 'enabled' : 'disabled'}`}>
                    <input type="checkbox" checked={checked} onChange={e => updateDraft(guard.id, e.target.checked)} />
                    <div>
                      <div className="config-hunter-guard-name" style={{ color: checked ? guard.color : '#64748b' }}>{guard.name}</div>
                      <div className="config-hunter-guard-copy">{guard.desc}</div>
                    </div>
                  </label>
                )
              })}
            </div>
          </div>
          <div>
            <div className="config-hunter-group-title danger">⚠️ System Safety Guards</div>
            <div className="config-hunter-guard-list">
              {HUNTERLOOP_GUARDS.system.map(guard => {
                const checked = getValue(guard.field) !== false
                return (
                  <label key={guard.id} className={`config-hunter-guard ${checked ? 'enabled' : 'disabled'}`}>
                    <input type="checkbox" checked={checked} onChange={e => updateDraft(guard.field, e.target.checked)} />
                    <div>
                      <div className="config-hunter-guard-name" style={{ color: checked ? guard.color : '#64748b' }}>{guard.name}</div>
                      <div className="config-hunter-guard-copy">{guard.desc}</div>
                      {!checked && <div className="config-hunter-warning">⚠️ {guard.warning}</div>}
                    </div>
                  </label>
                )
              })}
            </div>
          </div>
          <div>
            <div className="config-hunter-group-title">Gates</div>
            <div className="config-hunter-guard-list" style={{ marginBottom: 16 }}>
              {HUNTERLOOP_GATES.map(gate => {
                const checked = getValue(gate.id) !== false
                return (
                  <label key={gate.id} className={`config-hunter-guard ${checked ? 'enabled' : 'disabled'}`}>
                    <input type="checkbox" checked={checked} onChange={e => updateDraft(gate.id, e.target.checked)} />
                    <div>
                      <div className="config-hunter-guard-name" style={{ color: checked ? gate.color : '#64748b' }}>{gate.name}</div>
                      <div className="config-hunter-guard-copy">{gate.desc}</div>
                    </div>
                  </label>
                )
              })}
            </div>
            <div className="config-hunter-rapid-box">
              <div className="config-hunter-rapid-title">🧪 Rapid Test Mode</div>
              <div className="config-hunter-rapid-copy">
                When a strategy uses <strong style={{ color: '#f59e0b' }}>Rapid Test</strong> mode:
                <ul>
                  <li>Paper trading only</li>
                  <li>Bypasses quality gates</li>
                  <li>Fast-pass for testing</li>
                </ul>
              </div>
            </div>
          </div>
        </div>
      </div>

      {/* ── ENTRY CONFIRMATION MASTER SWITCH ── */}
      <div style={{ marginBottom: 16 }}>
        <div style={{ background:'linear-gradient(135deg,#1a1510 0%,#0f172a 100%)', border:`1px solid ${masterEnabled?'#c9a84c66':'#334155'}`, borderRadius:10, padding:'14px 18px', marginBottom:12, display:'flex', alignItems:'center', justifyContent:'space-between' }}>
          <div>
            <div style={{ fontSize:13, fontWeight:700, color:masterEnabled?'#c9a84c':'#64748b' }}>
              🎯 HunterLoop {masterEnabled ? 'Active' : 'Disabled'}
            </div>
            <div style={{ fontSize:11, color:'#64748b', marginTop:3 }}>
              {masterEnabled
                ? 'Watches the 2m chart and waits for the best entry before firing'
                : 'OFF — strategies fire immediately after signal, no 2m chart check'}
            </div>
          </div>
          <label className="toggle"><input type="checkbox" checked={masterEnabled} onChange={e=>updateDraft('hunterloop_enabled',e.target.checked)}/><span className="slider"/></label>
        </div>

        <div style={masterEnabled?undefined:{opacity:0.4,pointerEvents:'none'}}>
          {/* Veera HL Rules Library — shared pool, engine-agnostic */}
          <div style={{ background:'#0f172a', border:'1px solid #334155', borderRadius:10, padding:'14px 18px', marginBottom:12 }}>
            <div style={{ display:'flex', alignItems:'center', justifyContent:'space-between', marginBottom:6 }}>
              <div style={{ fontSize:12, fontWeight:700, color:'#e2e8f0' }}>📋 Veera HL Rules Library</div>
              <span style={{ fontSize:10, color:'#475569' }}>{VEERA_HL_RULE_LIBRARY.length} rules available</span>
            </div>
            <div style={{ fontSize:11, color:'#64748b', marginBottom:14, lineHeight:1.5 }}>
              Shared pool of 2m chart rules. Any engine can attach one or more of these — configure per strategy or lane from the engine card.
            </div>
            <div style={{ display:'grid', gridTemplateColumns:'1fr 1fr', gap:12 }}>
              {(['2m Chart', 'Market Context'] as const).map(group => (
                <div key={group}>
                  <div style={{ fontSize:10, fontWeight:700, color:'#64748b', textTransform:'uppercase', letterSpacing:0.8, marginBottom:6 }}>{group}</div>
                  <div style={{ display:'flex', flexDirection:'column', gap:3 }}>
                    {VEERA_HL_RULE_LIBRARY.filter(r => r.group === group).map(rule => (
                      <div key={rule.id} style={{ display:'flex', alignItems:'center', gap:8, padding:'5px 8px', background:'#0a0f1a', borderRadius:5, border:'1px solid #1e293b' }}>
                        <span style={{ width:6, height:6, borderRadius:'50%', background:'#22c55e', flexShrink:0 }} />
                        <div style={{ flex:1, minWidth:0 }}>
                          <div style={{ fontSize:11, color:'#cbd5e1', fontWeight:500 }}>{rule.label}</div>
                          <div style={{ fontSize:9, color:'#475569', marginTop:1 }}>{rule.desc}</div>
                        </div>
                      </div>
                    ))}
                  </div>
                </div>
              ))}
            </div>
          </div>

          {/* Advanced Tuning — always visible */}
          <div style={{ background:'#0a0f1a', border:'1px solid #1e293b', borderRadius:10, overflow:'hidden' }}>
            <div style={{ padding:'12px 18px', borderBottom:'1px solid #1e293b', display:'flex', alignItems:'center', gap:8 }}>
              <span>⚙️</span>
              <span style={{ fontSize:11, fontWeight:700, color:'#94a3b8', textTransform:'uppercase', letterSpacing:'0.05em' }}>Advanced Tuning</span>
            </div>
            <div style={{ padding:'14px 18px' }}>
              <div style={{ marginBottom:14 }}>
                <div style={{ fontSize:10, color:'#64748b', fontWeight:700, textTransform:'uppercase', marginBottom:8 }}>⏱ Hunt Timing</div>
                <HunterNumberRow label="Entry Window" help="Max time HunterLoop waits for entry after signal fires" value={getNum('entry_window_seconds',1200)} onChange={next=>updateDraft('entry_window_seconds',next)} unit={`sec (${Math.round(getNum('entry_window_seconds',1200)/60)} min)`}/>
                <HunterNumberRow label="Duplicate Cooldown" help="Wait between same-direction entries" value={getNum('duplicate_cooldown_seconds',360)} onChange={next=>updateDraft('duplicate_cooldown_seconds',next)} unit={`sec (${Math.round(getNum('duplicate_cooldown_seconds',360)/60)} min)`}/>
                <HunterNumberRow label="Poll Interval" help="How often the 2m chart conditions are re-evaluated" value={getNum('poll_interval_seconds',2)} onChange={next=>updateDraft('poll_interval_seconds',next)} unit="seconds" step={0.5}/>
              </div>
              <div style={{ marginBottom:14, borderTop:'1px solid #1e293b', paddingTop:14 }}>
                <div style={{ fontSize:10, color:'#64748b', fontWeight:700, textTransform:'uppercase', marginBottom:8 }}>🎯 Score Thresholds</div>
                <HunterToggleRow label="Score Thresholds Enabled" help="Use min score gates for ARM/FIRE" checked={getBool('score_thresholds_enabled',true)} onChange={next=>updateDraft('score_thresholds_enabled',next)}/>
                <HunterNumberRow label="FIRE Score" help="Min score to execute entry" value={getNum('min_fire_score',70)} onChange={next=>updateDraft('min_fire_score',next)} unit="pts" disabled={!getBool('score_thresholds_enabled',true)}/>
                <HunterNumberRow label="ARM Score" help="Min score to start watching" value={getNum('min_arm_score',55)} onChange={next=>updateDraft('min_arm_score',next)} unit="pts" disabled={!getBool('score_thresholds_enabled',true)}/>
              </div>
              <div style={{ borderTop:'1px solid #1e293b', paddingTop:14 }}>
                <div style={{ fontSize:10, color:'#64748b', fontWeight:700, textTransform:'uppercase', marginBottom:8 }}>📋 Logging</div>
                <HunterToggleRow label="Log State Transitions" help="Log WAIT→ARM→FIRE changes" checked={getBool('log_state_transitions',true)} onChange={next=>updateDraft('log_state_transitions',next)}/>
                <HunterToggleRow label="Log Score Breakdown" help="Log component scores" checked={getBool('log_score_breakdown',true)} onChange={next=>updateDraft('log_score_breakdown',next)}/>
              </div>
            </div>
          </div>
        </div>
      </div>

      {/* ── HIDDEN: legacy MASTER TOGGLE shell kept for structure ── */}
      <HunterSectionCard
        title="⚡ MASTER TOGGLE"
        color="#c9a84c"
        enabled={masterEnabled}
        onToggle={next => updateDraft('hunterloop_enabled', next)}
        style={{ gridColumn: '1 / -1', borderColor: '#c9a84c', background: 'linear-gradient(135deg,#1a1510 0%,#0f172a 100%)', display:'none' }}
      >
        <div style={{ fontSize: 11, color: '#94a3b8', padding: '8px 0' }}>
          When OFF, HunterLoop is completely bypassed — orders go through immediately without optimization
        </div>

        {/* Lane Pattern Bypass Toggle */}
        <div style={{
          background: '#0f172a',
          border: '1px solid #334155',
          borderRadius: 8,
          padding: '10px 14px',
          marginBottom: 12,
        }}>
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 4 }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
              <span style={{ fontSize: 14 }}>🔓</span>
              <span style={{ fontSize: 11, color: '#e2e8f0', fontWeight: 600 }}>Engine Passthrough</span>
            </div>
            <label className="toggle">
              <input type="checkbox" checked={getBool('lane_pattern_bypass', true)} onChange={e => updateDraft('lane_pattern_bypass', e.target.checked)} />
              <span className="slider" />
            </label>
          </div>
          <div style={{ fontSize: 10, color: '#64748b', lineHeight: 1.5 }}>
            {getBool('lane_pattern_bypass', true)
              ? <>ON — Veera &amp; Lane strategies skip the hidden pattern gate. The engine (Veera HL, Context+Trigger, etc.) is the sole entry decision maker. <span style={{ color: '#22c55e' }}>Recommended.</span></>
              : <>OFF — Old behavior restored. Veera &amp; Lane strategies must pass the lane_quality_entry pattern (EMA slope + distance + rejection candle) before the engine evaluates. <span style={{ color: '#fbbf24' }}>This adds an extra entry gate.</span></>
            }
          </div>
        </div>

        <HunterSelectRow
          label="Confirmation Mode"
          help="How sections are evaluated for entry"
          value={confirmationMode}
          onChange={next => updateDraft('confirmation_mode', next)}
          options={[
            { value: 'context_plus_trigger', label: 'Context + Trigger ⭐' },
            { value: 'veera_hl', label: 'Veera HL 🎯' },
            { value: 'ema_pullback', label: 'EMA Pullback 📉' },
            { value: 'ema_retest', label: 'EMA Retest 🔄' },
            { value: 'bypass', label: 'Bypass ⚡' },
          ]}
        />
        <HunterNumberRow
          label="Min Sections Required"
          help="Entry when this many sections pass (wait if fewer)"
          value={getNum('min_sections_required', 2)}
          onChange={next => updateDraft('min_sections_required', next)}
          unit="sections"
          min={1}
          max={7}
          disabled={confirmationMode !== '2_of_n'}
        />
        {confirmationMode === 'veera_hl' && (
          <div className="config-hunter-veera-box">
            <div className="config-hunter-veera-title">🎯 VEERA HL CONDITIONS <span>— Entry requires N conditions to pass</span></div>
            <HunterSelectRow
              label="Min Conditions Required"
              help="How many conditions must pass for entry"
              value={String(getNum('veera_hl_min_conditions', 2))}
              onChange={next => updateDraft('veera_hl_min_conditions', Number(next))}
              options={Array.from({ length: 9 }, (_, index) => ({ value: String(index + 1), label: String(index + 1) }))}
              unit="of 9 conditions"
            />
            <HunterToggleRow
              label="① RSI Filter"
              help="CALL: RSI ≥ min | PUT: RSI ≤ max"
              checked={getBool('veera_hl_rsi_enabled', true)}
              onChange={next => updateDraft('veera_hl_rsi_enabled', next)}
              color="#22c55e"
            />
            <div className="config-hunter-inline-fields">
              <div><span>CALL min:</span><input className="strat-input" type="number" value={getNum('veera_hl_rsi_call_min', 52)} onChange={e => updateDraft('veera_hl_rsi_call_min', Number(e.target.value))} /></div>
              <div><span>PUT max:</span><input className="strat-input" type="number" value={getNum('veera_hl_rsi_put_max', 48)} onChange={e => updateDraft('veera_hl_rsi_put_max', Number(e.target.value))} /></div>
            </div>
            <div className="config-hunter-subgroup">
              <div className="strat-label" style={{ color: '#3b82f6', marginBottom: 8 }}>
                ② EMA Slope
                <span className="strat-sublabel">Slope aligned with direction (at least one must pass)</span>
              </div>
              <div className="config-hunter-dual-toggle">
                <label><span>5 MIN Chart</span><label className="toggle"><input type="checkbox" checked={getBool('veera_hl_ema_slope_5m_enabled', true)} onChange={e => updateDraft('veera_hl_ema_slope_5m_enabled', e.target.checked)} /><span className="slider" /></label></label>
                <label><span>10 MIN Chart</span><label className="toggle"><input type="checkbox" checked={getBool('veera_hl_ema_slope_10m_enabled', true)} onChange={e => updateDraft('veera_hl_ema_slope_10m_enabled', e.target.checked)} /><span className="slider" /></label></label>
              </div>
              <HunterNumberRow
                label="Min Threshold"
                help="Slope must be ≥ this for CALL, ≤ -this for PUT"
                value={getNum('veera_hl_ema_slope_threshold', 0.01)}
                onChange={next => updateDraft('veera_hl_ema_slope_threshold', next)}
                unit=""
                step={0.01}
              />
            </div>
            <HunterToggleRow label="③ 10m MACD Slope" help="MACD histogram slope aligned" checked={getBool('veera_hl_macd_slope_enabled', true)} onChange={next => updateDraft('veera_hl_macd_slope_enabled', next)} color="#8b5cf6" />
            <HunterToggleRow label="④ 10m SMI" help="Faster line (%K) vs Slower line (%D)" checked={getBool('veera_hl_smi_slope_enabled', true)} onChange={next => updateDraft('veera_hl_smi_slope_enabled', next)} color="#ec4899" />
            <HunterToggleRow label="⑤ 2m Price vs 21 EMA" help="CALL: price under EMA | PUT: price above EMA" checked={getBool('veera_hl_price_vs_ema21_enabled', true)} onChange={next => updateDraft('veera_hl_price_vs_ema21_enabled', next)} color="#14b8a6" />
            <HunterToggleRow label="⑥ 2m SMI Crossover" help="CALL: K crosses above D | PUT: K crosses below D" checked={getBool('veera_hl_smi_cross_2m_enabled', true)} onChange={next => updateDraft('veera_hl_smi_cross_2m_enabled', next)} color="#a855f7" />
            <HunterToggleRow label="⑦ 10m Price × 12 EMA" help="CALL: price crosses below EMA | PUT: price crosses above EMA" checked={getBool('veera_hl_price_cross_ema12_1m_enabled', true)} onChange={next => updateDraft('veera_hl_price_cross_ema12_1m_enabled', next)} color="#f97316" />
            <HunterToggleRow label="⑧ 10m SMI Crossover" help="CALL: K crosses above D | PUT: K crosses below D" checked={getBool('veera_hl_smi_cross_10m_enabled', true)} onChange={next => updateDraft('veera_hl_smi_cross_10m_enabled', next)} color="#06b6d4" />
            <HunterToggleRow label="⑨ Candle Touch EMA21" help="CALL: candle LOW touches EMA | PUT: candle HIGH touches EMA (like EMA Pullback mode)" checked={getBool('veera_hl_candle_touch_ema21_enabled', false)} onChange={next => updateDraft('veera_hl_candle_touch_ema21_enabled', next)} color="#10b981" />
            {getBool('veera_hl_candle_touch_ema21_enabled', false) && (
              <div className="config-hunter-inline-fields" style={{ marginLeft: 24 }}>
                <HunterNumberRow label="Tolerance (ATR)" help="How close to EMA counts as touch (0 = strict)" value={getNum('veera_hl_candle_touch_tolerance_atr', 0.0)} onChange={next => updateDraft('veera_hl_candle_touch_tolerance_atr', next)} unit="ATR" step={0.05} min={0} max={1.0} />
                <HunterToggleRow label="Cross Required" help="Must cross EMA, not just touch" checked={getBool('veera_hl_candle_touch_cross_required', false)} onChange={next => updateDraft('veera_hl_candle_touch_cross_required', next)} color="#10b981" />
              </div>
            )}
            <div style={{ borderTop: '1px solid #1e293b', marginTop: 8, paddingTop: 8 }}>
              <div style={{ fontSize: 10, color: '#64748b', marginBottom: 6 }}>HARD BLOCK (not counted in N-of-M)</div>
              <HunterToggleRow label="🚫 Slope CheckBlock" help="Block entry when 21 EMA slope opposes direction (e.g., block PUT if EMA rising)" checked={getBool('veera_hl_slope_checkblock_enabled', false)} onChange={next => updateDraft('veera_hl_slope_checkblock_enabled', next)} color="#f59e0b" />
              {getBool('veera_hl_slope_checkblock_enabled', false) && (
                <HunterNumberRow label="Min Slope %" help="Slope threshold to trigger block (lower = looser)" value={getNum('veera_hl_slope_checkblock_min_pct', 0.001)} onChange={next => updateDraft('veera_hl_slope_checkblock_min_pct', next)} unit="%" step={0.001} min={0.0001} max={0.1} />
              )}
              <HunterToggleRow label="🚫 Overextension Block" help="Block entry when price is too far from EMA21 (anti-chase)" checked={getBool('veera_hl_overextension_enabled', false)} onChange={next => updateDraft('veera_hl_overextension_enabled', next)} color="#ef4444" />
              {getBool('veera_hl_overextension_enabled', false) && (
                <HunterNumberRow label="Max Distance" help="Block if price > this % from EMA21" value={getNum('veera_hl_overextension_max_pct', 0.8)} onChange={next => updateDraft('veera_hl_overextension_max_pct', next)} unit="%" step={0.1} min={0.1} max={3.0} />
              )}
            </div>
          </div>
        )}
        <div className="config-hunter-mode-summary">
          <strong style={{ color: '#22c55e' }}>Context + Trigger ⭐:</strong> 1 context (S2/S3/S4) + 1 trigger (S5/S6/S7) required — RECOMMENDED<br />
          <strong style={{ color: '#f59e0b' }}>Veera HL 🎯:</strong> N of 9 conditions must pass<br />
          <strong style={{ color: '#3b82f6' }}>EMA Retest 🔄:</strong> Price must depart from 21 EMA then return — confirms real retest pattern
        </div>
      </HunterSectionCard>

      <LegacySaveArea isDirty={isDirty} onSave={save} disabled={saveMutation.isPending} pending={saveMutation.isPending} />
      </>)}
    </div>
  )
}




/**
 * IBLoadingOrOffline
 * Shows a timeout-aware loading state for the IB Connection section.
 * After 8s of loading, transitions to an offline hint with a restart button.
 */
function IBLoadingOrOffline({ label, isError, errorMessage }: { label: string; isError: boolean; errorMessage?: string }) {
  const [timedOut, setTimedOut] = useState(false)
  useEffect(() => {
    if (isError) return
    const t = setTimeout(() => setTimedOut(true), 8000)
    return () => clearTimeout(t)
  }, [isError])

  const isOffline = isError || timedOut

  if (!isOffline) {
    return (
      <div className="scanner-loading" style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
        <span style={{ animation: 'spin 1s linear infinite', display: 'inline-block' }}>⟳</span>
        Loading {label}...
      </div>
    )
  }

  return (
    <div style={{
      margin: '20px 0', padding: '20px 24px',
      background: 'rgba(239,68,68,0.06)',
      border: '1px solid rgba(239,68,68,0.2)',
      borderRadius: 10,
      display: 'flex', flexDirection: 'column', alignItems: 'center',
      gap: 12, textAlign: 'center',
    }}>
      <div style={{ fontSize: 28 }}>🔌</div>
      <div>
        <div style={{ fontSize: 13, fontWeight: 700, color: '#f87171', marginBottom: 4 }}>
          {isError ? 'Failed to load config' : 'Backend not responding'}
        </div>
        <div style={{ fontSize: 11, color: '#94a3b8', lineHeight: 1.6 }}>
          {errorMessage
            ? errorMessage
            : 'The server is taking too long. This usually happens when IBKR TWS logs out and the reconnect loop blocks the backend.'}
        </div>
      </div>
      <div style={{ display: 'flex', gap: 10, alignItems: 'center', flexWrap: 'wrap', justifyContent: 'center' }}>
        <button
          onClick={() => window.location.reload()}
          style={{
            padding: '7px 18px', borderRadius: 7,
            background: 'rgba(59,130,246,0.1)', border: '1px solid rgba(59,130,246,0.3)',
            color: '#60a5fa', fontSize: 12, fontWeight: 600, cursor: 'pointer',
          }}
        >
          ↺ Reload Page
        </button>
        <span style={{ fontSize: 10, color: '#475569' }}>
          or run: <code style={{ background: '#0b1120', padding: '2px 6px', borderRadius: 4, color: '#94a3b8', fontSize: 10 }}>
            ./scripts/start_intellect.sh restart
          </code>
        </span>
      </div>
    </div>
  )
}

function IBConnectionSection({ env, onConfigChanged, showToast, onEnvSelect, registerSave }: ConfigSectionProps & { onEnvSelect?: (env: string) => void }) {
  const editor = useDomainDraftEditor({
    domain: 'ib',
    env,
    onConfigChanged,
    showToast,
    registerSave,
    successMessage: (drafts) => {
      const keys = Object.keys(drafts)
      if (keys.includes('dry_run')) return Boolean(drafts['dry_run']) ? 'Dry run mode enabled' : 'Live trading mode enabled'
      if (keys.includes('port')) return `IB port set to ${drafts['port']}`
      if (keys.length === 1) return 'IB connection updated'
      return `IB connection: ${keys.length} settings saved`
    },
  })
  const { data: runtimeState } = useRuntimeState()

  // Auto-set correct defaults when switching to live editing
  // Must be above early returns to satisfy Rules of Hooks
  const prevEnvRef = useRef(env)
  useEffect(() => {
    if (env === 'live' && prevEnvRef.current !== env && !editor.isLoading) {
      const serverPort = getByPath(editor.values, `${env}.port`)
      const serverDryRun = getByPath(editor.values, `${env}.dry_run`)
      const portPath = `${env}.port`
      const dryRunPath = `${env}.dry_run`
      const needsPortFix = serverPort === 7497 || serverPort === undefined
      const needsDryRunFix = serverDryRun === false || serverDryRun === 0 || serverDryRun === undefined
      if (needsPortFix || needsDryRunFix) {
        if (needsPortFix) editor.updateDraft(portPath, 7496)
        if (needsDryRunFix) editor.updateDraft(dryRunPath, true)
        showToast('ok', 'Auto-configured live defaults: port 7496, dry run on')
      }
    }
    prevEnvRef.current = env
  }, [env, editor.isLoading])

  if (editor.isLoading) return (
    <IBLoadingOrOffline label="IB Connection settings" isError={false} />
  )
  if (editor.error) return (
    <IBLoadingOrOffline label="IB Connection settings" isError errorMessage={(editor.error as Error).message} />
  )

  const getBool = (path: string, fallback = false) => asBoolean(editor.getValue(path, fallback), fallback)
  const getNum = (path: string, fallback = 0) => asNumber(editor.getValue(path, fallback), fallback)
  const getText = (path: string, fallback = '') => asString(editor.getValue(path, fallback), fallback)
  const portPath = `${env}.port`
  const dryRunPath = `${env}.dry_run`
  const currentPort = getNum(portPath, env === 'paper' ? 7497 : 7496)
  const currentDryRun = getBool(dryRunPath, env === 'paper')

  // Connection status from runtime state's system_summary
  const systemSummary = runtimeState?.data?.system_summary || {}
  const runtimeLinkStatus = systemSummary.runtime_link_status || 'unknown'
  const ibConnected = runtimeLinkStatus === 'connected'

  // Port presets with descriptions
  const portPresets = env === 'paper'
    ? [
        { label: 'TWS', port: 7497, desc: 'Trader Workstation' },
        { label: 'Gateway', port: 4002, desc: 'IB Gateway (headless)' },
      ]
    : [
        { label: 'TWS', port: 7496, desc: 'Trader Workstation' },
        { label: 'Gateway', port: 4001, desc: 'IB Gateway (headless)' },
      ]

  return (
    <div className="config-section-stack">
      {/* Connection Status Banner */}
      <div className="ib-status-banner" style={{
        display: 'flex',
        alignItems: 'center',
        gap: 12,
        padding: '12px 16px',
        background: ibConnected ? 'linear-gradient(135deg, #052e16 0%, #0f172a 100%)' : 'linear-gradient(135deg, #450a0a 0%, #0f172a 100%)',
        border: `1px solid ${ibConnected ? '#22c55e44' : '#ef444444'}`,
        borderRadius: 8,
        marginBottom: 4,
      }}>
        <div style={{
          width: 10,
          height: 10,
          borderRadius: '50%',
          background: ibConnected ? '#22c55e' : '#ef4444',
          boxShadow: `0 0 8px ${ibConnected ? '#22c55e' : '#ef4444'}`,
          animation: ibConnected ? 'none' : 'pulse 2s infinite',
        }} />
        <div style={{ flex: 1 }}>
          <div style={{ fontSize: 12, fontWeight: 600, color: ibConnected ? '#22c55e' : '#ef4444' }}>
            {ibConnected ? '● Connected to IBKR' : '○ Not Connected'}
          </div>
          <div style={{ fontSize: 10, color: '#64748b', marginTop: 2 }}>
            {ibConnected
              ? `Runtime is connected via ${getText('host', '127.0.0.1')}:${currentPort}`
              : 'Start the runtime to establish connection'}
          </div>
        </div>
        <div style={{
          padding: '4px 10px',
          borderRadius: 4,
          background: env === 'paper' ? '#22c55e22' : '#c9a84c22',
          border: `1px solid ${env === 'paper' ? '#22c55e44' : '#c9a84c44'}`,
          fontSize: 10,
          fontWeight: 700,
          color: env === 'paper' ? '#22c55e' : '#c9a84c',
          textTransform: 'uppercase',
          letterSpacing: '0.5px',
        }}>
          {env} Mode
        </div>
      </div>

      {/* Environment Selector */}
      <div style={{ marginBottom: 4 }}>
        <div style={{ 
          fontSize: 10, 
          color: '#64748b', 
          marginBottom: 8,
          display: 'flex',
          alignItems: 'center',
          gap: 6,
        }}>
          <span>🎯</span>
          <span>Select environment to edit. Switching loads that environment's saved config.</span>
        </div>
        <div className="ib-env-selector" style={{
          display: 'grid',
          gridTemplateColumns: '1fr 1fr',
          gap: 12,
        }}>
          {(['paper', 'live'] as const).map(mode => {
            const isActive = env === mode
            const isPaper = mode === 'paper'
            const tone = isPaper ? '#22c55e' : '#c9a84c'
            const icon = isPaper ? '📝' : '💰'
            
            return (
              <button
                key={mode}
                type="button"
                onClick={() => onEnvSelect?.(mode)}
                style={{
                  display: 'flex',
                  flexDirection: 'column',
                  alignItems: 'flex-start',
                  padding: 16,
                  background: isActive ? `${tone}11` : '#0d1525',
                  border: `2px solid ${isActive ? tone : '#1e293b'}`,
                  borderRadius: 10,
                  cursor: 'pointer',
                  transition: 'all 0.15s ease',
                  position: 'relative',
                  overflow: 'hidden',
                }}
              >
                {/* Selection indicator */}
                <div style={{
                  position: 'absolute',
                  top: 12,
                  right: 12,
                  width: 20,
                  height: 20,
                  borderRadius: '50%',
                  border: `2px solid ${isActive ? tone : '#334155'}`,
                  background: isActive ? tone : 'transparent',
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'center',
                  fontSize: 10,
                  color: isActive ? '#0f172a' : 'transparent',
                  fontWeight: 700,
                }}>
                  ✓
                </div>
                
                <div style={{ fontSize: 20, marginBottom: 8 }}>{icon}</div>
                <div style={{
                  fontSize: 14,
                  fontWeight: 700,
                  color: isActive ? tone : '#e2e8f0',
                  textTransform: 'uppercase',
                  letterSpacing: '0.5px',
                }}>
                  {mode}
                </div>
                <div style={{
                  fontSize: 11,
                  color: '#94a3b8',
                  marginTop: 4,
                  lineHeight: 1.4,
                  textAlign: 'left',
                }}>
                  {isPaper
                    ? 'Simulated trading for testing strategies safely'
                    : 'Real money trading with your production account'}
                </div>
                {isActive && (
                  <div style={{
                    marginTop: 10,
                    fontSize: 10,
                    color: tone,
                    fontWeight: 600,
                    display: 'flex',
                    alignItems: 'center',
                    gap: 4,
                  }}>
                    <span>●</span> Currently editing
                  </div>
                )}
              </button>
            )
          })}
        </div>
      </div>

      {/* Shared Connection Settings */}
      <ConfigPanelCard
        title="🔌 Connection Settings"
        subtitle="These settings are shared across both Paper and Live environments"
        accent="blue"
      >
        <div className="config-domain-row">
          <div className="config-domain-copy">
            <div className="config-domain-title">Host Address</div>
            <div className="config-domain-help">IP address of TWS or IB Gateway. Use 127.0.0.1 for local connections.</div>
          </div>
          <div className="config-inline-control">
            <input
              type="text"
              className="config-domain-input mono"
              value={getText('host', '127.0.0.1')}
              onChange={e => editor.updateDraft('host', e.target.value)}
              style={{ width: 140 }}
              placeholder="127.0.0.1"
            />
            <button
              type="button"
              className="config-mini-btn"
              onClick={() => editor.updateDraft('host', '127.0.0.1')}
              style={{ marginLeft: 8 }}
            >
              localhost
            </button>
          </div>
        </div>

        <div className="config-domain-row">
          <div className="config-domain-copy">
            <div className="config-domain-title">Client ID</div>
            <div className="config-domain-help">Unique identifier for this connection. Use different IDs if running multiple apps.</div>
          </div>
          <div className="config-inline-control">
            <input
              type="number"
              className="config-domain-input"
              value={getNum('client_id', 1)}
              onChange={e => editor.updateDraft('client_id', Number(e.target.value))}
              min={1}
              max={999}
              style={{ width: 80 }}
            />
            <span className="config-inline-suffix" style={{ color: '#64748b', fontSize: 10 }}>Range: 1-999</span>
          </div>
        </div>

        <div className="config-domain-row">
          <div className="config-domain-copy">
            <div className="config-domain-title">Connection Timeout</div>
            <div className="config-domain-help">How long to wait for IBKR connection before treating it as unavailable.</div>
          </div>
          <div className="config-inline-control">
            <input
              type="number"
              className="config-domain-input"
              value={getNum('timeout', 15)}
              onChange={e => editor.updateDraft('timeout', Number(e.target.value))}
              min={5}
              max={120}
              style={{ width: 80 }}
            />
            <span className="config-inline-suffix" style={{ color: '#64748b', fontSize: 10 }}>seconds</span>
          </div>
        </div>
      </ConfigPanelCard>

      {/* Environment-Specific Settings */}
      <ConfigPanelCard
        title={env === 'paper' ? '📝 Paper Trading Settings' : '💰 Live Trading Settings'}
        subtitle={env === 'paper'
          ? 'Configure your paper trading connection for safe testing'
          : 'Configure your live trading connection — changes affect real money'}
        accent={env === 'paper' ? 'green' : 'amber'}
      >
        {/* Port Selection */}
        <div className="config-domain-row" style={{ alignItems: 'flex-start' }}>
          <div className="config-domain-copy">
            <div className="config-domain-title">Connection Port</div>
            <div className="config-domain-help">Select your broker application type or enter a custom port.</div>
          </div>
          <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
            <div style={{ display: 'flex', gap: 8 }}>
              {portPresets.map(preset => {
                const isSelected = currentPort === preset.port
                return (
                  <button
                    key={preset.port}
                    type="button"
                    onClick={() => editor.updateDraft(portPath, preset.port)}
                    style={{
                      display: 'flex',
                      flexDirection: 'column',
                      alignItems: 'center',
                      padding: '10px 16px',
                      background: isSelected ? (env === 'paper' ? '#22c55e11' : '#c9a84c11') : '#0d1525',
                      border: `1px solid ${isSelected ? (env === 'paper' ? '#22c55e' : '#c9a84c') : '#1e293b'}`,
                      borderRadius: 6,
                      cursor: 'pointer',
                      minWidth: 100,
                      transition: 'all 0.15s ease',
                    }}
                  >
                    <div style={{
                      fontSize: 12,
                      fontWeight: 600,
                      color: isSelected ? (env === 'paper' ? '#22c55e' : '#c9a84c') : '#e2e8f0',
                    }}>
                      {preset.label}
                    </div>
                    <div style={{
                      fontSize: 16,
                      fontWeight: 700,
                      color: isSelected ? (env === 'paper' ? '#22c55e' : '#c9a84c') : '#94a3b8',
                      marginTop: 2,
                    }}>
                      {preset.port}
                    </div>
                    <div style={{ fontSize: 9, color: '#64748b', marginTop: 2 }}>
                      {preset.desc}
                    </div>
                  </button>
                )
              })}
            </div>
            <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
              <span style={{ fontSize: 10, color: '#64748b' }}>Custom:</span>
              <input
                type="number"
                className="config-domain-input"
                value={currentPort}
                onChange={e => editor.updateDraft(portPath, Number(e.target.value))}
                style={{ width: 80 }}
                min={1}
                max={65535}
              />
            </div>
          </div>
        </div>

        {/* Dry Run Toggle */}
        <div className="config-domain-row">
          <div className="config-domain-copy">
            <div className="config-domain-title">Dry Run Mode</div>
            <div className="config-domain-help">
              {env === 'paper'
                ? 'Simulate orders locally without sending to paper account.'
                : 'Block real order submission while keeping live config loaded.'}
            </div>
          </div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 12 }}>
            <label className="toggle">
              <input
                type="checkbox"
                checked={currentDryRun}
                onChange={e => editor.updateDraft(dryRunPath, e.target.checked)}
              />
              <span className="slider" />
            </label>
            <span style={{
              fontSize: 10,
              padding: '3px 8px',
              borderRadius: 4,
              background: currentDryRun ? '#eab30822' : (env === 'paper' ? '#22c55e22' : '#c9a84c22'),
              color: currentDryRun ? '#eab308' : (env === 'paper' ? '#22c55e' : '#c9a84c'),
              fontWeight: 500,
            }}>
              {currentDryRun ? '⚠️ Orders simulated locally' : (env === 'paper' ? '✓ Orders sent to paper' : '✓ Live orders enabled')}
            </span>
          </div>
        </div>

        {/* Environment-specific warning/info box */}
        <div style={{
          marginTop: 12,
          padding: 12,
          borderRadius: 6,
          background: env === 'paper' ? '#22c55e08' : '#eab30808',
          border: `1px solid ${env === 'paper' ? '#22c55e22' : '#eab30822'}`,
        }}>
          <div style={{
            display: 'flex',
            alignItems: 'flex-start',
            gap: 10,
          }}>
            <span style={{ fontSize: 14 }}>{env === 'paper' ? '💡' : '⚠️'}</span>
            <div style={{ fontSize: 11, color: env === 'paper' ? '#94a3b8' : '#eab308', lineHeight: 1.5 }}>
              {env === 'paper'
                ? 'Paper mode is ideal for validating order routing, pricing logic, and restart behavior before promoting settings to live.'
                : 'Live mode uses your real brokerage account. Verify host, port, and dry-run settings carefully before saving changes.'}
            </div>
          </div>
        </div>
      </ConfigPanelCard>

      {/* Quick Reference Guide */}
      <ConfigPanelCard
        title="📖 Connection Reference"
        subtitle="Standard IBKR port assignments"
        accent="slate"
      >
        <div style={{
          display: 'grid',
          gridTemplateColumns: 'repeat(2, 1fr)',
          gap: 12,
        }}>
          <div style={{
            padding: 12,
            background: '#0d1525',
            borderRadius: 6,
            border: '1px solid #1e293b',
          }}>
            <div style={{ fontSize: 11, fontWeight: 600, color: '#e2e8f0', marginBottom: 8 }}>
              🖥️ Trader Workstation (TWS)
            </div>
            <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: 10, color: '#94a3b8', marginBottom: 4 }}>
              <span>Paper Trading</span>
              <span style={{ fontFamily: 'monospace', color: '#22c55e' }}>7497</span>
            </div>
            <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: 10, color: '#94a3b8' }}>
              <span>Live Trading</span>
              <span style={{ fontFamily: 'monospace', color: '#c9a84c' }}>7496</span>
            </div>
          </div>
          <div style={{
            padding: 12,
            background: '#0d1525',
            borderRadius: 6,
            border: '1px solid #1e293b',
          }}>
            <div style={{ fontSize: 11, fontWeight: 600, color: '#e2e8f0', marginBottom: 8 }}>
              ⚡ IB Gateway (Headless)
            </div>
            <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: 10, color: '#94a3b8', marginBottom: 4 }}>
              <span>Paper Trading</span>
              <span style={{ fontFamily: 'monospace', color: '#22c55e' }}>4002</span>
            </div>
            <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: 10, color: '#94a3b8' }}>
              <span>Live Trading</span>
              <span style={{ fontFamily: 'monospace', color: '#c9a84c' }}>4001</span>
            </div>
          </div>
        </div>
        <div style={{
          marginTop: 12,
          padding: 10,
          background: '#1e293b22',
          borderRadius: 4,
          fontSize: 10,
          color: '#64748b',
          lineHeight: 1.5,
        }}>
          <strong style={{ color: '#94a3b8' }}>Tip:</strong> IB Gateway is recommended for automated trading — it's lightweight, headless, and more stable for long-running sessions.
        </div>
      </ConfigPanelCard>

      {/* Save Area */}
      <LegacySaveArea
        isDirty={editor.isDirty}
        onSave={editor.save}
        disabled={editor.saveMutation.isPending}
        pending={editor.saveMutation.isPending}
        saveLabel="Save IB Settings"
      />
    </div>
  )
}

function OrderConfigSection({ env, onConfigChanged, showToast, registerSave }: ConfigSectionProps) {
  const editor = useDomainDraftEditor({
    domain: 'order',
    env,
    onConfigChanged,
    showToast,
    registerSave,
    successMessage: (drafts) => {
      const keys = Object.keys(drafts)
      if (keys.includes('entry_price_mode')) return `Entry price mode set to ${drafts['entry_price_mode']}`
      if (keys.includes('liquidity_filter_enabled')) return Boolean(drafts['liquidity_filter_enabled']) ? 'Liquidity filter enabled' : 'Liquidity filter disabled'
      if (keys.includes('price_sanity_enabled')) return Boolean(drafts['price_sanity_enabled']) ? 'Price sanity check enabled' : 'Price sanity check disabled'
      if (keys.includes('delta_sanity_enabled')) return Boolean(drafts['delta_sanity_enabled']) ? 'Delta sanity check enabled' : 'Delta sanity check disabled'
      if (keys.length === 1) return 'Order settings updated'
      return `Orders: ${keys.length} settings saved`
    },
  })

  if (editor.isLoading) return <div className="scanner-loading">Loading order...</div>
  if (editor.error) return <div className="scanner-loading">Unable to load order: {(editor.error as Error).message}</div>

  const getBool = (path: string, fallback = false) => asBoolean(editor.getValue(path, fallback), fallback)
  const getNum = (path: string, fallback = 0) => asNumber(editor.getValue(path, fallback), fallback)
  const priceMode = asString(editor.getValue('entry_price_mode', 'mid'), 'mid')
  const quantity = getNum('default_quantity', 1)
  const timeoutSeconds = getNum('order_timeout_seconds', 600)
  const partialFillGrace = getNum('partial_fill_grace_seconds', 180)
  const maxSpread = getNum('max_spread', 0.3)
  const liquidityEnabled = getBool('liquidity_filter_enabled')
  const priceSanityEnabled = getBool('price_sanity_enabled', true)
  const maxMidDeviation = getNum('price_sanity_max_mid_deviation', 0.10)
  const deltaSanityEnabled = getBool('delta_sanity_enabled', true)
  const maxDeltaDeviation = getNum('delta_sanity_max_deviation', 0.15)
  const buyDiscountEnabled = getBool('buy_discount_enabled')
  const buyDiscountPct = getNum('buy_discount_pct', 5)
  const crossedRepriceEnabled = getBool('crossed_auto_reprice_enabled')
  const crossedRepriceSeconds = getNum('crossed_reprice_after_seconds', 5)

  return (
    <div className="config-section-stack">
      <ConfigPanelCard title="Order Sizing" subtitle="Used when the Wealth sizer is not driving contracts" accent="gold">
        <ConfigRangeRow
          label="Default Quantity"
          help="Contracts per trade for manual and fallback sizing"
          min={1}
          max={20}
          value={quantity}
          onChange={next => editor.updateDraft('default_quantity', next)}
          display={`${quantity} contract${quantity === 1 ? '' : 's'}`}
        />
      </ConfigPanelCard>

      <ConfigPanelCard title="Entry Pricing" subtitle="Where limit orders anchor against the option spread" accent="gold">
        <div className="config-choice-grid three-up">
          {[
            { value: 'bid', label: 'BID', copy: 'Cheapest entry, but may not fill.', meta: '💵 Cheapest', color: '#22c55e' },
            { value: 'mid', label: 'MID', copy: 'Balanced fill probability and price.', meta: '⚖️ Recommended', color: '#c9a84c' },
            { value: 'ask', label: 'ASK', copy: 'Most aggressive price for quickest fills.', meta: '🔥 Most expensive', color: '#ef4444' },
          ].map(option => {
            const active = priceMode === option.value
            return (
              <button
                key={option.value}
                type="button"
                className={`config-choice-card ${active ? 'active' : ''}`}
                style={active ? { borderColor: option.color, background: `${option.color}11` } : undefined}
                onClick={() => editor.updateDraft('entry_price_mode', option.value)}
              >
                <div className="config-choice-title" style={active ? { color: option.color } : undefined}>{option.label}</div>
                <div className="config-choice-copy">{option.copy}</div>
                <div className="config-choice-meta" style={active ? { color: option.color } : undefined}>{option.meta}</div>
              </button>
            )
          })}
        </div>
        <div className="config-help-box">
          Example spread: <strong>$9.80 bid</strong> / <strong>$10.20 ask</strong> / <strong>$10.00 mid</strong>. This is the exact legacy decision model, just rendered as React cards.
        </div>
      </ConfigPanelCard>


      <ConfigPanelCard title="Apply Discount" subtitle="Reduce buy order limit price by a percentage — only applies to BUY orders" accent="green">
        <ConfigToggleRow
          label="Enable Buy Discount"
          help="When enabled, the buy order limit price is reduced by the selected percentage. Sell orders are never affected."
          checked={buyDiscountEnabled}
          onChange={next => editor.updateDraft('buy_discount_enabled', next)}
        />
        <div style={!buyDiscountEnabled ? { opacity: 0.35, pointerEvents: 'none' as const, transition: 'opacity 0.2s' } : { transition: 'opacity 0.2s' }}>
          {/* Quick-pick presets */}
          <div className="config-domain-row">
            <div className="config-domain-copy">
              <div className="config-domain-title">Quick Select</div>
              <div className="config-domain-help">Pick a common discount or type a custom value below.</div>
            </div>
            <div className="config-domain-control" style={{ display: 'flex', flexWrap: 'wrap', gap: 5 }}>
              {[5, 10, 15, 20, 25, 30, 40, 50, 60].map(pct => {
                const active = buyDiscountPct === pct
                return (
                  <button
                    key={pct}
                    type="button"
                    style={{
                      padding: '5px 11px',
                      borderRadius: 6,
                      border: active ? '1.5px solid #22c55e' : '1px solid #334155',
                      background: active ? '#22c55e18' : '#0f172a',
                      color: active ? '#22c55e' : '#94a3b8',
                      fontSize: '0.82rem',
                      fontWeight: active ? 700 : 500,
                      cursor: 'pointer',
                      transition: 'all 0.12s ease',
                    }}
                    onClick={() => editor.updateDraft('buy_discount_pct', pct)}
                  >
                    {pct}%
                  </button>
                )
              })}
            </div>
          </div>
          {/* Custom input */}
          <div className="config-domain-row">
            <div className="config-domain-copy">
              <div className="config-domain-title">Custom Discount %</div>
              <div className="config-domain-help">Enter any value from 1 to 60. Use this for precise control.</div>
            </div>
            <div className="config-inline-control">
              <input
                type="number"
                className="config-domain-input"
                style={{ width: 80, textAlign: 'center' }}
                min={1}
                max={60}
                step={1}
                value={buyDiscountPct}
                onChange={e => {
                  const v = Number(e.target.value)
                  if (v >= 1 && v <= 60) editor.updateDraft('buy_discount_pct', v)
                }}
              />
              <div className="config-inline-suffix">%</div>
            </div>
          </div>
          {/* Live price preview */}
          <div style={{
            margin: '8px 0 4px',
            padding: '12px 16px',
            borderRadius: 8,
            background: '#0c1322',
            border: '1px solid #1e293b',
          }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 12, flexWrap: 'wrap' }}>
              <div style={{ flex: 1, minWidth: 180 }}>
                <div style={{ fontSize: '0.75rem', color: '#64748b', marginBottom: 4 }}>Price Preview ({priceMode.toUpperCase()} = $1.00)</div>
                <div style={{ display: 'flex', alignItems: 'baseline', gap: 8 }}>
                  <span style={{ fontSize: '1.3rem', fontWeight: 700, color: '#22c55e', fontFamily: 'monospace' }}>
                    ${(1 * (1 - buyDiscountPct / 100)).toFixed(2)}
                  </span>
                  <span style={{ fontSize: '0.8rem', color: '#475569', textDecoration: 'line-through' }}>$1.00</span>
                  <span style={{
                    fontSize: '0.72rem',
                    padding: '2px 7px',
                    borderRadius: 4,
                    fontWeight: 600,
                    background: buyDiscountPct <= 15 ? '#22c55e18' : buyDiscountPct <= 30 ? '#f59e0b18' : '#ef444418',
                    color: buyDiscountPct <= 15 ? '#22c55e' : buyDiscountPct <= 30 ? '#f59e0b' : '#ef4444',
                  }}>
                    {'\u2212'}{buyDiscountPct}%
                  </span>
                </div>
              </div>
              <div style={{ textAlign: 'right', minWidth: 120 }}>
                <div style={{ fontSize: '0.72rem', color: '#64748b', marginBottom: 2 }}>Fill Probability</div>
                <div style={{
                  fontSize: '0.85rem',
                  fontWeight: 600,
                  color: buyDiscountPct <= 10 ? '#22c55e' : buyDiscountPct <= 20 ? '#86efac' : buyDiscountPct <= 35 ? '#f59e0b' : buyDiscountPct <= 50 ? '#f97316' : '#ef4444',
                }}>
                  {buyDiscountPct <= 10 ? '\u25cf High' : buyDiscountPct <= 20 ? '\u25cf Good' : buyDiscountPct <= 35 ? '\u25cf Moderate' : buyDiscountPct <= 50 ? '\u25cf Low' : '\u25cf Very Low'}
                </div>
              </div>
            </div>
          </div>
        </div>
      </ConfigPanelCard>
      <ConfigPanelCard title="Order Timeout" subtitle="How long the engine waits before canceling an unfilled order" accent="blue">
        <ConfigRangeRow
          label="Fill Timeout"
          help="Regular hours usually use 10-15 minutes; extended hours may need longer."
          min={60}
          max={3600}
          step={60}
          value={timeoutSeconds}
          onChange={next => editor.updateDraft('order_timeout_seconds', next)}
          display={`${Math.round(timeoutSeconds / 60)} minute${Math.round(timeoutSeconds / 60) === 1 ? '' : 's'}`}
        />
        <ConfigRangeRow
          label="Partial Fill Grace"
          help="After a partial fill, how long to wait for remaining contracts before cancelling the rest."
          min={30}
          max={600}
          step={30}
          value={partialFillGrace}
          onChange={next => editor.updateDraft('partial_fill_grace_seconds', next)}
          display={`${Math.round(partialFillGrace / 60)} minute${Math.round(partialFillGrace / 60) === 1 ? '' : 's'}`}
        />
      </ConfigPanelCard>

      <ConfigPanelCard title="Liquidity Filter" subtitle="Protect against thin contracts and bad fills" accent="green">
        <ConfigToggleRow
          label="Enable Liquidity Filter"
          help="Reject entries when the option spread is too wide."
          checked={liquidityEnabled}
          onChange={next => editor.updateDraft('liquidity_filter_enabled', next)}
        />
        <ConfigRangeRow
          label="Max Spread"
          help="Maximum allowed bid/ask spread before the order is rejected."
          min={0.1}
          max={1}
          step={0.05}
          value={maxSpread}
          onChange={next => editor.updateDraft('max_spread', Number(next.toFixed(2)))}
          display={formatCurrency(maxSpread)}
          disabled={!liquidityEnabled}
        />
        <div className="config-help-box">ES and SPX options are usually liquid enough that this can stay OFF, but it is useful protection when spreads widen.</div>
      </ConfigPanelCard>

      <ConfigPanelCard title="Price Sanity Check" subtitle="Reject orders when entry price deviates too far from mid" accent="amber">
        <ConfigToggleRow
          label="Enable Price Sanity Check"
          help="Block orders where the calculated entry price is suspiciously far from the current mid — catches stale quotes."
          checked={priceSanityEnabled}
          onChange={next => editor.updateDraft('price_sanity_enabled', next)}
        />
        <ConfigRangeRow
          label="Max Mid Deviation"
          help="Maximum allowed deviation between entry price and mid price before the order is rejected."
          min={0.05}
          max={0.50}
          step={0.05}
          value={maxMidDeviation}
          onChange={next => editor.updateDraft('price_sanity_max_mid_deviation', Number(next.toFixed(2)))}
          display={`${(maxMidDeviation * 100).toFixed(0)}%`}
          disabled={!priceSanityEnabled}
        />
        <div className="config-help-box">During fast moves or extended hours, quotes can go stale. This catches entries that would be far from the real market. Increase the % if you see false rejections.</div>
      </ConfigPanelCard>

      <ConfigPanelCard title="Delta Sanity Check" subtitle="Reject orders when live delta drifts too far from the target" accent="blue">
        <ConfigToggleRow
          label="Enable Delta Sanity Check"
          help="Block orders where the live option delta has drifted significantly from the intended target — catches stale greeks at strike selection."
          checked={deltaSanityEnabled}
          onChange={next => editor.updateDraft('delta_sanity_enabled', next)}
        />
        <ConfigRangeRow
          label="Max Delta Deviation"
          help="Maximum allowed difference between live delta and target delta before the order is rejected."
          min={0.05}
          max={0.30}
          step={0.01}
          value={maxDeltaDeviation}
          onChange={next => editor.updateDraft('delta_sanity_max_deviation', Number(next.toFixed(2)))}
          display={`Δ ${maxDeltaDeviation.toFixed(2)}`}
          disabled={!deltaSanityEnabled}
        />
        <div className="config-help-box">If the system picks a strike at Δ0.20 but by order time the live delta is Δ0.47, this blocks the trade. Default tolerance is 0.15 (e.g., target 0.20 allows up to 0.35).</div>
      </ConfigPanelCard>

      <ConfigPanelCard title="Crossed Order Auto-Reprice" subtitle="Auto-reprice orders that are marketable but stuck unfilled" accent="amber">
        <ConfigToggleRow
          label="Enable Auto-Reprice"
          help="When a limit order is crossed (SELL ≤ bid or BUY ≥ ask) but not filling, automatically cancel and replace with a more aggressive price."
          checked={crossedRepriceEnabled}
          onChange={next => editor.updateDraft('crossed_auto_reprice_enabled', next)}
        />
        <ConfigRangeRow
          label="Reprice After"
          help="How many seconds a crossed order must persist before auto-repricing. Lower = faster reaction, higher = more patience."
          min={2}
          max={30}
          step={1}
          value={crossedRepriceSeconds}
          onChange={next => editor.updateDraft('crossed_reprice_after_seconds', next)}
          display={`${crossedRepriceSeconds} second${crossedRepriceSeconds === 1 ? '' : 's'}`}
          disabled={!crossedRepriceEnabled}
        />
        <div className="config-help-box">On 0DTE SPXW, locked markets (bid = ask) can cause orders to sit crossed for 5-10s+ due to CBOE queue priority. This reprices 1 tick more aggressive to jump the queue. Fires once per order, sends a Telegram alert.</div>
      </ConfigPanelCard>

      <ConfigPanelCard title="PDT Safe Mode" subtitle="Pattern Day Trader protection for accounts under $25,000" accent="red">
        <ConfigToggleRow
          label="Enable PDT Safe Mode"
          help="Wait for full BUY fill before placing any SELL order. Counts as 1 day trade instead of multiple. Adds a few seconds of exposure during fill period."
          checked={getBool('pdt_safe_mode')}
          onChange={next => editor.updateDraft('pdt_safe_mode', next)}
        />
        <div className="config-help-box">
          <strong>For accounts under $25k only.</strong> FINRA's PDT rule limits you to 3 day trades in 5 business days. Without this, partial fills create multiple day trades (e.g., 20 partials = 20 day trades). With PDT safe mode ON, the system holds all partial fills and places one SELL when the BUY is fully filled — counting as exactly 1 day trade. The sell fires instantly on the last fill with zero delay. Accounts over $25k should leave this OFF for maximum execution speed.
        </div>
      </ConfigPanelCard>

      <ConfigPanelCard title="Auto Dry-Run After Live Trade" subtitle="Automatic safety mode after live trade completion" accent="amber">
        <ConfigToggleRow
          label="Enable Auto Dry-Run"
          help="Automatically set system to dry-run mode after a live trade completes. Prevents unintended consecutive live trades."
          checked={getBool('auto_dryrun_after_live_trade')}
          onChange={next => editor.updateDraft('auto_dryrun_after_live_trade', next)}
        />
        <div className="config-help-box">
          <strong>Independent safety toggle.</strong> When enabled, the system automatically switches to dry-run mode after any live trade completes successfully. This prevents accidental consecutive live trades and gives you explicit control over each live trading session. You must manually disable dry-run to place the next live trade. This does NOT modify the existing dry-run toggle behavior — it's an additional safety layer.
        </div>
      </ConfigPanelCard>

      <LegacySaveArea isDirty={editor.isDirty} onSave={editor.save} disabled={editor.saveMutation.isPending} pending={editor.saveMutation.isPending} />
    </div>
  )
}

function OptionsConfigSection({ env, onConfigChanged, showToast, registerSave }: ConfigSectionProps) {
  // ── Registry-driven instrument list for Trade Preference cards ──────────
  const { tradeable: registryTradeableInstruments } = useInstruments()

  // ── Greek loading status after instrument switch ──────────────────────
  const [greekStatus, setGreekStatus] = useState<{
    loading: boolean
    ready: boolean
    instrument: string
    tickerCount: number
  } | null>(null)
  const greekPollRef = useRef<number | null>(null)

  const clearGreekPoll = () => {
    if (greekPollRef.current !== null) {
      clearInterval(greekPollRef.current)
      greekPollRef.current = null
    }
  }

  const startGreekPoll = (expectedInstrument: string) => {
    clearGreekPoll()
    setGreekStatus({ loading: true, ready: false, instrument: expectedInstrument, tickerCount: 0 })
    let attempts = 0
    const maxAttempts = 30  // 30s timeout
    greekPollRef.current = window.setInterval(async () => {
      attempts++
      try {
        const result = await getGreeksStatus()
        const d = result?.data
        if (d?.available && d?.ready && d?.trade_preference === expectedInstrument) {
          setGreekStatus({ loading: false, ready: true, instrument: expectedInstrument, tickerCount: d.ticker_count ?? 0 })
          clearGreekPoll()
        } else if (d?.available && d?.ticker_count) {
          // In progress — show ticker count
          setGreekStatus(prev => prev ? { ...prev, tickerCount: d.ticker_count ?? 0 } : null)
        }
      } catch {
        // ignore — polling
      }
      if (attempts >= maxAttempts) {
        setGreekStatus(prev => prev ? { ...prev, loading: false } : null)
        clearGreekPoll()
      }
    }, 1000)
  }

  useEffect(() => () => clearGreekPoll(), [])

  const editor = useDomainDraftEditor({
    domain: 'options',
    env,
    onConfigChanged,
    showToast,
    registerSave,
    successMessage: (drafts) => {
      const keys = Object.keys(drafts)
      if (keys.includes('trade_preference')) return `Trade preference set to ${drafts['trade_preference']}`
      if (keys.length === 1) return 'Options settings updated'
      return `Options: ${keys.length} settings saved`
    },
  })

  // Wrap editor.save to trigger greek polling when trade_preference changes
  const handleSave = async () => {
    const hadTradePreference = 'trade_preference' in editor.drafts
    const savedInstrument = hadTradePreference ? String(editor.drafts['trade_preference']) : null
    await editor.save()
    if (hadTradePreference && savedInstrument) {
      startGreekPoll(savedInstrument.toUpperCase())
    }
  }

  if (editor.isLoading) return <div className="scanner-loading">Loading options...</div>
  if (editor.error) return <div className="scanner-loading">Unable to load options: {(editor.error as Error).message}</div>

  const getBool = (path: string, fallback = false) => asBoolean(editor.getValue(path, fallback), fallback)
  const getNum = (path: string, fallback = 0) => asNumber(editor.getValue(path, fallback), fallback)
  const getText = (path: string, fallback = '') => asString(editor.getValue(path, fallback), fallback)
  const tradePreference = getText('trade_preference', 'ES').toUpperCase()
  const subscribeSides = Array.isArray(editor.getValue('chain_subscribe_sides', ['C', 'P']))
    ? (editor.getValue('chain_subscribe_sides', ['C', 'P']) as unknown[]).map(side => String(side).toUpperCase())
    : ['C', 'P']
  const refreshTimes = Array.isArray(editor.getValue('chain_refresh_times', ['09:32', '18:02', '18:32']))
    ? (editor.getValue('chain_refresh_times', ['09:32', '18:02', '18:32']) as unknown[]).map(time => String(time))
    : ['09:32', '18:02', '18:32']
  const expiryDates = Array.isArray(editor.getValue('es_quarterly_expiry_dates', []))
    ? (editor.getValue('es_quarterly_expiry_dates', []) as unknown[]).map(date => String(date))
    : []
  const gammaEnabled = getBool('gamma_filter_enabled')
  const gammaMin = getNum('gamma_filter_min', 0.003)
  const gammaMax = getNum('gamma_filter_max', 0.02)
  const gammaScaleMax = 0.03

  const updateRefreshTimes = (next: string[]) => {
    editor.updateDraft('chain_refresh_times', next.filter(Boolean))
  }

  const toggleSide = (side: 'C' | 'P') => {
    const next = subscribeSides.includes(side)
      ? subscribeSides.filter(item => item !== side)
      : [...subscribeSides, side]
    editor.updateDraft('chain_subscribe_sides', next.sort())
  }

  return (
    <div className="config-section-stack">
      <ConfigPanelCard title="Trade Preference" subtitle="Primary instrument family for options execution" accent="gold">
        <div className="config-choice-grid three-up">
          {(registryTradeableInstruments.length > 0
            ? registryTradeableInstruments.map(inst => ({
                value: inst.symbol,
                label: `${inst.symbol} ${inst.name}`,
                copy: inst.description || `${inst.type} instrument`,
                meta: `${inst.type === 'futures' ? 'Futures' : inst.type === 'index' ? 'Index' : 'ETF'} · ${inst.market_hours === 'futures_24h' ? '24h' : inst.market_hours === 'eth' ? 'Extended hrs' : 'RTH only'} · $${inst.tick_size} tick`,
                color: inst.color,
              }))
            : [
                { value: 'ES',  label: 'ES Futures Options',    copy: 'S&P 500 E-mini futures',    meta: 'Futures · 24h · $0.05 tick',    color: '#22c55e' },
                { value: 'SPX', label: 'SPX Index Options',     copy: 'S&P 500 index options',     meta: 'Index · RTH only · $0.05 tick', color: '#c9a84c' },
                { value: 'NQ',  label: 'NQ Futures Options',    copy: 'Nasdaq 100 E-mini futures', meta: 'Futures · 24h · $0.05 tick',    color: '#3b82f6' },
                { value: 'SPY', label: 'SPY ETF Options',       copy: 'SPDR S&P 500 ETF',         meta: 'ETF · Extended hrs · $0.01 tick', color: '#8b5cf6' },
                { value: 'QQQ', label: 'QQQ Tech ETF Options',  copy: 'Invesco QQQ Trust ETF',    meta: 'ETF · Extended hrs · $0.01 tick', color: '#ec4899' },
                { value: 'IWM', label: 'IWM Russell 2000 ETF',  copy: 'iShares Russell 2000 ETF', meta: 'ETF · Extended hrs · $0.01 tick', color: '#f97316' },
                { value: 'TQQQ', label: 'TQQQ 3× Nasdaq ETF',  copy: 'ProShares UltraPro QQQ',   meta: 'ETF · Extended hrs · $0.01 tick', color: '#ef4444' },
                { value: 'GLD', label: 'GLD Gold ETF Options',  copy: 'SPDR Gold Shares',         meta: 'ETF · Extended hrs · $0.01 tick', color: '#eab308' },
              ]
          ).map(option => {
            const active = tradePreference === option.value
            return (
              <button
                key={option.value}
                type="button"
                className={`config-choice-card ${active ? 'active' : ''}`}
                style={active ? { borderColor: option.color, background: `${option.color}11` } : undefined}
                onClick={() => editor.updateDraft('trade_preference', option.value)}
              >
                <div className="config-choice-title" style={active ? { color: option.color } : undefined}>{option.value}</div>
                <div className="config-choice-copy">{option.label}</div>
                <div className="config-choice-meta">{option.meta}</div>
              </button>
            )
          })}
        </div>

        {/* Greek loading status — appears after instrument switch save */}
        {greekStatus && (
          <div style={{
            marginTop: 10, padding: '8px 12px', borderRadius: 6,
            background: greekStatus.ready ? '#052e16' : '#0f172a',
            border: `1px solid ${greekStatus.ready ? '#22c55e44' : '#334155'}`,
            display: 'flex', alignItems: 'center', gap: 8,
          }}>
            {greekStatus.loading ? (
              <>
                <span style={{ width: 6, height: 6, borderRadius: '50%', background: '#f59e0b', animation: 'pulse 1s infinite', flexShrink: 0 }} />
                <span style={{ fontSize: 11, color: '#f59e0b', fontWeight: 600 }}>
                  Loading {greekStatus.instrument} greeks…
                </span>
                {greekStatus.tickerCount > 0 && (
                  <span style={{ fontSize: 10, color: '#64748b', marginLeft: 'auto' }}>
                    {greekStatus.tickerCount} tickers subscribed
                  </span>
                )}
              </>
            ) : greekStatus.ready ? (
              <>
                <span style={{ width: 6, height: 6, borderRadius: '50%', background: '#22c55e', flexShrink: 0 }} />
                <span style={{ fontSize: 11, color: '#22c55e', fontWeight: 600 }}>
                  {greekStatus.instrument} ready — {greekStatus.tickerCount} greek tickers active
                </span>
                <button
                  onClick={() => setGreekStatus(null)}
                  style={{ marginLeft: 'auto', background: 'none', border: 'none', color: '#475569', cursor: 'pointer', fontSize: 12 }}
                >✕</button>
              </>
            ) : (
              <>
                <span style={{ width: 6, height: 6, borderRadius: '50%', background: '#ef4444', flexShrink: 0 }} />
                <span style={{ fontSize: 11, color: '#ef4444', fontWeight: 600 }}>
                  Greek load timed out — check logs
                </span>
                <button
                  onClick={() => setGreekStatus(null)}
                  style={{ marginLeft: 'auto', background: 'none', border: 'none', color: '#475569', cursor: 'pointer', fontSize: 12 }}
                >✕</button>
              </>
            )}
          </div>
        )}
      </ConfigPanelCard>

      <ConfigPanelCard title="Delta Targets" subtitle="Session-specific target delta for contract selection" accent="blue">
        <ConfigRangeRow label="Evening" help="Overnight & pre-open (6:00 PM – 9:30 AM ET)" min={0.05} max={0.8} step={0.01} value={getNum('delta_evening', 0.2)} onChange={next => editor.updateDraft('delta_evening', Number(next.toFixed(2)))} display={formatPercent(getNum('delta_evening', 0.2), 0)} />
        <ConfigRangeRow label="Morning" help="Opening session (9:30 AM – 11:00 AM ET)" min={0.05} max={0.8} step={0.01} value={getNum('delta_morning', 0.2)} onChange={next => editor.updateDraft('delta_morning', Number(next.toFixed(2)))} display={formatPercent(getNum('delta_morning', 0.2), 0)} />
        <ConfigRangeRow label="Midday" help="Mid-session (11:00 AM – 2:00 PM ET)" min={0.05} max={0.8} step={0.01} value={getNum('delta_midday', 0.35)} onChange={next => editor.updateDraft('delta_midday', Number(next.toFixed(2)))} display={formatPercent(getNum('delta_midday', 0.35), 0)} />
        <ConfigRangeRow label="Close" help="Late-session (2:00 PM – 4:00 PM ET)" min={0.05} max={0.8} step={0.01} value={getNum('delta_close', 0.5)} onChange={next => editor.updateDraft('delta_close', Number(next.toFixed(2)))} display={formatPercent(getNum('delta_close', 0.5), 0)} />
      </ConfigPanelCard>

      <ConfigPanelCard title="ES Contract Reference" subtitle="Auto-detected contract metadata mirrored from the backend" accent="slate">
        <div className="config-stat-grid">
          <div className="config-stat-card">
            <div className="config-stat-label">Front Month</div>
            <div className="config-stat-value">{getText('es_front_month_label', 'N/A')}</div>
          </div>
          <div className="config-stat-card">
            <div className="config-stat-label">Contract ID</div>
            <div className="config-stat-value">{getNum('es_front_month_conId', 0) || 'N/A'}</div>
          </div>
        </div>
        {expiryDates.length > 0 && (
          <div className="config-chip-list">
            {expiryDates.map(expiry => (
              <span key={expiry} className="config-chip">{expiry}</span>
            ))}
          </div>
        )}
      </ConfigPanelCard>

      <ConfigPanelCard title="Chain Settings" subtitle="How much of the 0DTE chain stays loaded and subscribed" accent="green">
        <ConfigRangeRow
          label="Basket Width"
          help="ATM strikes tracked per side by the live chain loader."
          min={4}
          max={20}
          step={1}
          value={getNum('basket_width', 10)}
          onChange={next => editor.updateDraft('basket_width', next)}
          display={`${getNum('basket_width', 10)} strikes / side`}
        />
        <ConfigToggleRow
          label="Preload At Open"
          help="Warm the chain before the regular session opens."
          checked={getBool('chain_preload_at_open', true)}
          onChange={next => editor.updateDraft('chain_preload_at_open', next)}
        />
        <div className="config-domain-row">
          <div className="config-domain-copy">
            <div className="config-domain-title">Subscribe Sides</div>
            <div className="config-domain-help">Which option sides stay subscribed in the live chain.</div>
          </div>
          <div className="config-side-toggle">
            {(['C', 'P'] as const).map(side => {
              const active = subscribeSides.includes(side)
              return (
                <button
                  key={side}
                  type="button"
                  className={`config-side-btn ${side === 'C' ? 'call' : 'put'} ${active ? 'active' : ''}`}
                  onClick={() => toggleSide(side)}
                >
                  {side}
                </button>
              )
            })}
          </div>
        </div>
        <ConfigInputRow
          label="Recenter Threshold"
          help="Underlying move in strikes before the basket is recentered."
          type="number"
          value={getNum('chain_recenter_threshold', 4)}
          onChange={next => editor.updateDraft('chain_recenter_threshold', Number(next))}
          suffix={<span className="config-inline-note">strikes</span>}
        />
      </ConfigPanelCard>

      <ConfigPanelCard title="Chain Refresh Schedule" subtitle="Scheduled refresh windows for the live options chain" accent="blue">
        <ConfigToggleRow
          label="Scheduled Refresh"
          help="Refresh the options chain at fixed intraday and evening times."
          checked={getBool('chain_refresh_enabled', true)}
          onChange={next => editor.updateDraft('chain_refresh_enabled', next)}
        />
        <div className="config-time-chip-list" style={!getBool('chain_refresh_enabled', true) ? { opacity: 0.45, pointerEvents: 'none' } : undefined}>
          {refreshTimes.map((time, index) => (
            <div key={`${time}-${index}`} className="config-time-chip">
              <input type="time" className="config-domain-input mono" value={time} onChange={e => updateRefreshTimes(refreshTimes.map((item, itemIndex) => (itemIndex === index ? e.target.value : item)))} />
              <span>refresh</span>
              <button type="button" className="config-mini-btn danger" onClick={() => updateRefreshTimes(refreshTimes.filter((_, itemIndex) => itemIndex !== index))}>Remove</button>
            </div>
          ))}
        </div>
        <div className="config-time-add-row">
          <button type="button" className="config-mini-btn" onClick={() => updateRefreshTimes([...refreshTimes, '09:32'])}>
            + Add Window
          </button>
          <span className="config-inline-note">Tolerance: {getNum('chain_refresh_tolerance', 30)}s</span>
        </div>
        <ConfigInputRow
          label="Refresh Tolerance"
          help="Seconds around the scheduled time that still count as on-time."
          type="number"
          value={getNum('chain_refresh_tolerance', 30)}
          onChange={next => editor.updateDraft('chain_refresh_tolerance', Number(next))}
          suffix={<span className="config-inline-note">seconds</span>}
          disabled={!getBool('chain_refresh_enabled', true)}
        />
      </ConfigPanelCard>

      <ConfigPanelCard title="Gamma Filter" subtitle="Optional gamma guardrail for contract selection" accent="amber">
        {/* Toggle + inline min/max in one row when enabled */}
        <div style={{ display: 'flex', alignItems: 'center', gap: 16, flexWrap: 'wrap' }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 10, flex: '0 0 auto' }}>
            <button
              type="button"
              role="switch"
              aria-checked={gammaEnabled}
              onClick={() => editor.updateDraft('gamma_filter_enabled', !gammaEnabled)}
              style={{
                width: 36, height: 20, borderRadius: 10, border: 'none', cursor: 'pointer', position: 'relative',
                background: gammaEnabled ? '#f59e0b' : '#334155', transition: 'background 0.2s',
              }}
            >
              <span style={{
                position: 'absolute', top: 2, left: gammaEnabled ? 18 : 2, width: 16, height: 16,
                borderRadius: '50%', background: '#fff', transition: 'left 0.2s',
              }} />
            </button>
            <span style={{ fontSize: 12, color: gammaEnabled ? '#f59e0b' : '#64748b', fontWeight: 600 }}>
              {gammaEnabled ? 'Enabled' : 'Disabled'}
            </span>
          </div>

          <div style={{ display: 'flex', alignItems: 'center', gap: 8, opacity: gammaEnabled ? 1 : 0.35, pointerEvents: gammaEnabled ? 'auto' : 'none', flex: 1, flexWrap: 'wrap' }}>
            {/* Visual mini-bar */}
            <div style={{ position: 'relative', height: 6, flex: '1 1 80px', minWidth: 80, background: '#1e293b', borderRadius: 3, overflow: 'hidden' }}>
              <div style={{
                position: 'absolute', top: 0, height: '100%', borderRadius: 3,
                left: `${Math.max(0, Math.min(100, (gammaMin / gammaScaleMax) * 100))}%`,
                right: `${Math.max(0, Math.min(100, 100 - (gammaMax / gammaScaleMax) * 100))}%`,
                background: 'linear-gradient(90deg, #f59e0b88, #f59e0b)',
              }} />
              <div style={{ position: 'absolute', top: -1, bottom: -1, width: 2, borderRadius: 1, background: '#f59e0b', left: `${Math.max(0, Math.min(100, (gammaMin / gammaScaleMax) * 100))}%` }} />
              <div style={{ position: 'absolute', top: -1, bottom: -1, width: 2, borderRadius: 1, background: '#f59e0b', left: `${Math.max(0, Math.min(100, (gammaMax / gammaScaleMax) * 100))}%` }} />
            </div>

            {/* Min input */}
            <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
              <span style={{ fontSize: 10, color: '#64748b', whiteSpace: 'nowrap' }}>Min</span>
              <input
                type="number" step="0.001" min="0" max="0.03"
                value={gammaMin}
                onChange={e => editor.updateDraft('gamma_filter_min', Number(e.target.value))}
                title="Reject options with gamma below this floor"
                style={{ width: 64, padding: '3px 6px', fontSize: 12, background: '#0f172a', border: '1px solid #334155', borderRadius: 4, color: '#e2e8f0', textAlign: 'center' }}
              />
            </div>

            {/* Max input */}
            <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
              <span style={{ fontSize: 10, color: '#64748b', whiteSpace: 'nowrap' }}>Max</span>
              <input
                type="number" step="0.001" min="0" max="0.03"
                value={gammaMax}
                onChange={e => editor.updateDraft('gamma_filter_max', Number(e.target.value))}
                title="Reject options with gamma above this ceiling"
                style={{ width: 64, padding: '3px 6px', fontSize: 12, background: '#0f172a', border: '1px solid #334155', borderRadius: 4, color: '#e2e8f0', textAlign: 'center' }}
              />
            </div>

            <span style={{ fontSize: 10, color: '#475569', whiteSpace: 'nowrap' }}>sweet spot ≈ 0.015</span>
          </div>
        </div>
      </ConfigPanelCard>

      <PerInstrumentStrikesPanel env={env} editor={editor} />

      <LegacySaveArea isDirty={editor.isDirty} onSave={handleSave} disabled={editor.saveMutation.isPending} pending={editor.saveMutation.isPending} />
    </div>
  )
}

function StrategyEngineSection({ env, onConfigChanged, showToast, registerSave }: ConfigSectionProps) {
  const editor = useDomainDraftEditor({
    domain: 'strategy_engine',
    env,
    onConfigChanged,
    showToast,
    registerSave,
    successMessage: (drafts) => {
      const keys = Object.keys(drafts)
      if (keys.includes('strategy_engine_enabled')) return Boolean(drafts['strategy_engine_enabled']) ? 'Strategy engine enabled' : 'Strategy engine disabled'
      if (keys.includes('market_filters_enabled')) return Boolean(drafts['market_filters_enabled']) ? 'Market filters enabled' : 'Market filters disabled'
      if (keys.includes('extended_hours_trading_enabled')) return Boolean(drafts['extended_hours_trading_enabled']) ? 'Extended hours trading enabled' : 'Extended hours trading disabled'
      if (keys.length === 1) return 'Strategy engine updated'
      return `Strategy engine: ${keys.length} settings saved`
    },
  })

  if (editor.isLoading) return <div className="scanner-loading">Loading strategy_engine...</div>
  if (editor.error) return <div className="scanner-loading">Unable to load strategy_engine: {(editor.error as Error).message}</div>

  const getBool = (path: string, fallback = false) => asBoolean(editor.getValue(path, fallback), fallback)
  const getNum = (path: string, fallback = 0) => asNumber(editor.getValue(path, fallback), fallback)
  const getText = (path: string, fallback = '') => asString(editor.getValue(path, fallback), fallback)
  const timeWindows = Array.isArray(editor.getValue('time_gate_allowed_windows', [{ start: '09:31', end: '15:50' }]))
    ? (editor.getValue('time_gate_allowed_windows', [{ start: '09:31', end: '15:50' }]) as Array<{ start?: string; end?: string }>)
    : [{ start: '09:31', end: '15:50' }]
  const masterEnabled = getBool('strategy_engine_enabled', true)
  const timeGateEnabled = getBool('time_gate_enabled', false)
  const lossAbs = Math.abs(getNum('circuit_breaker.max_daily_loss_usd', -200000))

  const updateWindows = (next: Array<{ start?: string; end?: string }>) => editor.updateDraft('time_gate_allowed_windows', next)

  return (
    <div className="config-section-stack">
      <ConfigPanelCard
        title="Strategy Engine Master"
        subtitle="When OFF, no scanning, hunting, or automated trading will run."
        accent="gold"
        className="config-panel-card-emphasis"
      >
        <ConfigToggleRow
          label="Strategy Engine Enabled"
          help="Master automation switch for the full strategy stack."
          checked={masterEnabled}
          onChange={next => editor.updateDraft('strategy_engine_enabled', next)}
        />
      </ConfigPanelCard>

      <div style={masterEnabled ? undefined : { opacity: 0.45, pointerEvents: 'none' }}>

        {/* Veera Rules Grace Period */}
        <ConfigPanelCard
          title="Veera Rules Grace Period"
          subtitle="Give strategies time to satisfy Veera rules before rejecting"
          accent="blue"
        >
          <ConfigToggleRow
            label="Enable Grace Period"
            help="When enabled, strategies with Veera Rules get a configurable window to satisfy conditions before rejecting."
            checked={getBool('veera_rules_grace_enabled', true)}
            onChange={next => editor.updateDraft('veera_rules_grace_enabled', next)}
          />
          <div style={!getBool('veera_rules_grace_enabled', true) ? { opacity: 0.4, pointerEvents: 'none' } : undefined}>
            <ConfigRangeRow
              label="Grace Window"
              help="How long to wait for Veera rules to pass before rejecting the strategy."
              min={10} max={300} step={10}
              value={getNum('veera_rules_grace_seconds', 120)}
              onChange={next => editor.updateDraft('veera_rules_grace_seconds', next)}
              display={`${getNum('veera_rules_grace_seconds', 120)}s`}
            />
            <ConfigRangeRow
              label="Recheck Interval"
              help="How often to re-evaluate Veera rules during the grace window."
              min={2} max={30} step={1}
              value={getNum('veera_rules_grace_recheck_seconds', 10)}
              onChange={next => editor.updateDraft('veera_rules_grace_recheck_seconds', next)}
              display={`${getNum('veera_rules_grace_recheck_seconds', 10)}s`}
            />
          </div>
        </ConfigPanelCard>

        <ConfigPanelCard title="Scan Timing" subtitle="Core cadence for signal scanning" accent="blue">
          <ConfigInputRow label="Signal Scan Rate" help="How often to scan for new strategy signals." type="number" value={getNum('scan_interval', 20)} onChange={next => editor.updateDraft('scan_interval', Number(next))} suffix={<span className="config-inline-note">seconds</span>} />
          <ConfigInputRow label="Trade Cooldown" help="Minimum gap between same-scanner trades (after a WIN)." type="number" value={getNum('trade_cooldown_minutes', 5)} onChange={next => editor.updateDraft('trade_cooldown_minutes', Number(next))} suffix={<span className="config-inline-note">minutes</span>} />
          <ConfigInputRow label="Loss Cooldown" help="Extended gap after a LOSS (same scanner)." type="number" value={getNum('loss_cooldown_minutes', 10)} onChange={next => editor.updateDraft('loss_cooldown_minutes', Number(next))} suffix={<span className="config-inline-note">minutes</span>} />
          <ConfigInputRow label="Strike Cooldown" help="After closing a trade on a specific strike, block re-entry on that same contract for this duration. Prevents same-strike hammering." type="number" value={getNum('strike_cooldown_minutes', 30)} onChange={next => editor.updateDraft('strike_cooldown_minutes', Number(next))} suffix={<span className="config-inline-note">minutes</span>} />
          <ConfigInputRow label="Max Contracts/Trade" help="Maximum contracts per single trade (0 = no limit, wealth model decides). Set to limit position size for liquidity." type="number" value={getNum('max_contracts_per_trade', 0)} onChange={next => editor.updateDraft('max_contracts_per_trade', Number(next))} suffix={<span className="config-inline-note">0 = unlimited</span>} />
          <ConfigInputRow label="Max Daily Trades" help="Maximum trades per day across all strategies. Circuit breaker halts after this count." type="number" value={getNum('cb_max_daily_trades', 20)} onChange={next => editor.updateDraft('cb_max_daily_trades', Number(next))} suffix={<span className="config-inline-note">trades/day</span>} />
        </ConfigPanelCard>

        <ConfigPanelCard title="Bulletproof Guards (Data-Driven)" subtitle="Operator-tunable loss-prevention guards based on real audit data" accent="amber">
          <ConfigInputRow label="Entry Cutoff Time (ET)" help="Block ALL new entries after this time (ET). Data shows 14:00+ has 57% WR vs 91% at 11:00. Format HH:MM. Empty = disabled." type="text" value={getText('entry_cutoff_time_et', '14:00')} onChange={next => editor.updateDraft('entry_cutoff_time_et', String(next))} suffix={<span className="config-inline-note">HH:MM ET</span>} />
          <ConfigInputRow label="Lane Consec Loss Pause Count" help="After this many consecutive losses on the lane, pause all entries. 0 = disabled." type="number" value={getNum('lane_consec_loss_pause_count', 4)} onChange={next => editor.updateDraft('lane_consec_loss_pause_count', Number(next))} suffix={<span className="config-inline-note">losses</span>} />
          <ConfigInputRow label="Lane Consec Loss Pause Duration" help="How long to pause the lane after consec loss trigger. 180 = 3hr (rest of trading day)." type="number" value={getNum('lane_consec_loss_pause_minutes', 180)} onChange={next => editor.updateDraft('lane_consec_loss_pause_minutes', Number(next))} suffix={<span className="config-inline-note">minutes</span>} />
        </ConfigPanelCard>



        <ConfigPanelCard title="Trading Hours" subtitle="When entries are allowed and when they stop" accent="amber">
          {/* ── Daily Window ── */}
          <ConfigToggleRow label="Time Gate" help="Restrict entries to the configured allowed windows." checked={timeGateEnabled} onChange={next => editor.updateDraft('time_gate_enabled', next)} />
          <div className="config-time-chip-list" style={!timeGateEnabled ? { opacity: 0.45, pointerEvents: 'none' } : undefined}>
            {timeWindows.map((window, index) => (
              <div key={`${window.start}-${window.end}-${index}`} className="config-time-chip">
                <input type="time" className="config-domain-input mono" value={window.start || '09:31'} onChange={e => updateWindows(timeWindows.map((item, itemIndex) => itemIndex === index ? { ...item, start: e.target.value } : item))} />
                <span>→</span>
                <input type="time" className="config-domain-input mono" value={window.end || '15:50'} onChange={e => updateWindows(timeWindows.map((item, itemIndex) => itemIndex === index ? { ...item, end: e.target.value } : item))} />
                <button type="button" className="config-mini-btn danger" onClick={() => updateWindows(timeWindows.filter((_, itemIndex) => itemIndex !== index))}>Remove</button>
              </div>
            ))}
          </div>
          <div className="config-time-add-row" style={!timeGateEnabled ? { opacity: 0.45, pointerEvents: 'none' } : undefined}>
            <button type="button" className="config-mini-btn" onClick={() => updateWindows([...timeWindows, { start: '09:31', end: '15:50' }])}>+ Add Window</button>
            <span className="config-inline-note">{formatWindowSummary(timeWindows)}</span>
          </div>

          {/* ── EOD Cutoff ── */}
          <div className="config-domain-row" style={{ marginTop: 8 }}>
            <div className="config-domain-label">
              <div className="config-domain-label-text">EOD Cutoff</div>
              <div className="config-domain-label-hint">Stop new entries at this time (until Scan Quiet End)</div>
            </div>
            <select className="config-domain-input" value={getText('eod_cutoff_time', '15:30')} onChange={e => editor.updateDraft('eod_cutoff_time', e.target.value)}>
              <option value="disabled">Disabled</option>
              <option value="15:00">3:00 PM</option>
              <option value="15:15">3:15 PM</option>
              <option value="15:30">3:30 PM</option>
              <option value="15:45">3:45 PM</option>
              <option value="15:50">3:50 PM</option>
              <option value="15:55">3:55 PM</option>
            </select>
          </div>

          {/* ── Scan Quiet Period ── */}
          <div className="config-domain-row" style={{ marginTop: 8 }}>
            <div className="config-domain-label">
              <div className="config-domain-label-text">Scan Quiet Start</div>
              <div className="config-domain-label-hint">Pause scanning entirely — no 0DTE contracts available</div>
            </div>
            <select className="config-domain-input" value={getText('scan_quiet_start', '16:00')} onChange={e => editor.updateDraft('scan_quiet_start', e.target.value)}>
              <option value="disabled">Disabled</option>
              <option value="15:30">3:30 PM</option>
              <option value="15:45">3:45 PM</option>
              <option value="16:00">4:00 PM</option>
              <option value="16:15">4:15 PM</option>
              <option value="16:30">4:30 PM</option>
            </select>
          </div>
          <div className="config-domain-row" style={{ marginTop: 8 }}>
            <div className="config-domain-label">
              <div className="config-domain-label-text">Scan Quiet End</div>
              <div className="config-domain-label-hint">Resume scanning — new 0DTE session starts</div>
            </div>
            <select className="config-domain-input" value={getText('scan_quiet_end', '18:00')} onChange={e => editor.updateDraft('scan_quiet_end', e.target.value)}>
              <option value="17:30">5:30 PM</option>
              <option value="17:45">5:45 PM</option>
              <option value="18:00">6:00 PM</option>
              <option value="18:15">6:15 PM</option>
              <option value="18:30">6:30 PM</option>
            </select>
          </div>

          {/* ── Overnight Session ── */}
          <div className="config-section-divider" style={{ margin: '16px 0 12px', borderTop: '1px solid #1e293b' }} />
          <div style={{ fontSize: 11, color: '#64748b', marginBottom: 10, textTransform: 'uppercase', letterSpacing: '0.05em' }}>Overnight Session</div>
          <ConfigToggleRow label="Extended Hours Trading" help="Allow strategy execution from 6PM through premarket." checked={getBool('extended_hours_trading_enabled', true)} onChange={next => editor.updateDraft('extended_hours_trading_enabled', next)} />
          <div style={!getBool('extended_hours_trading_enabled', true) ? { opacity: 0.45, pointerEvents: 'none' } : undefined}>
            <ConfigToggleRow label="ES Only Overnight" help="Restrict overnight trading to ES strategies only." checked={getBool('after_hours_es_only', true)} onChange={next => editor.updateDraft('after_hours_es_only', next)} />
            <div className="config-dual-input-row">
              <ConfigInputRow label="Session Start" help="Overnight session start time." type="time" value={getText('after_hours_start', '18:00')} onChange={next => editor.updateDraft('after_hours_start', next)} />
              <ConfigInputRow label="Session End" help="Overnight session end time." type="time" value={getText('after_hours_end', '09:44')} onChange={next => editor.updateDraft('after_hours_end', next)} />
            </div>
          </div>
        </ConfigPanelCard>

        <ConfigPanelCard title="Concurrency & Position Limits" subtitle="How many trades can run at once and how many live positions are allowed" accent="purple">
          <ConfigToggleRow
            label="Enable Parallel Entries"
            help="Allow multiple strategies to enter trades simultaneously."
            checked={getBool('enable_parallel_hunts', true)}
            onChange={next => editor.updateDraft('enable_parallel_hunts', next)}
          />
          <div style={!getBool('enable_parallel_hunts', true) ? { opacity: 0.45, pointerEvents: 'none' } : undefined}>
            <ConfigInputRow
              label="Max Concurrent Entries"
              help="Total simultaneous active entry attempts allowed across all strategies."
              type="number"
              value={getNum('max_concurrent_hunts', 1)}
              onChange={next => editor.updateDraft('max_concurrent_hunts', Number(next))}
              suffix={<span className="config-inline-note">entries</span>}
            />
            <ConfigInputRow
              label="Max Per Direction"
              help="Maximum simultaneous CALL or PUT entries. Prevents doubling up on the same side."
              type="number"
              value={getNum('max_hunts_per_direction', 1)}
              onChange={next => editor.updateDraft('max_hunts_per_direction', Number(next))}
              suffix={<span className="config-inline-note">per side</span>}
            />
            <ConfigInputRow
              label="Max Per Strategy"
              help="Prevent the same strategy from entering twice at the same time."
              type="number"
              value={getNum('max_hunts_per_strategy', 1)}
              onChange={next => editor.updateDraft('max_hunts_per_strategy', Number(next))}
              suffix={<span className="config-inline-note">per strategy</span>}
            />
          </div>
          <ConfigInputRow
            label="Max Live Positions"
            help="Capital exposure cap — block new entries once this many orders are filled and open."
            type="number"
            value={getNum('max_live_positions', 1)}
            onChange={next => editor.updateDraft('max_live_positions', Number(next))}
            suffix={<span className="config-inline-note">live positions</span>}
          />
          <div className="config-help-box" style={{ margin: '8px 0 10px' }}>
            Multiple strategies can enter simultaneously, but only one live position should be open at a time. First fill wins; others abort once the position cap is hit.
          </div>
          <div style={{ borderTop: '1px solid #1e293b', marginTop: 12, paddingTop: 12 }}>
            <div style={{ fontSize: 10, fontWeight: 700, color: '#a78bfa', textTransform: 'uppercase', letterSpacing: '0.05em', marginBottom: 8 }}>
              🧪 Rapid Test Budget (isolated from real strategies)
            </div>
            <ConfigInputRow
              label="Rapid Test Max Positions"
              help="Positions reserved for rapid test. Does not consume real strategy slots."
              type="number"
              value={getNum('rapid_test_max_positions', 1)}
              onChange={next => editor.updateDraft('rapid_test_max_positions', Number(next))}
              suffix={<span className="config-inline-note">positions</span>}
            />
            <ConfigInputRow
              label="Rapid Test Max Entries"
              help="Concurrent entries reserved for rapid test. Does not consume real strategy slots."
              type="number"
              value={getNum('rapid_test_max_hunts', 1)}
              onChange={next => editor.updateDraft('rapid_test_max_hunts', Number(next))}
              suffix={<span className="config-inline-note">entries</span>}
            />
            <ConfigInputRow
              label="Rapid Test Cooldown"
              help="Wait time between rapid test trades."
              type="number"
              value={getNum('rapid_test_cooldown_seconds', 0)}
              onChange={next => editor.updateDraft('rapid_test_cooldown_seconds', Number(next))}
              suffix={<span className="config-inline-note">seconds</span>}
            />
          </div>
        </ConfigPanelCard>

        <ConfigPanelCard title="Circuit Breakers" subtitle="Hard safety limits that stop trading or hunts" accent="red">
          <ConfigInputRow label="Max Daily Trades" help="Stop opening new positions after this many trades." type="number" value={getNum('circuit_breaker.max_daily_trades', 500)} onChange={next => editor.updateDraft('circuit_breaker.max_daily_trades', Number(next))} suffix={<span className="config-inline-note">trades</span>} />
          <ConfigInputRow label="Max Daily Loss" help="Absolute daily loss that shuts off new entries." type="number" value={lossAbs} onChange={next => editor.updateDraft('circuit_breaker.max_daily_loss_usd', -Math.abs(Number(next)))} suffix={<span className="config-inline-note">loss limit</span>} />
          <ConfigInputRow label="Hunt VIX Abort" help="Abort active hunts if VIX spikes above this level." type="number" value={getNum('hunt_vix_abort', 35)} onChange={next => editor.updateDraft('hunt_vix_abort', Number(next))} suffix={<span className="config-inline-note">VIX</span>} />
        </ConfigPanelCard>

        {/* ── Survival Guards (capital protection) ──────────────────────── */}
        {/* Added after the $5K → $749 audit. Every guard is config-driven so
            the user can dial it in for their seed size and risk appetite. */}
        <ConfigPanelCard
          title="Survival Guards · Capital Protection"
          subtitle="Layered safeguards that prevent a $5K seed from bleeding to $750 through chop regimes. All values UI-tunable — no hard codes."
          accent="gold"
        >
          <ConfigToggleRow
            label="Survival Guards Enabled"
            help="Master switch for the entire survival-guard stack: foundation throttle, daily loss caps, rolling pause, wallet floor, max drawdown kill, 0DTE EOD enforcement."
            checked={getBool('survival_guards_enabled', true)}
            onChange={next => editor.updateDraft('survival_guards_enabled', next)}
          />
          <div style={!getBool('survival_guards_enabled', true) ? { opacity: 0.45, pointerEvents: 'none' } : undefined}>

            {/* Foundation throttle — the one the user asked about */}
            <ConfigRangeRow
              label="Foundation Deploy %"
              help="In foundation weeks (W1..foundation_max_week) the sizer deploys only this percentage of the ladder pick. Default 50% protects $5K seeds. A trade with 11 contracts at $2.20 = $2,420 = 48% of $5K seed comes from this throttle."
              min={10} max={100} step={5}
              value={getNum('foundation_deploy_pct', 50)}
              onChange={next => editor.updateDraft('foundation_deploy_pct', next)}
              display={`${getNum('foundation_deploy_pct', 50)}%`}
            />
            <ConfigRangeRow
              label="Foundation Max Week"
              help="Last wealth-plan week considered foundation phase (and subject to the deploy throttle). Default 4."
              min={1} max={12} step={1}
              value={getNum('foundation_max_week', 4)}
              onChange={next => editor.updateDraft('foundation_max_week', next)}
              display={`W${getNum('foundation_max_week', 4)}`}
            />

            {/* Daily loss caps by phase */}
            <ConfigInputRow
              label="Daily Loss Cap — Foundation ($)"
              help="Pause signals for the rest of the day when today's realized P/L drops below -$N during foundation weeks. Default $400 (8% of $5K seed)."
              type="number"
              value={getNum('daily_loss_cap_foundation_usd', 400)}
              onChange={next => editor.updateDraft('daily_loss_cap_foundation_usd', Number(next))}
              suffix={<span className="config-inline-note">USD</span>}
            />
            <ConfigInputRow
              label="Daily Loss Cap — Build ($)"
              help="Daily loss cap during build phase. Default $2,000."
              type="number"
              value={getNum('daily_loss_cap_build_usd', 2000)}
              onChange={next => editor.updateDraft('daily_loss_cap_build_usd', Number(next))}
              suffix={<span className="config-inline-note">USD</span>}
            />
            <ConfigInputRow
              label="Daily Loss Cap — Scale+ ($)"
              help="Daily loss cap once the wealth model is in scale phase. Default $5,000."
              type="number"
              value={getNum('daily_loss_cap_scale_usd', 5000)}
              onChange={next => editor.updateDraft('daily_loss_cap_scale_usd', Number(next))}
              suffix={<span className="config-inline-note">USD</span>}
            />

            {/* Wallet floor + drawdown kill */}
            <ConfigRangeRow
              label="Wallet Floor %"
              help="Refuse new entries when current_capital drops below this percentage of seed. Default 50% — stops trading at $2,500 on a $5K seed. Set 0 to disable."
              min={0} max={90} step={5}
              value={getNum('wallet_floor_pct', 50)}
              onChange={next => editor.updateDraft('wallet_floor_pct', next)}
              display={`${getNum('wallet_floor_pct', 50)}%`}
            />
            <ConfigRangeRow
              label="Max Drawdown Kill %"
              help="Halt all new entries when realized drawdown from peak exceeds this percentage. Default 30%. Forces capital preservation through chop regimes."
              min={0} max={60} step={5}
              value={getNum('max_drawdown_pct', 30)}
              onChange={next => editor.updateDraft('max_drawdown_pct', next)}
              display={`${getNum('max_drawdown_pct', 30)}%`}
            />

            {/* Rolling pause — consecutive */}
            <ConfigToggleRow
              label="Rolling Pause After Red Days"
              help="After consecutive (or windowed) losing days in foundation, refuse new entries for `rolling_pause_days` trading days."
              checked={getBool('rolling_pause_enabled', true)}
              onChange={next => editor.updateDraft('rolling_pause_enabled', next)}
            />
            <div style={!getBool('rolling_pause_enabled', true) ? { opacity: 0.45, pointerEvents: 'none' } : undefined}>
              <ConfigRangeRow
                label="Consecutive Red Days"
                help="How many losing days in a row trigger the rolling pause. Default 2."
                min={1} max={10} step={1}
                value={getNum('rolling_pause_consec_red_days', 2)}
                onChange={next => editor.updateDraft('rolling_pause_consec_red_days', next)}
                display={`${getNum('rolling_pause_consec_red_days', 2)}d`}
              />
              <ConfigRangeRow
                label="Pause Length (trading days)"
                help="How many trading days to pause after the consecutive-red trigger fires. Default 5."
                min={1} max={20} step={1}
                value={getNum('rolling_pause_days', 5)}
                onChange={next => editor.updateDraft('rolling_pause_days', next)}
                display={`${getNum('rolling_pause_days', 5)}d`}
              />
              {/* Windowed red-day rule (catches non-consecutive bleed) */}
              <ConfigRangeRow
                label="Red Days Lookback"
                help="Window over which red days are counted for the windowed rule. Catches non-consecutive bleed regimes. Default 10 trading days."
                min={3} max={30} step={1}
                value={getNum('red_days_lookback', 10)}
                onChange={next => editor.updateDraft('red_days_lookback', next)}
                display={`${getNum('red_days_lookback', 10)}d`}
              />
              <ConfigRangeRow
                label="Red Days in Window"
                help="How many losing days inside the lookback window trigger the rolling pause. Default 4. Catches the spaced-out bleed pattern that consecutive-only rules miss."
                min={2} max={15} step={1}
                value={getNum('red_days_in_window', 4)}
                onChange={next => editor.updateDraft('red_days_in_window', next)}
                display={`${getNum('red_days_in_window', 4)}d`}
              />
            </div>

            {/* 0DTE EOD enforcement */}
            <ConfigToggleRow
              label="0DTE EOD Enforcement"
              help="Force-close every 0DTE position at EOD and refuse new entries near close. Disable only for non-0DTE strategies."
              checked={getBool('zero_dte_eod_enabled', true)}
              onChange={next => editor.updateDraft('zero_dte_eod_enabled', next)}
            />
            <div style={!getBool('zero_dte_eod_enabled', true) ? { opacity: 0.45, pointerEvents: 'none' } : undefined}>
              <ConfigRangeRow
                label="0DTE EOD Close Minute (15:MM ET)"
                help="Minute past 15:00 ET when any open 0DTE is force-closed. Default 55 = 15:55 ET."
                min={30} max={59} step={1}
                value={getNum('zero_dte_eod_close_minute', 55)}
                onChange={next => editor.updateDraft('zero_dte_eod_close_minute', next)}
                display={`15:${String(getNum('zero_dte_eod_close_minute', 55)).padStart(2, '0')} ET`}
              />
              <ConfigRangeRow
                label="0DTE Entry Cutoff Minute (15:MM ET)"
                help="Minute past 15:00 ET when new entries are blocked. Default 45 = 15:45 ET."
                min={0} max={55} step={1}
                value={getNum('zero_dte_entry_cutoff_minute', 45)}
                onChange={next => editor.updateDraft('zero_dte_entry_cutoff_minute', next)}
                display={`15:${String(getNum('zero_dte_entry_cutoff_minute', 45)).padStart(2, '0')} ET`}
              />
            </div>
          </div>
        </ConfigPanelCard>


      </div>

      <LegacySaveArea isDirty={editor.isDirty} onSave={editor.save} disabled={editor.saveMutation.isPending} pending={editor.saveMutation.isPending} />
    </div>
  )
}

// ═══════════════════════════════════════════════════════════════════
// PROTECTION — two shields only (operator, 2026-10-31)
// ═══════════════════════════════════════════════════════════════════
// Rapid Shield and Day Shield have the SAME rule list and the SAME ranges
// (backend: app.core.shield_resolver.SHIELD_FIELD_RANGES). Every strategy
// picks one with its 🛡 dropdown; Day Shield is the default. Loss Protection
// (LP General), Scalper Shield, the first-green lock and the profit ratchet
// were removed. Each section saves only its own fields.

type ShieldKey = 'rapid_shield' | 'day_shield'

const SHIELD_UI: Record<ShieldKey, { title: string; subtitle: string; accent: 'purple' | 'blue'; color: string; d: Record<string, number | string | boolean> }> = {
  rapid_shield: {
    title: '⚡ Rapid Shield', subtitle: 'Sensitive — for quick 25–30% targets', accent: 'purple', color: '#a78bfa',
    d: { time_stop_minutes: 6, time_stop_trail_pct: 0.03, time_stop_negative_action: 'trail', time_stop_negative_trail_pct: 0.01,
         time_stop_extension_minutes: 2, extension_loss_enabled: false, extension_loss_pct: 0.06, soft_stop_enabled: true,
         soft_stop_pct: 0.25, soft_stop_modify_pct: 0.20, hard_stop_pct: 0.20, max_hold_minutes: 10,
         max_hold_action: 'market_sell', max_hold_custom_pct: 0, stale_sell_enabled: false, stale_sell_gap_pct: 0.20 },
  },
  day_shield: {
    title: '🌅 Day Shield', subtitle: 'Liberal — gives the trade time; aims for 100%+. Default for every strategy.', accent: 'blue', color: '#22d3ee',
    d: { time_stop_minutes: 15, time_stop_trail_pct: 0.05, time_stop_negative_action: 'trail', time_stop_negative_trail_pct: 0.02,
         time_stop_extension_minutes: 5, extension_loss_enabled: false, extension_loss_pct: 0.08, soft_stop_enabled: true,
         soft_stop_pct: 0.30, soft_stop_modify_pct: 0.25, hard_stop_pct: 0.60, max_hold_minutes: 60,
         max_hold_action: 'market_sell', max_hold_custom_pct: 0, stale_sell_enabled: true, stale_sell_gap_pct: 0.20 },
  },
}

/** One shield's settings. Rendered identically for Rapid Shield and Day Shield. */
function ShieldSection({ shield, env, onConfigChanged, showToast, registerSave }: ConfigSectionProps & { shield: ShieldKey }) {
  const ui = SHIELD_UI[shield]
  const editor = useDomainDraftEditor({
    domain: 'stoploss',
    scope: shield,
    env,
    onConfigChanged,
    showToast,
    registerSave,
    successMessage: (drafts) => `${ui.title.replace(/^\S+\s/, '')}: ${Object.keys(drafts).length} setting(s) saved`,
  })
  const { data: veeraData } = useVeeraStrategies(env)
  const { data: lanesData } = useStrategyLanes(env)

  if (editor.isLoading) return <div className="scanner-loading">Loading {ui.title}...</div>
  if (editor.error) return <div className="scanner-loading">Unable to load config: {(editor.error as Error).message}</div>

  const k = (rule: string) => `${shield}_${rule}`
  const num = (rule: string) => asNumber(editor.getValue(k(rule), ui.d[rule]), Number(ui.d[rule]))
  const bool = (rule: string) => asBoolean(editor.getValue(k(rule), ui.d[rule]), Boolean(ui.d[rule]))
  const text = (rule: string) => asString(editor.getValue(k(rule), ui.d[rule]), String(ui.d[rule]))
  const set = (rule: string, v: unknown) => editor.updateDraft(k(rule), v)

  const timeStop = num('time_stop_minutes')
  const trail = num('time_stop_trail_pct')
  const negAction = text('time_stop_negative_action')
  const negTrail = num('time_stop_negative_trail_pct')
  const ext = num('time_stop_extension_minutes')
  const extLossOn = bool('extension_loss_enabled')
  const extLoss = num('extension_loss_pct')
  const softOn = bool('soft_stop_enabled')
  const soft = num('soft_stop_pct')
  const softMod = num('soft_stop_modify_pct')
  const hard = num('hard_stop_pct')
  const maxHold = num('max_hold_minutes')
  const maxAction = text('max_hold_action')
  const maxCustom = num('max_hold_custom_pct')
  const staleOn = bool('stale_sell_enabled')
  const staleGap = num('stale_sell_gap_pct')
  const pct = (v: number) => `${(v * 100).toFixed(1).replace(/\.0$/, '')}%`

  // Strategies that run on this shield (Day Shield is the default for anything else)
  const attached: string[] = []
  for (const s of veeraData?.data?.strategies ?? []) {
    if (shieldChoice((s as any).shield) === shield) attached.push(s.name || s.strategy_id)
  }
  for (const l of lanesData?.data?.lanes ?? []) {
    if (shieldChoice((l as any).shield) === shield) attached.push(l.name || l.lane_id)
  }

  return (
    <div className="config-section-stack">
      <ConfigPanelCard title={ui.title} subtitle={ui.subtitle} accent={ui.accent}>
        <div style={{ borderLeft: `3px solid ${ui.color}`, paddingLeft: 16, marginBottom: 20 }}>
          <div style={{ color: ui.color, fontWeight: 700, fontSize: 13, marginBottom: 8 }}>STRATEGIES ON THIS SHIELD</div>
          <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4 }}>
            {attached.length > 0
              ? attached.map(s => <span key={s} style={{ background: `${ui.color}1f`, color: ui.color, padding: '3px 10px', borderRadius: 6, fontSize: 11, fontWeight: 600 }}>{s}</span>)
              : <span style={{ color: '#475569', fontSize: 11, fontStyle: 'italic' }}>None — set a strategy's 🛡 dropdown to {ui.title.replace(/^\S+\s/, '')}</span>}
          </div>
        </div>

        <div style={{ borderLeft: '3px solid #dc2626', paddingLeft: 16, marginBottom: 20 }}>
          <div style={{ color: '#dc2626', fontWeight: 700, fontSize: 13, marginBottom: 8 }}>HARD STOP — maximum loss</div>
          <ConfigRangeRow
            label="Hard Stop %"
            help="Always armed from the first second. When the live bid reaches entry − this %, the position exits through the stop ladder (limit rungs, then market)."
            min={0.01} max={0.99} step={0.01}
            value={hard} onChange={v => set('hard_stop_pct', Number(v.toFixed(2)))}
            display={`−${pct(hard)}`}
          />
        </div>

        <div style={{ borderLeft: '3px solid #3b82f6', paddingLeft: 16, marginBottom: 20 }}>
          <div style={{ color: '#3b82f6', fontWeight: 700, fontSize: 13, marginBottom: 8 }}>TIME STOP</div>
          <ConfigRangeRow label="Time Stop" help="Minutes after entry when the time stop acts." min={1} max={480} step={1}
            value={timeStop} onChange={v => set('time_stop_minutes', v)} display={`${timeStop} min`} />
          <ConfigRangeRow label="Trail % (if green)" help="Green at the time stop: move the sell to entry + this %." min={0} max={0.99} step={0.005}
            value={trail} onChange={v => set('time_stop_trail_pct', Number(v.toFixed(3)))} display={`+${pct(trail)}`} />
          <ConfigSelectRow label="If red at the time stop" help="What to do when the trade is red at the time stop." value={negAction}
            onChange={v => set('time_stop_negative_action', v)}
            options={[{ value: 'trail', label: 'Move sell to entry + negative trail %' }, { value: 'exit', label: 'Exit at market' }]} />
          {negAction === 'trail' && (
            <ConfigRangeRow label="Negative Trail %" help="Red at the time stop: move the sell to entry + this %." min={0} max={0.99} step={0.005}
              value={negTrail} onChange={v => set('time_stop_negative_trail_pct', Number(v.toFixed(3)))} display={`+${pct(negTrail)}`} />
          )}
          <ConfigRangeRow label="Extension" help="Extra minutes after the time stop before the soft stop and extension loss can act." min={0} max={480} step={1}
            value={ext} onChange={v => set('time_stop_extension_minutes', v)} display={`+${ext} min`} />
          <ConfigToggleRow label="Extension Loss" help="Still red during the extension: move the sell to entry − extension loss %. Fires once."
            checked={extLossOn} onChange={v => set('extension_loss_enabled', v)} />
          {extLossOn && (
            <ConfigRangeRow label="Extension Loss %" help="Sell level during the extension window: entry − this %." min={0} max={0.99} step={0.01}
              value={extLoss} onChange={v => set('extension_loss_pct', Number(v.toFixed(2)))} display={`−${pct(extLoss)}`} />
          )}
        </div>

        <div style={{ borderLeft: '3px solid #f59e0b', paddingLeft: 16, marginBottom: 20 }}>
          <div style={{ color: '#f59e0b', fontWeight: 700, fontSize: 13, marginBottom: 8 }}>SOFT STOP</div>
          <ConfigToggleRow label="Soft Stop" help="After the time stop and extension, a loss beyond the trigger moves the sell to entry − modify %."
            checked={softOn} onChange={v => set('soft_stop_enabled', v)} />
          <div style={!softOn ? { opacity: 0.4, pointerEvents: 'none' } : undefined}>
            <ConfigRangeRow label="Soft Stop Trigger %" help="Loss that triggers the soft stop." min={0.01} max={0.99} step={0.01}
              value={soft} onChange={v => set('soft_stop_pct', Number(v.toFixed(2)))} display={`−${pct(soft)}`} />
            <ConfigRangeRow label="Soft Stop Modify %" help="Soft stop sell level: entry − this %." min={0} max={0.99} step={0.01}
              value={softMod} onChange={v => set('soft_stop_modify_pct', Number(v.toFixed(2)))} display={`entry −${pct(softMod)}`} />
          </div>
        </div>

        <div style={{ borderLeft: '3px solid #ef4444', paddingLeft: 16 }}>
          <div style={{ color: '#ef4444', fontWeight: 700, fontSize: 13, marginBottom: 8 }}>MAX HOLD</div>
          <ConfigRangeRow label="Max Hold" help="Absolute maximum hold time; the action below runs after this." min={1} max={1440} step={1}
            value={maxHold} onChange={v => set('max_hold_minutes', v)} display={`${maxHold} min`} />
          <ConfigSelectRow label="Max Hold Action" help="What happens when max hold is reached." value={maxAction}
            onChange={v => set('max_hold_action', v)}
            options={[
              { value: 'market_sell', label: 'Market sell' },
              { value: 'breakeven_plus', label: 'Move sell to entry + 1%' },
              { value: 'custom_pct', label: 'Move sell to entry ± custom %' },
            ]} />
          {maxAction === 'custom_pct' && (
            <ConfigRangeRow label="Custom %" help="Offset from entry (negative = loss, positive = profit)." min={-0.99} max={0.99} step={0.005}
              value={maxCustom} onChange={v => set('max_hold_custom_pct', Number(v.toFixed(3)))} display={`${maxCustom >= 0 ? '+' : ''}${pct(maxCustom)}`} />
          )}
        </div>

        <div style={{ borderLeft: '3px solid #94a3b8', paddingLeft: 16, marginTop: 20 }}>
          <div style={{ color: '#94a3b8', fontWeight: 700, fontSize: 13, marginBottom: 8 }}>STALE-SELL RESCUE</div>
          <ConfigToggleRow label="Stale-Sell Rescue" help="After the time stop, a resting sell stuck far above a falling market can never fill — exit at market instead."
            checked={staleOn} onChange={v => set('stale_sell_enabled', v)} />
          {staleOn && (
            <ConfigRangeRow label="Gap %" help="Rescue when the resting sell is more than this % above the market." min={0.01} max={0.99} step={0.01}
              value={staleGap} onChange={v => set('stale_sell_gap_pct', Number(v.toFixed(2)))} display={`${pct(staleGap)}`} />
          )}
        </div>

        <div className="config-help-box" style={{ marginTop: 20, padding: '12px 16px' }}>
          <p style={{ margin: 0, color: '#94a3b8', fontSize: 12, lineHeight: 1.7 }}>
            Entry → target from the strategy / wealth model · hard stop <span style={{ color: '#dc2626' }}>−{pct(hard)}</span> any time
            · at <span style={{ color: '#3b82f6' }}>{timeStop}m</span>: green → +{pct(trail)}, red → {negAction === 'exit' ? 'exit' : `+${pct(negTrail)}`}
            {softOn && <> · soft stop −{pct(soft)} → entry −{pct(softMod)}</>}
            · max hold <span style={{ color: '#ef4444' }}>{maxHold}m</span>
          </p>
        </div>
      </ConfigPanelCard>
      <LegacySaveArea isDirty={editor.isDirty} onSave={editor.save} disabled={editor.saveMutation.isPending} pending={editor.saveMutation.isPending} />
    </div>
  )
}

function ShieldEnginesSection(props: ConfigSectionProps) {
  const [activeTab, setActiveTab] = useState<ShieldKey>('day_shield')
  const tabStyle = (active: boolean, color: string) => ({
    padding: '6px 18px', fontSize: 12, fontWeight: 600, borderRadius: 6, cursor: 'pointer' as const,
    border: 'none', transition: 'all 0.15s',
    background: active ? `${color}22` : 'rgba(255,255,255,0.04)',
    color: active ? color : '#64748b',
    outline: active ? `1px solid ${color}55` : '1px solid transparent',
  })
  return (
    <div>
      <div style={{ display: 'flex', gap: 8, marginBottom: 16, padding: '0 2px', flexWrap: 'wrap' }}>
        {(['day_shield', 'rapid_shield'] as ShieldKey[]).map(s => (
          <button key={s} style={tabStyle(activeTab === s, SHIELD_UI[s].color)} onClick={() => setActiveTab(s)}>
            {SHIELD_UI[s].title}
          </button>
        ))}
      </div>
      {/* Both stay mounted so unsaved edits survive a tab switch. */}
      {(['day_shield', 'rapid_shield'] as ShieldKey[]).map(s => (
        <div key={s} style={activeTab === s ? undefined : { display: 'none' }}>
          <ShieldSection shield={s} {...props} />
        </div>
      ))}
    </div>
  )
}

/** System — end-of-day handling. Applies to every system-managed trade. */
function SystemEodSection({ env, onConfigChanged, showToast, registerSave }: ConfigSectionProps) {
  const editor = useDomainDraftEditor({
    domain: 'stoploss',
    scope: 'system_eod',
    env,
    onConfigChanged,
    showToast,
    registerSave,
    successMessage: (drafts) => `End of day: ${Object.keys(drafts).length} setting(s) saved`,
  })
  if (editor.isLoading) return <div className="scanner-loading">Loading end-of-day settings...</div>
  if (editor.error) return <div className="scanner-loading">Unable to load: {(editor.error as Error).message}</div>
  const getBool = (path: string, fallback = false) => asBoolean(editor.getValue(path, fallback), fallback)
  const getNum = (path: string, fallback = 0) => asNumber(editor.getValue(path, fallback), fallback)
  const getText = (path: string, fallback = '') => asString(editor.getValue(path, fallback), fallback)
  const handling = getText('eod_position_handling', 'modify_to_entry')
  const cpTime = getText('eod_330_time', '15:30')
  const closeTime = getText('eod_close_time', '15:55')
  return (
    <div className="config-section-stack">
      <ConfigPanelCard title="End of Day" subtitle="Applies to every system-managed position, whichever shield it is on" accent="red">
        <ConfigToggleRow label="Checkpoint" help="When OFF, the checkpoint is skipped. The EOD close still fires."
          checked={getBool('eod_330_enabled', true)} onChange={v => editor.updateDraft('eod_330_enabled', v)} />
        <div style={!getBool('eod_330_enabled', true) ? { opacity: 0.4, pointerEvents: 'none' } : undefined}>
          <ConfigInputRow label="Checkpoint Time" help="Must be before the EOD close time." type="time"
            value={cpTime} onChange={v => editor.updateDraft('eod_330_time', v)} />
          <ConfigSelectRow label="Checkpoint Handling" help={`What to do with open positions at ${cpTime}.`} value={handling}
            onChange={v => editor.updateDraft('eod_position_handling', v)}
            options={[
              { value: 'modify_to_entry', label: 'Move sell to entry + checkpoint % and alert' },
              { value: 'alert_only', label: 'Alert only (no order change)' },
              { value: 'force_close', label: 'Force close (market sell)' },
            ]} />
          {handling === 'modify_to_entry' && (
            <ConfigRangeRow label="Checkpoint Modify %" help="At the checkpoint the sell moves to entry + this %." min={0.001} max={0.50} step={0.001}
              value={getNum('breakeven_profit_pct', 0.01)} onChange={v => editor.updateDraft('breakeven_profit_pct', Number(v.toFixed(3)))}
              display={`+${formatPercent(getNum('breakeven_profit_pct', 0.01), 1)}`} />
          )}
        </div>
        <ConfigInputRow label="EOD Close" help="Any position still open at this time is market-sold." type="time"
          value={closeTime} onChange={v => editor.updateDraft('eod_close_time', v)} />
        <ConfigRangeRow label="Still-Open Alert" help="While a position is open, send a still-open alert at this interval." min={5} max={120} step={5}
          value={getNum('unclosed_alert_interval_minutes', 30)} onChange={v => editor.updateDraft('unclosed_alert_interval_minutes', v)}
          display={`Every ${getNum('unclosed_alert_interval_minutes', 30)} min`} />
        <ConfigRangeRow label="EOD Checks Min Age" help="The checkpoint and the still-open alert skip positions younger than this." min={1} max={120} step={1}
          value={getNum('grace_period_minutes', 15)} onChange={v => editor.updateDraft('grace_period_minutes', v)}
          display={`${getNum('grace_period_minutes', 15)} min`} />
      </ConfigPanelCard>
      <LegacySaveArea isDirty={editor.isDirty} onSave={editor.save} disabled={editor.saveMutation.isPending} pending={editor.saveMutation.isPending} />
    </div>
  )
}

function PositionWatchdogSection({ env, onConfigChanged, showToast, registerSave }: ConfigSectionProps) {
  const editor = useDomainDraftEditor({
    domain: 'stoploss',
    scope: 'background_jobs',
    env,
    onConfigChanged,
    showToast,
    registerSave,
    successMessage: (drafts) => {
      const keys = Object.keys(drafts)
      if (keys.includes('watchdog_enabled')) {
        return drafts['watchdog_enabled'] ? 'Position Watchdog enabled' : 'Position Watchdog disabled'
      }
      return `Background Jobs: ${keys.length} setting(s) saved`
    },
  })

  if (editor.isLoading) return <div className="scanner-loading">Loading job config...</div>
  if (editor.error) return <div className="scanner-loading">Unable to load job config: {(editor.error as Error).message}</div>

  const getBool = (path: string, fallback = false) => asBoolean(editor.getValue(path, fallback), fallback)
  const getNum = (path: string, fallback = 0) => asNumber(editor.getValue(path, fallback), fallback)

  const watchdogEnabled = getBool('watchdog_enabled', true)
  const intervalSeconds = getNum('watchdog_interval_seconds', 30)
  const placeSellEnabled = getBool('watchdog_place_sell_enabled', true)

  return (
    <div className="config-section-stack">

      {/* ═══ Position Watchdog ═══ */}
      <div style={{ marginBottom: 4, marginTop: 8 }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 8, padding: '0 4px' }}>
          <span style={{ fontSize: 18 }}>🐕</span>
          <span style={{ color: '#e2e8f0', fontWeight: 600, fontSize: 15 }}>Position Watchdog</span>
          <span style={{ color: watchdogEnabled ? '#22c55e' : '#ef4444', fontSize: 12, fontWeight: 500, marginLeft: 4 }}>
            {watchdogEnabled ? '● Running' : '● Stopped'}
          </span>
        </div>
      </div>

      {/* Master Toggle */}
      <ConfigPanelCard
        title="Watchdog Control"
        subtitle="Background daemon that ensures every open position has a SELL order — never market-sells"
        accent={watchdogEnabled ? 'green' : 'red'}
      >
        <ConfigToggleRow
          label="Enable Position Watchdog"
          help="When ON, the watchdog scans broker positions at the configured interval and places limit sell orders for any unprotected position."
          checked={watchdogEnabled}
          onChange={next => editor.updateDraft('watchdog_enabled', next)}
        />
        {!watchdogEnabled && (
          <div className="config-warning-banner" style={{ marginTop: 12, padding: '12px 16px', background: 'rgba(239, 68, 68, 0.15)', borderRadius: 8, border: '1px solid rgba(239, 68, 68, 0.3)' }}>
            <span style={{ color: '#ef4444', fontWeight: 600 }}>⚠️ Position Watchdog is OFF</span>
            <p style={{ margin: '8px 0 0', color: '#94a3b8', fontSize: 13 }}>
              No background reconciliation will run. Positions without sell orders will not be detected.
              Loss Protection per-trade monitoring is still active if enabled.
            </p>
          </div>
        )}
      </ConfigPanelCard>

      <div style={!watchdogEnabled ? { opacity: 0.4, pointerEvents: 'none' } : undefined}>

      {/* Scan Interval */}
      <ConfigPanelCard
        title="Scan Schedule"
        subtitle="Safety net — sell orders are placed instantly on fill events. The watchdog catches edge cases only."
        accent="blue"
      >
        <ConfigRangeRow
          label="Scan Interval"
          help="Sell orders are placed instantly on fill events. This interval controls how often the watchdog scans for edge cases (bridge failure, manual positions, qty mismatches). Recommended: 30s."
          min={10} max={120} step={5}
          value={intervalSeconds}
          onChange={next => editor.updateDraft('watchdog_interval_seconds', next)}
          display={`Every ${intervalSeconds}s`}
        />
      </ConfigPanelCard>

      {/* Task Toggles */}
      <ConfigPanelCard
        title="Task Controls"
        subtitle="Enable or disable individual watchdog tasks"
        accent="amber"
      >
        <ConfigToggleRow
          label="Place Sell Orders"
          help="When ON, the watchdog places a limit SELL at the trade's target for any position that has no exit order."
          checked={placeSellEnabled}
          onChange={next => editor.updateDraft('watchdog_place_sell_enabled', next)}
        />
      </ConfigPanelCard>


      </div>

      <LegacySaveArea isDirty={editor.isDirty} onSave={editor.save} disabled={editor.saveMutation.isPending} pending={editor.saveMutation.isPending} />
    </div>
  )
}

// ═══════════════════════════════════════════════════════════════════
// BROKER TRADE RECONCILER SECTION
// ═══════════════════════════════════════════════════════════════════

interface BrokerReconcilerSectionProps {
  env: string
  showToast: (tone: 'ok' | 'err', message: string) => void
}

function BrokerReconcilerSection({ env, showToast }: BrokerReconcilerSectionProps) {
  const statusQuery = useBrokerReconcilerStatus()
  const runMutation = useRunBrokerReconciler()

  const status = statusQuery.data?.data
  const isRunning = status?.running ?? false
  const envMatch = !status || status.environment === env

  const handleRunNow = () => {
    if (!envMatch) {
      showToast('err', `Reconciler is scoped to ${status?.environment ?? '?'} — switch environment first`)
      return
    }
    if (!window.confirm(
      `Run a full broker trade reconciliation for the ${env} environment?\n\n` +
      `This will:\n` +
      `  1. Import any BUY fills not yet in the lifecycle DB\n` +
      `  2. Close SELL_SUBMITTED trades whose sell already filled at the broker\n` +
      `  3. Re-place sell orders for BUY_FILLED trades with no active sell\n\n` +
      `Only the ${env} environment is affected.`
    )) return

    runMutation.mutateAsync()
      .then((r) => {
        const n = r?.data?.actions_taken ?? 0
        showToast('ok', `✓ Reconciliation complete — ${n} action(s) taken (${env})`)
      })
      .catch(() => showToast('err', 'Reconciliation failed — check system logs'))
  }

  return (
    <div className="config-section-stack">

      {/* ═══ Header ═══ */}
      <div style={{ marginBottom: 4, marginTop: 8 }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 8, padding: '0 4px' }}>
          <span style={{ fontSize: 18 }}>🏦</span>
          <span style={{ color: '#e2e8f0', fontWeight: 600, fontSize: 15 }}>Broker Trade Reconciler</span>
          <span style={{
            color: isRunning ? '#22c55e' : '#ef4444',
            fontSize: 12, fontWeight: 500, marginLeft: 4,
          }}>
            {isRunning ? '● Running' : '● Stopped'}
          </span>
          {status && (
            <span style={{
              marginLeft: 'auto', fontSize: 11, color: '#64748b',
              background: 'rgba(255,255,255,0.05)', borderRadius: 4, padding: '2px 8px',
            }}>
              {status.environment.toUpperCase()}
            </span>
          )}
        </div>
      </div>

      {/* ═══ What it does ═══ */}
      <ConfigPanelCard
        title="What This Job Does"
        subtitle="Runs every 15 seconds — critical for restart recovery and trade hygiene"
        accent="blue"
      >
        <div style={{ fontSize: 13, color: '#94a3b8', lineHeight: 1.9 }}>
          <p style={{ margin: '0 0 10px' }}>
            The Broker Reconciler keeps the lifecycle DB in sync with what the broker (IBKR) actually holds.
            It runs 5 passes on every cycle:
          </p>
          <div style={{ display: 'grid', gap: 6 }}>
            {[
              { icon: '1️⃣', label: 'Import BUY fills', desc: 'Finds filled BUY orders in the current IB session not yet in the lifecycle DB and creates trade records.' },
              { icon: '2️⃣', label: 'Import execution history', desc: 'Scans ib.fills() for historical fills from earlier in the day — recovers trades placed before the last restart.' },
              { icon: '3️⃣', label: 'Close pending sells', desc: 'Finds SELL_SUBMITTED trades whose sell order already filled at the broker (fill event lost on restart) and closes them with the correct P&L.' },
              { icon: '4️⃣', label: 'Re-protect BUY_FILLED trades', desc: 'Finds BUY_FILLED trades with no active sell order and re-places the target sell using the persisted target price from the DB — the critical restart-recovery pass.' },
              { icon: '5️⃣', label: 'Close orphaned open trades', desc: 'Finds open trades (BUY_FILLED, SELL_SUBMITTED, etc.) where the broker has no position and no working sell. Closes them as expired or position-closed — handles options that expired worthless or positions closed directly in TWS.' },
            ].map(({ icon, label, desc }) => (
              <div key={label} style={{ display: 'flex', gap: 10, padding: '6px 0', borderBottom: '1px solid rgba(255,255,255,0.04)' }}>
                <span style={{ fontSize: 16, flexShrink: 0, width: 24, textAlign: 'center' }}>{icon}</span>
                <div>
                  <div style={{ color: '#e2e8f0', fontWeight: 500, marginBottom: 2 }}>{label}</div>
                  <div style={{ color: '#64748b', fontSize: 12 }}>{desc}</div>
                </div>
              </div>
            ))}
          </div>
        </div>
      </ConfigPanelCard>

      {/* ═══ Live Status ═══ */}
      <ConfigPanelCard
        title="Live Status"
        subtitle={`Scoped to ${status?.environment?.toUpperCase() ?? env.toUpperCase()} environment — other environment is never touched`}
        accent={isRunning ? 'green' : 'red'}
      >
        {statusQuery.isLoading ? (
          <div style={{ color: '#64748b', fontSize: 13 }}>Loading status...</div>
        ) : status ? (
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: '8px 20px', fontSize: 13 }}>
            <div>
              <span style={{ color: '#64748b' }}>Status: </span>
              <span style={{ color: isRunning ? '#22c55e' : '#ef4444', fontWeight: 600 }}>
                {isRunning ? '● Running' : '● Stopped'}
              </span>
            </div>
            <div>
              <span style={{ color: '#64748b' }}>Environment: </span>
              <span style={{ color: '#e2e8f0', fontWeight: 600 }}>{status.environment.toUpperCase()}</span>
            </div>
            <div>
              <span style={{ color: '#64748b' }}>Interval: </span>
              <span style={{ color: '#e2e8f0' }}>Every {status.interval_seconds}s</span>
            </div>
            <div>
              <span style={{ color: '#64748b' }}>BUY_FILLED (unprotected): </span>
              <span style={{
                color: status.pending_unprotected > 0 ? '#f59e0b' : '#22c55e',
                fontWeight: status.pending_unprotected > 0 ? 700 : 400,
              }}>
                {status.pending_unprotected} trade{status.pending_unprotected !== 1 ? 's' : ''}
              </span>
            </div>
            <div>
              <span style={{ color: '#64748b' }}>SELL_SUBMITTED (working): </span>
              <span style={{ color: '#60a5fa' }}>
                {status.pending_sell_submitted} trade{status.pending_sell_submitted !== 1 ? 's' : ''}
              </span>
            </div>
            <div style={{ gridColumn: '1 / -1' }}>
              <span style={{ color: '#64748b' }}>Open trades (potential orphans): </span>
              <span style={{
                color: (status.pending_orphaned ?? 0) > 0 ? '#f59e0b' : '#22c55e',
                fontWeight: (status.pending_orphaned ?? 0) > 0 ? 700 : 400,
              }}>
                {status.pending_orphaned ?? 0} trade{(status.pending_orphaned ?? 0) !== 1 ? 's' : ''}
              </span>
            </div>
            {status.pending_unprotected > 0 && (
              <div style={{
                gridColumn: '1 / -1', marginTop: 4,
                padding: '8px 12px',
                background: 'rgba(245, 158, 11, 0.12)',
                borderRadius: 6,
                border: '1px solid rgba(245, 158, 11, 0.3)',
                fontSize: 12, color: '#fbbf24',
              }}>
                ⚠️ {status.pending_unprotected} BUY_FILLED trade{status.pending_unprotected !== 1 ? 's' : ''} with no active sell order.
                Run reconciliation to re-place target sell orders.
              </div>
            )}
            {(status.pending_orphaned ?? 0) > 0 && status.pending_unprotected === 0 && (
              <div style={{
                gridColumn: '1 / -1', marginTop: 4,
                padding: '8px 12px',
                background: 'rgba(245, 158, 11, 0.08)',
                borderRadius: 6,
                border: '1px solid rgba(245, 158, 11, 0.2)',
                fontSize: 12, color: '#fbbf24',
              }}>
                ℹ️ {status.pending_orphaned} open trade{(status.pending_orphaned ?? 0) !== 1 ? 's' : ''} detected. Pass 5 will close any that have no broker position (expired or closed in TWS).
              </div>
            )}
            {!envMatch && (
              <div style={{
                gridColumn: '1 / -1', marginTop: 4,
                padding: '8px 12px',
                background: 'rgba(239, 68, 68, 0.1)',
                borderRadius: 6,
                border: '1px solid rgba(239, 68, 68, 0.25)',
                fontSize: 12, color: '#f87171',
              }}>
                ⚠️ Reconciler is running on <strong>{status.environment.toUpperCase()}</strong> but you are viewing <strong>{env.toUpperCase()}</strong> config.
                Switch the environment selector above to match before running manually.
              </div>
            )}
          </div>
        ) : (
          <div style={{ color: '#64748b', fontSize: 13 }}>Status unavailable — system may be offline</div>
        )}
      </ConfigPanelCard>

      {/* ═══ Manual Trigger ═══ */}
      <ConfigPanelCard
        title="Manual Reconciliation"
        subtitle={`Immediately run all 4 passes for the ${env.toUpperCase()} environment`}
        accent="amber"
      >
        <div style={{ fontSize: 13, color: '#94a3b8', marginBottom: 14, lineHeight: 1.7 }}>
          Use this after a system restart, a manual trade placed directly in IBKR TWS, or any time you suspect
          the lifecycle DB is out of sync with the broker. The automatic 15-second loop handles most cases —
          this button forces an immediate full pass.
        </div>
        <div style={{
          marginBottom: 12, padding: '8px 12px',
          background: 'rgba(59, 130, 246, 0.08)',
          borderRadius: 6,
          border: '1px solid rgba(59, 130, 246, 0.2)',
          fontSize: 11, color: '#60a5fa',
        }}>
          ℹ️ Only affects <strong>{env.toUpperCase()}</strong> environment. The other environment is never touched.
        </div>
        <div style={{ display: 'flex', gap: 10, alignItems: 'center' }}>
          <button
            className="btn btn-gold"
            style={{ fontSize: 13, flex: 1 }}
            onClick={handleRunNow}
            disabled={runMutation.isPending || !isRunning}
            title={!isRunning ? 'System must be running to reconcile' : `Run reconciliation for ${env}`}
          >
            {runMutation.isPending
              ? '⏳ Reconciling...'
              : `🏦 Reconcile Now (${env.toUpperCase()})`}
          </button>
          <span style={{ fontSize: 11, color: '#64748b', whiteSpace: 'nowrap' }}>
            {env} only
          </span>
        </div>
        {!isRunning && (
          <div style={{ marginTop: 8, fontSize: 12, color: '#64748b' }}>
            Manual reconciliation requires the system to be running and connected to IBKR.
          </div>
        )}
        {runMutation.isSuccess && runMutation.data?.data && (
          <div style={{
            marginTop: 10, padding: '8px 12px',
            background: 'rgba(34, 197, 94, 0.1)',
            borderRadius: 6,
            border: '1px solid rgba(34, 197, 94, 0.25)',
            fontSize: 12, color: '#86efac',
          }}>
            ✓ {runMutation.data.data.message}
          </div>
        )}
        {runMutation.isError && (
          <div style={{
            marginTop: 10, padding: '8px 12px',
            background: 'rgba(239, 68, 68, 0.1)',
            borderRadius: 6,
            border: '1px solid rgba(239, 68, 68, 0.25)',
            fontSize: 12, color: '#f87171',
          }}>
            ✗ Reconciliation failed — check system logs for details.
          </div>
        )}
      </ConfigPanelCard>

    </div>
  )
}

// ═══════════════════════════════════════════════════════════════════
// HOUSE KEEPING SECTION
// ═══════════════════════════════════════════════════════════════════

function SystemHygieneCard({ showToast }: { showToast: (type: 'ok' | 'err', msg: string) => void }) {
  const statusQuery = useSystemHygieneStatus()
  const fullCycleMutation = useRunSystemHygieneFullCycle()
  const walCheckpointMutation = useRunSystemHygieneWalCheckpoint()

  const status = statusQuery.data?.data

  const formatTimestamp = (ts: string) => {
    if (!ts) return '—'
    try {
      const d = new Date(ts)
      return d.toLocaleString('en-US', { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit', hour12: true })
    } catch { return ts.slice(0, 16) }
  }

  return (
    <ConfigPanelCard
      title="🧹 System Hygiene"
      subtitle="Automated cleanup: diagnostic pruning, WAL checkpoints, rolling backups, log rotation, size budgets"
      accent={status?.running ? 'green' : 'slate'}
    >
      {/* Status indicator */}
      <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 12 }}>
        <span style={{ color: status?.running ? '#22c55e' : '#ef4444', fontSize: 12, fontWeight: 600 }}>
          {status?.running ? '● Running' : '● Stopped'}
        </span>
        <span style={{ color: '#64748b', fontSize: 11 }}>
          Full cycle at 4:00 AM ET · Light cycle every 30 min
        </span>
      </div>

      {/* Metrics grid */}
      {status && (
        <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: '6px 16px', fontSize: 13, paddingBottom: 12, borderBottom: '1px solid rgba(255,255,255,0.06)' }}>
          <div><span style={{ color: '#64748b' }}>Last Full Cycle:</span> <span style={{ color: '#e2e8f0' }}>{formatTimestamp(status.last_full_cycle)}</span></div>
          <div><span style={{ color: '#64748b' }}>Last Light Cycle:</span> <span style={{ color: '#e2e8f0' }}>{formatTimestamp(status.last_light_cycle)}</span></div>
          <div><span style={{ color: '#64748b' }}>DB Size:</span> <span style={{ color: status.db_size_mb > 500 ? '#ef4444' : '#e2e8f0' }}>{status.db_size_mb.toFixed(1)} MB</span></div>
          <div><span style={{ color: '#64748b' }}>WAL Size:</span> <span style={{ color: status.wal_size_mb > 50 ? '#f59e0b' : '#e2e8f0' }}>{status.wal_size_mb.toFixed(1)} MB</span></div>
          <div><span style={{ color: '#64748b' }}>Freed Today:</span> <span style={{ color: '#22c55e' }}>{status.freed_mb_today.toFixed(1)} MB</span></div>
          <div><span style={{ color: '#64748b' }}>Rows Pruned Today:</span> <span style={{ color: '#e2e8f0' }}>{status.rows_pruned_today.toLocaleString()}</span></div>
          <div><span style={{ color: '#64748b' }}>Backup Size:</span> <span style={{ color: '#e2e8f0' }}>{status.backup_size_mb.toFixed(1)} MB</span></div>
          <div><span style={{ color: '#64748b' }}>Alerts Today:</span> <span style={{ color: status.alerts_sent_today > 0 ? '#f59e0b' : '#e2e8f0' }}>{status.alerts_sent_today}</span></div>
        </div>
      )}

      {/* Error display */}
      {status?.last_error && (
        <div style={{ marginTop: 8, padding: '8px 12px', background: 'rgba(239, 68, 68, 0.1)', borderRadius: 6, border: '1px solid rgba(239, 68, 68, 0.2)', fontSize: 12, color: '#f87171' }}>
          ⚠️ {status.last_error}
        </div>
      )}

      {/* Action buttons */}
      <div style={{ marginTop: 12, display: 'flex', gap: 8 }}>
        <button
          className="btn btn-gold"
          style={{ fontSize: 12, flex: 1 }}
          onClick={() => {
            if (window.confirm('Run a full system hygiene cycle now?\n\nThis will: prune diagnostic tables (>7 days), VACUUM database, create rolling backup, rotate logs, truncate WAL, and check size budgets.\n\nNote: VACUUM is skipped during market hours (09:30-16:00 ET).')) {
              fullCycleMutation.mutateAsync()
                .then(() => showToast('ok', '✓ Full hygiene cycle completed'))
                .catch(() => showToast('err', 'Full cycle failed'))
            }
          }}
          disabled={fullCycleMutation.isPending}
        >
          {fullCycleMutation.isPending ? 'Running...' : '🔄 Run Full Cycle'}
        </button>
        <button
          className="btn btn-gold"
          style={{ fontSize: 12 }}
          onClick={() => {
            walCheckpointMutation.mutateAsync()
              .then((r) => showToast('ok', `✓ WAL checkpoint done (${r?.data?.wal_size_mb?.toFixed(1) ?? '?'} MB)`))
              .catch(() => showToast('err', 'WAL checkpoint failed'))
          }}
          disabled={walCheckpointMutation.isPending}
        >
          {walCheckpointMutation.isPending ? '...' : '💾 WAL Checkpoint'}
        </button>
      </div>

      {/* Schedule info */}
      <div style={{ marginTop: 10, padding: '8px 12px', background: 'rgba(59, 130, 246, 0.08)', borderRadius: 4, border: '1px solid rgba(59, 130, 246, 0.15)', fontSize: 11, color: '#60a5fa' }}>
        <strong>Schedule:</strong> Full cycle at 4 AM ET (prune → VACUUM → backup → logs → WAL). Light cycle every 30 min (WAL passive checkpoint + log size check + budget monitor).
        <br />
        <strong>Protected:</strong> trades, trade_lifecycle_events, trade_diary, exit_analysis, entry_quality_v2, daily_stats, wealth_state/plan/history — NEVER pruned.
      </div>
    </ConfigPanelCard>
  )
}

function DBHygieneSection({ env, onConfigChanged, showToast, registerSave }: ConfigSectionProps) {
  const editor = useDomainDraftEditor({
    domain: 'db_hygiene',
    env,
    onConfigChanged,
    showToast,
    registerSave,
    successMessage: (drafts) => {
      const keys = Object.keys(drafts)
      if (keys.includes('purge_enabled')) {
        return drafts['purge_enabled'] ? 'Trade Record Purge enabled' : 'Trade Record Purge disabled'
      }
      if (keys.includes('compact_enabled')) {
        return drafts['compact_enabled'] ? 'Events Compaction enabled' : 'Events Compaction disabled'
      }
      return `House Keeping: ${keys.length} setting(s) saved`
    },
  })

  const statusQuery = useDBHygieneStatus()
  const purgeMutation = usePurgeTradeRecords()
  const compactMutation = useCompactLifecycleEvents()
  const vacuumMutation = useVacuumLifecycleDB()
  const workersQuery = useAllWorkersStatus()
  const purgeLogsMutation = usePurgeLogFiles()
  const deleteTradesMutation = useDeleteTrades()
  const adjustLossesMutation = useAdjustLosses()

  // Delete Trades state
  const [deleteTradeIds, setDeleteTradeIds] = React.useState('')
  const [deleteTradeEnv, setDeleteTradeEnv] = React.useState<'paper' | 'live'>('paper')
  const [deleteTradeOutput, setDeleteTradeOutput] = React.useState<string | null>(null)

  // Adjust Losses state
  const [adjustEnv, setAdjustEnv] = React.useState<'paper' | 'live'>('paper')
  const [adjustPct, setAdjustPct] = React.useState('5.4')

  if (editor.isLoading) return <div className="scanner-loading">Loading House Keeping config...</div>
  if (editor.error) return <div className="scanner-loading">Unable to load House Keeping config: {(editor.error as Error).message}</div>

  const getBool = (path: string, fallback = false) => asBoolean(editor.getValue(path, fallback), fallback)
  const getNum = (path: string, fallback = 0) => asNumber(editor.getValue(path, fallback), fallback)

  const purgeEnabled = getBool('purge_enabled', false)
  const compactEnabled = getBool('compact_enabled', false)
  const status = statusQuery.data?.data

  const formatBytes = (bytes: number) => {
    if (bytes >= 1_073_741_824) return `${(bytes / 1_073_741_824).toFixed(2)} GB`
    if (bytes >= 1_048_576) return `${(bytes / 1_048_576).toFixed(1)} MB`
    if (bytes >= 1024) return `${(bytes / 1024).toFixed(0)} KB`
    return `${bytes} B`
  }

  return (
    <div className="config-section-stack">

      {/* ═══ Header ═══ */}
      <div style={{ marginBottom: 4, marginTop: 8 }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 8, padding: '0 4px' }}>
          <span style={{ fontSize: 18 }}>🧹</span>
          <span style={{ color: '#e2e8f0', fontWeight: 600, fontSize: 15 }}>House Keeping</span>
          {status && (
            <span style={{ color: status.running ? '#22c55e' : '#ef4444', fontSize: 12, fontWeight: 500, marginLeft: 4 }}>
              {status.running ? '● Running' : '● Stopped'}
            </span>
          )}
        </div>
      </div>

      {/* ═══ All Background Workers ═══ */}
      {workersQuery.data?.data?.workers && (
        <ConfigPanelCard
          title="⚙️ All Background Workers"
          subtitle={`${workersQuery.data.data.total} workers tracked across the system`}
          accent="blue"
        >
          <div style={{ display: 'grid', gap: 6, fontSize: 13 }}>
            {workersQuery.data.data.workers.map((w) => (
              <div key={w.name} style={{ display: 'flex', alignItems: 'center', gap: 8, padding: '4px 0', borderBottom: '1px solid rgba(255,255,255,0.04)' }}>
                <span style={{ fontSize: 15, width: 24, textAlign: 'center' }}>{w.icon}</span>
                <span style={{ color: '#e2e8f0', flex: 1 }}>{w.name}</span>
                {w.detail && <span style={{ color: '#64748b', fontSize: 11 }}>{w.detail}</span>}
                {w.toggleable && w.config_section && (
                  <span style={{ color: '#60a5fa', fontSize: 11, cursor: 'pointer' }} title={`Configure in ${w.config_section}`}>⚙️</span>
                )}
                <span style={{
                  color: w.running ? '#22c55e' : w.disabled_by_config ? '#f59e0b' : '#ef4444',
                  fontSize: 11, fontWeight: 600, minWidth: 55, textAlign: 'right',
                }}>
                  {w.running ? '● Running' : w.disabled_by_config ? '● Disabled' : '● Stopped'}
                </span>
              </div>
            ))}
          </div>
        </ConfigPanelCard>
      )}

      {/* ═══ Trade Record Purge ═══ */}
      <ConfigPanelCard
        title="🗑️ Trade Record Purge"
        subtitle={`Auto-clean pre-fill trade records that never resulted in a real broker order (${env} environment only)`}
        accent={purgeEnabled ? 'green' : 'slate'}
      >
        <ConfigToggleRow
          label="Enable Purge Job"
          help={`When ON, automatically deletes pre-fill trade records (scanner_signal, strategy_pass/fail, hunter_confirmed/rejected, option_selected, wealth_sized, buy_ready, buy_rejected, expired, failed) older than the retention period. Real trades (BUY_SUBMITTED and beyond) are NEVER purged. Only affects ${env} environment.`}
          checked={purgeEnabled}
          onChange={next => editor.updateDraft('purge_enabled', next)}
        />
        <ConfigRangeRow
          label="Retention Period"
          help="Delete pre-fill records older than this"
          min={1} max={72} step={1}
          value={getNum('purge_retention_hours', 24)}
          onChange={v => editor.updateDraft('purge_retention_hours', v)}
          display={`${getNum('purge_retention_hours', 24)} hrs`}
        />
        {status && (
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: '6px 16px', fontSize: 13, marginTop: 12, paddingTop: 12, borderTop: '1px solid rgba(255,255,255,0.06)' }}>
            <div><span style={{ color: '#64748b' }}>Last Purge:</span> <span style={{ color: '#e2e8f0' }}>{status.purge_last_run ? formatTimestamp(status.purge_last_run) : '—'}</span></div>
            <div><span style={{ color: '#64748b' }}>Purged Today:</span> <span style={{ color: '#e2e8f0' }}>{status.purge_records_today.toLocaleString()} records</span></div>
            <div><span style={{ color: '#64748b' }}>Total Rows:</span> <span style={{ color: '#e2e8f0' }}>{status.total_trade_rows.toLocaleString()}</span></div>
            <div><span style={{ color: '#64748b' }}>Real Trades:</span> <span style={{ color: '#22c55e' }}>{status.real_trade_rows.toLocaleString()}</span></div>
            <div style={{ gridColumn: '1 / -1' }}>
              <span style={{ color: '#64748b' }}>Pre-fill (Purgeable):</span> 
              <span style={{ color: '#f59e0b', fontWeight: 600, marginLeft: 6 }}>
                {(status.total_trade_rows - status.real_trade_rows).toLocaleString()} records
              </span>
              <span style={{ color: '#64748b', fontSize: 11, marginLeft: 8 }}>
                (never reached broker)
              </span>
            </div>
            <div style={{ gridColumn: '1 / -1', marginTop: 4, padding: '8px 12px', background: 'rgba(59, 130, 246, 0.1)', borderRadius: 4, border: '1px solid rgba(59, 130, 246, 0.2)', fontSize: 11, color: '#60a5fa' }}>
              ℹ️ Only purges {env} environment. Other environments are NOT affected.
            </div>
          </div>
        )}
        <div style={{ marginTop: 12, display: 'flex', gap: 8, alignItems: 'center' }}>
          <button
            className="btn btn-gold"
            style={{ fontSize: 12, flex: 1 }}
            onClick={() => {
              if (window.confirm(`Purge ALL pre-fill trade records from ${env} environment?\n\nThis will delete ${(status?.total_trade_rows ?? 0) - (status?.real_trade_rows ?? 0)} records that never reached the broker.\n\nReal trades (BUY_SUBMITTED and beyond) will NOT be affected.\n\nOther environments (${env === 'paper' ? 'live' : 'paper'}) are NOT affected.`)) {
                purgeMutation.mutateAsync()
                  .then((r) => {
                    const deleted = r?.data?.records_deleted ?? 0
                    showToast('ok', `✓ Purged ${deleted} pre-fill records from ${env}`)
                  })
                  .catch(() => showToast('err', 'Purge failed'))
              }
            }}
            disabled={purgeMutation.isPending}
          >
            {purgeMutation.isPending ? 'Purging...' : '🗑️ Purge Now'}
          </button>
          <span style={{ fontSize: 11, color: '#64748b' }}>
            {env} only
          </span>
        </div>
      </ConfigPanelCard>

      {/* ═══ Lifecycle Events Compaction ═══ */}
      <ConfigPanelCard
        title="🗜️ Lifecycle Events Compaction"
        subtitle={`Purge lifecycle event history for trades that never reached buy_submitted (${env} environment only)`}
        accent={compactEnabled ? 'green' : 'slate'}
      >
        <ConfigToggleRow
          label="Enable Compaction Job"
          help={`When ON, automatically deletes lifecycle events for trades that never resulted in a real broker order, plus orphaned events whose trade no longer exists. Only affects ${env} environment.`}
          checked={compactEnabled}
          onChange={next => editor.updateDraft('compact_enabled', next)}
        />
        <ConfigRangeRow
          label="Retention Period"
          help="Compact events for non-trades older than this"
          min={1} max={72} step={1}
          value={getNum('compact_retention_hours', 24)}
          onChange={v => editor.updateDraft('compact_retention_hours', v)}
          display={`${getNum('compact_retention_hours', 24)} hrs`}
        />
        {status && (
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: '6px 16px', fontSize: 13, marginTop: 12, paddingTop: 12, borderTop: '1px solid rgba(255,255,255,0.06)' }}>
            <div><span style={{ color: '#64748b' }}>Last Compaction:</span> <span style={{ color: '#e2e8f0' }}>{status.compact_last_run ? formatTimestamp(status.compact_last_run) : '—'}</span></div>
            <div><span style={{ color: '#64748b' }}>Compacted Today:</span> <span style={{ color: '#e2e8f0' }}>{status.compact_events_today.toLocaleString()} events</span></div>
            <div style={{ gridColumn: '1 / -1', marginTop: 4, padding: '8px 12px', background: 'rgba(59, 130, 246, 0.1)', borderRadius: 4, border: '1px solid rgba(59, 130, 246, 0.2)', fontSize: 11, color: '#60a5fa' }}>
              ℹ️ Only compacts {env} environment. Other environments are NOT affected.
            </div>
          </div>
        )}
        <div style={{ marginTop: 12, display: 'flex', gap: 8, alignItems: 'center' }}>
          <button
            className="btn btn-gold"
            style={{ fontSize: 12, flex: 1 }}
            onClick={() => {
              if (window.confirm(`Compact ALL lifecycle events for ${env} environment?\n\nThis removes event history for trades that never reached the broker.\n\nOther environments (${env === 'paper' ? 'live' : 'paper'}) are NOT affected.`)) {
                compactMutation.mutateAsync()
                  .then((r) => {
                    const deleted = r?.data?.events_deleted ?? 0
                    showToast('ok', `✓ Compacted ${deleted} events from ${env}`)
                  })
                  .catch(() => showToast('err', 'Compaction failed'))
              }
            }}
            disabled={compactMutation.isPending}
          >
            {compactMutation.isPending ? 'Compacting...' : '🗜️ Compact Now'}
          </button>
          <span style={{ fontSize: 11, color: '#64748b' }}>
            {env} only
          </span>
        </div>
      </ConfigPanelCard>

      {/* ═══ DB Size Monitor ═══ */}
      <ConfigPanelCard
        title="📊 DB Size Monitor"
        subtitle="Track database sizes and reclaim disk space"
        accent="blue"
      >
        <ConfigRangeRow
          label="Alert Threshold"
          help="Alert when lifecycle DB exceeds this size"
          min={500} max={5120} step={100}
          value={getNum('alert_threshold_mb', 1024)}
          onChange={v => editor.updateDraft('alert_threshold_mb', v)}
          display={getNum('alert_threshold_mb', 1024) >= 1024 ? `${(getNum('alert_threshold_mb', 1024) / 1024).toFixed(1)} GB` : `${getNum('alert_threshold_mb', 1024)} MB`}
        />
        {status && (
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: '6px 16px', fontSize: 13, marginTop: 12, paddingTop: 12, borderTop: '1px solid rgba(255,255,255,0.06)' }}>
            <div><span style={{ color: '#64748b' }}>Lifecycle DB:</span> <span style={{ color: status.lifecycle_db_size_bytes > status.alert_threshold_bytes ? '#ef4444' : '#e2e8f0' }}>{formatBytes(status.lifecycle_db_size_bytes)}</span></div>
            <div><span style={{ color: '#64748b' }}>Config DB:</span> <span style={{ color: '#e2e8f0' }}>{formatBytes(status.config_db_size_bytes)}</span></div>
            <div><span style={{ color: '#64748b' }}>Last Vacuum:</span> <span style={{ color: '#e2e8f0' }}>{status.last_vacuum_time ? formatTimestamp(status.last_vacuum_time) : '—'}</span></div>
            <div><span style={{ color: '#64748b' }}>Threshold:</span> <span style={{ color: '#e2e8f0' }}>{formatBytes(status.alert_threshold_bytes)}</span></div>
            <div><span style={{ color: '#64748b' }}>Snapshots Cleaned:</span> <span style={{ color: '#e2e8f0' }}>{status.snapshots_purged_today.toLocaleString()} today</span></div>
          </div>
        )}
        {status && status.last_error && (
          <div style={{ marginTop: 8, padding: '8px 12px', background: 'rgba(239, 68, 68, 0.1)', borderRadius: 6, border: '1px solid rgba(239, 68, 68, 0.2)', fontSize: 12, color: '#f87171' }}>
            ⚠️ {status.last_error}
          </div>
        )}
        <div style={{ marginTop: 12 }}>
          <button
            className="btn btn-gold"
            style={{ fontSize: 12 }}
            onClick={() => {
              if (window.confirm('Run VACUUM on the lifecycle DB?\n\nThis reclaims disk space after purging records. It may take a few seconds and will briefly lock the database.\n\nRecommended after large purge operations.')) {
                vacuumMutation.mutateAsync()
                  .then(() => showToast('ok', '✓ VACUUM completed - disk space reclaimed'))
                  .catch(() => showToast('err', 'VACUUM failed'))
              }
            }}
            disabled={vacuumMutation.isPending}
          >
            {vacuumMutation.isPending ? 'Running VACUUM...' : '🔧 VACUUM Database'}
          </button>
        </div>
      </ConfigPanelCard>

      <LegacySaveArea isDirty={editor.isDirty} onSave={editor.save} disabled={editor.saveMutation.isPending} pending={editor.saveMutation.isPending} />

      {/* ═══ System Hygiene (Automated Cleanup) ═══ */}
      <SystemHygieneCard showToast={showToast} />

      {/* ═══ Purge Log Files ═══ */}
      <ConfigPanelCard
        title="📋 Purge Log Files"
        subtitle="Clear all .log files in the logs/ directory (truncates files, keeps handles open)"
        accent="slate"
      >
        <div style={{ fontSize: 13, color: '#94a3b8', marginBottom: 12 }}>
          Clears: <code style={{ color: '#e2e8f0', background: 'rgba(255,255,255,0.05)', padding: '1px 5px', borderRadius: 3 }}>main.log, scanners.log, HealthInfo.log, trade_auditor.log, frontend.log</code> and all other <code style={{ color: '#e2e8f0', background: 'rgba(255,255,255,0.05)', padding: '1px 5px', borderRadius: 3 }}>*.log</code> files.
        </div>
        {purgeLogsMutation.data?.data?.files_cleared && purgeLogsMutation.data.data.files_cleared.length > 0 && (
          <div style={{ marginBottom: 10, padding: '8px 12px', background: 'rgba(34,197,94,0.08)', border: '1px solid rgba(34,197,94,0.2)', borderRadius: 4, fontSize: 12, color: '#86efac' }}>
            ✓ Cleared {purgeLogsMutation.data.data.file_count} file(s): {purgeLogsMutation.data.data.files_cleared.join(', ')}
          </div>
        )}
        {purgeLogsMutation.data?.data?.errors && purgeLogsMutation.data.data.errors.length > 0 && (
          <div style={{ marginBottom: 10, padding: '8px 12px', background: 'rgba(239,68,68,0.08)', border: '1px solid rgba(239,68,68,0.2)', borderRadius: 4, fontSize: 12, color: '#fca5a5' }}>
            ⚠️ Errors: {purgeLogsMutation.data.data.errors.join('; ')}
          </div>
        )}
        <button
          className="btn btn-gold"
          style={{ fontSize: 12 }}
          disabled={purgeLogsMutation.isPending}
          onClick={() => {
            if (window.confirm('Clear all .log files in logs/?\n\nThis wipes main.log, scanners.log, trade_auditor.log and all other *.log files. The system keeps running — log handles stay open.')) {
              purgeLogsMutation.mutateAsync()
                .then((r) => showToast('ok', `✓ Cleared ${r?.data?.file_count ?? 0} log file(s)`))
                .catch(() => showToast('err', 'Log purge failed'))
            }
          }}
        >
          {purgeLogsMutation.isPending ? 'Clearing...' : '🗑️ Purge Log Files'}
        </button>
      </ConfigPanelCard>

      {/* ═══ Delete Trades ═══ */}
      <ConfigPanelCard
        title="❌ Delete Trades"
        subtitle="Permanently remove trades from all databases (lifecycle DB + wealth DB)"
        accent="slate"
      >
        <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
          <div>
            <label style={{ display: 'block', color: '#94a3b8', fontSize: 12, marginBottom: 4 }}>
              Trade IDs <span style={{ color: '#64748b' }}>(comma-separated, e.g. S42821,S82164)</span>
            </label>
            <input
              type="text"
              value={deleteTradeIds}
              onChange={e => setDeleteTradeIds(e.target.value)}
              placeholder="S42821,S82164,S39543"
              style={{
                width: '100%', boxSizing: 'border-box',
                background: 'rgba(255,255,255,0.05)', border: '1px solid rgba(255,255,255,0.12)',
                borderRadius: 4, color: '#e2e8f0', padding: '6px 10px', fontSize: 13,
              }}
            />
          </div>
          <div>
            <label style={{ display: 'block', color: '#94a3b8', fontSize: 12, marginBottom: 4 }}>Environment</label>
            <div style={{ display: 'flex', gap: 8 }}>
              {(['paper', 'live'] as const).map(e => (
                <button
                  key={e}
                  onClick={() => setDeleteTradeEnv(e)}
                  style={{
                    flex: 1, padding: '5px 0', fontSize: 12, borderRadius: 4, cursor: 'pointer', fontWeight: 600,
                    background: deleteTradeEnv === e ? (e === 'live' ? 'rgba(239,68,68,0.2)' : 'rgba(59,130,246,0.2)') : 'rgba(255,255,255,0.04)',
                    border: `1px solid ${deleteTradeEnv === e ? (e === 'live' ? 'rgba(239,68,68,0.5)' : 'rgba(59,130,246,0.5)') : 'rgba(255,255,255,0.1)'}`,
                    color: deleteTradeEnv === e ? (e === 'live' ? '#fca5a5' : '#93c5fd') : '#94a3b8',
                  }}
                >
                  {e === 'live' ? '🔴 live' : '🔵 paper'}
                </button>
              ))}
            </div>
          </div>
          {deleteTradeOutput && (
            <div style={{ padding: '8px 10px', background: 'rgba(0,0,0,0.3)', borderRadius: 4, border: '1px solid rgba(255,255,255,0.08)', fontSize: 11, color: '#94a3b8', fontFamily: 'monospace', whiteSpace: 'pre-wrap', maxHeight: 200, overflowY: 'auto' }}>
              {deleteTradeOutput}
            </div>
          )}
          <button
            className="btn btn-gold"
            style={{ fontSize: 12 }}
            disabled={deleteTradesMutation.isPending || !deleteTradeIds.trim()}
            onClick={async () => {
              const ids = deleteTradeIds.trim()
              if (!ids) return
              if (!window.confirm(`Permanently delete trade(s): ${ids}\n\nThis removes all records from lifecycle DB and wealth DB.\nThis CANNOT be undone.`)) return

              setDeleteTradeOutput(null)
              // Try the selected environment first, then the other one
              // so the user doesn't need to know which env a trade belongs to
              const envOrder = deleteTradeEnv === 'paper' ? ['paper', 'live'] : ['live', 'paper']
              let totalDeleted = 0
              const allLines: string[] = []

              for (const env of envOrder) {
                try {
                  const r = await deleteTradesMutation.mutateAsync({ trade_ids: ids, environment: env })
                  const d = r?.data
                  const deleted = d?.total_deleted ?? 0
                  totalDeleted += deleted
                  if (d?.results) {
                    for (const res of d.results) {
                      if (res.status === 'deleted') {
                        allLines.push(`✓ ${res.trade_id} — deleted (${env})`)
                      }
                      // Don't show "not_found" for the fallback env attempt
                    }
                  }
                  // If all found in first env, skip second
                  if (deleted === ids.split(',').filter(Boolean).length) break
                } catch { /* continue to next env */ }
              }

              if (totalDeleted > 0) {
                setDeleteTradeOutput(allLines.join('\n'))
                showToast('ok', `✓ Deleted ${totalDeleted} trade(s)`)
                setDeleteTradeIds('')
              } else {
                setDeleteTradeOutput(`⚠ Trade(s) not found in either environment — may already be deleted`)
                showToast('ok', `Trade(s) not found — may already be deleted`)
                setDeleteTradeIds('')
              }
            }}
          >
            {deleteTradesMutation.isPending ? 'Deleting...' : '❌ Delete Trades'}
          </button>
        </div>
      </ConfigPanelCard>

      {/* ═══ Adjust P&L % ═══ */}
      <ConfigPanelCard
        title="📊 Adjust Trade P&L Percentages"
        subtitle="Set closed trades in an environment to a fixed P&L percentage (loss or profit)"
        accent="slate"
      >
        <div style={{ fontSize: 12, color: '#64748b', marginBottom: 10, padding: '6px 10px', background: 'rgba(245,158,11,0.06)', border: '1px solid rgba(245,158,11,0.15)', borderRadius: 4 }}>
          ⚠️ This rewrites <code style={{ color: '#fcd34d' }}>exit_price</code>, <code style={{ color: '#fcd34d' }}>realized_pnl</code>, and <code style={{ color: '#fcd34d' }}>realized_pnl_pct</code> for every closed trade. Use for paper calibration only.
        </div>
        <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
          <div>
            <label style={{ display: 'block', color: '#94a3b8', fontSize: 12, marginBottom: 4 }}>Environment</label>
            <div style={{ display: 'flex', gap: 8 }}>
              {(['paper', 'live'] as const).map(e => (
                <button
                  key={e}
                  onClick={() => setAdjustEnv(e)}
                  style={{
                    flex: 1, padding: '5px 0', fontSize: 12, borderRadius: 4, cursor: 'pointer', fontWeight: 600,
                    background: adjustEnv === e ? (e === 'live' ? 'rgba(239,68,68,0.2)' : 'rgba(59,130,246,0.2)') : 'rgba(255,255,255,0.04)',
                    border: `1px solid ${adjustEnv === e ? (e === 'live' ? 'rgba(239,68,68,0.5)' : 'rgba(59,130,246,0.5)') : 'rgba(255,255,255,0.1)'}`,
                    color: adjustEnv === e ? (e === 'live' ? '#fca5a5' : '#93c5fd') : '#94a3b8',
                  }}
                >
                  {e === 'live' ? '🔴 live' : '🔵 paper'}
                </button>
              ))}
            </div>
          </div>
          <div>
            <label style={{ display: 'block', color: '#94a3b8', fontSize: 12, marginBottom: 4 }}>
              Target P&L %{' '}
              <span style={{ color: '#64748b' }}>
                (positive = loss e.g. <code>5.4</code> → <span style={{color:'#f87171'}}>-5.4%</span> · negative = profit e.g. <code>-8</code> → <span style={{color:'#4ade80'}}>+8%</span>)
              </span>
            </label>
            <input
              type="number"
              min="-100"
              max="100"
              step="0.1"
              value={adjustPct}
              onChange={e => setAdjustPct(e.target.value)}
              placeholder="e.g. 5.4 for -5.4% loss · -8 for +8% profit"
              style={{
                width: '100%', boxSizing: 'border-box',
                background: 'rgba(255,255,255,0.05)', border: '1px solid rgba(255,255,255,0.12)',
                borderRadius: 4, color: '#e2e8f0', padding: '6px 10px', fontSize: 13,
              }}
            />
          </div>
          {adjustLossesMutation.data?.data && (
            <div style={{ padding: '8px 12px', background: 'rgba(34,197,94,0.08)', border: '1px solid rgba(34,197,94,0.2)', borderRadius: 4, fontSize: 12, color: '#86efac' }}>
              ✓ {adjustLossesMutation.data.data.message || `Adjusted ${adjustLossesMutation.data.data.adjusted} trade(s) to ${adjustLossesMutation.data.data.target_pct}%`}
              {adjustLossesMutation.data.data.skipped > 0 && (
                <span style={{ color: '#fcd34d', marginLeft: 8 }}>(skipped {adjustLossesMutation.data.data.skipped})</span>
              )}
            </div>
          )}
          <button
            className="btn btn-gold"
            style={{ fontSize: 12 }}
            disabled={adjustLossesMutation.isPending || !adjustPct}
            onClick={() => {
              const pct = parseFloat(adjustPct)
              if (isNaN(pct) || pct === 0) { showToast('err', 'Enter a non-zero percentage'); return }
              const isLoss = pct > 0
              const displayPct = isLoss ? `-${pct}%` : `+${Math.abs(pct)}%`
              const label = isLoss ? 'loss' : 'profit'
              if (window.confirm(`Set ALL closed ${label} trades in '${adjustEnv}' to exactly ${displayPct}?\n\nThis updates exit_price, realized_pnl, and realized_pnl_pct.\n\nThis CANNOT be undone.`)) {
                adjustLossesMutation.mutateAsync({ environment: adjustEnv, loss_pct: pct })
                  .then((r) => showToast('ok', `✓ Adjusted ${r?.data?.adjusted ?? 0} trade(s) to ${displayPct}`))
                  .catch(() => showToast('err', 'Adjust P&L failed'))
              }
            }}
          >
            {adjustLossesMutation.isPending ? 'Adjusting...' : (() => {
              const pct = parseFloat(adjustPct || '0')
              if (!pct) return '📊 Adjust P&L'
              return pct > 0 ? `📉 Adjust to -${pct}%` : `📈 Adjust to +${Math.abs(pct)}%`
            })()}
          </button>
        </div>
      </ConfigPanelCard>

      {/* ═══ System Health Monitor ═══ */}
      <SystemHealthCard />

      {/* ═══ Log Rotation & Cleanup ═══ */}
      <LogMaintenanceCard showToast={showToast} />

      {/* ═══ VACUUM Market Data DB ═══ */}
      <VacuumMarketDataCard showToast={showToast} />

      {/* ═══ Clean Artifacts + VACUUM Runtime + GC ═══ */}
      <SystemMaintenanceCard showToast={showToast} />

    </div>
  )
}

// ═══════════════════════════════════════════════════════════════════
// SYSTEM HEALTH & LOG MAINTENANCE CARDS
// ═══════════════════════════════════════════════════════════════════

function SystemHealthCard() {
  const healthQuery = useSystemHealth()
  const data = healthQuery.data?.data

  if (healthQuery.isLoading) return <ConfigPanelCard title="🖥️ System Health" subtitle="Loading..." accent="blue"><div /></ConfigPanelCard>

  return (
    <ConfigPanelCard
      title="🖥️ System Health Monitor"
      subtitle="Real-time process metrics — memory, threads, GC, disk usage"
      accent="blue"
    >
      {data ? (
        <div style={{ display: 'grid', gap: 12 }}>
          {/* Memory & Process */}
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr 1fr', gap: '6px 16px', fontSize: 13 }}>
            <div><span style={{ color: '#64748b' }}>Memory:</span> <span style={{ color: data.memory.memory_status === 'critical' ? '#ef4444' : data.memory.memory_status === 'warning' ? '#f59e0b' : '#22c55e', fontWeight: 600 }} title={data.memory.memory_source === 'phys_footprint' ? `Physical footprint (RSS ${data.memory.rss_mb} MB)` : 'RSS'}>{data.memory.memory_mb ?? data.memory.rss_mb} MB</span></div>
            <div><span style={{ color: '#64748b' }}>Threads:</span> <span style={{ color: data.threads.total > 100 ? '#f59e0b' : '#e2e8f0', fontWeight: 600 }}>{data.threads.total}</span></div>
            <div><span style={{ color: '#64748b' }}>Uptime:</span> <span style={{ color: '#e2e8f0' }}>{data.uptime}</span></div>
          </div>

          {/* Thread breakdown */}
          <div style={{ padding: '8px 12px', background: 'rgba(255,255,255,0.02)', borderRadius: 6, border: '1px solid rgba(255,255,255,0.06)' }}>
            <div style={{ fontSize: 11, color: '#64748b', marginBottom: 6 }}>Thread Groups</div>
            <div style={{ display: 'flex', flexWrap: 'wrap', gap: '4px 10px', fontSize: 12 }}>
              {Object.entries(data.threads.by_prefix).slice(0, 12).map(([name, count]) => (
                <span key={name} style={{ color: '#94a3b8' }}>
                  <span style={{ color: '#e2e8f0' }}>{name}</span>: {count}
                </span>
              ))}
            </div>
          </div>

          {/* Disk usage */}
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr 1fr', gap: '6px 16px', fontSize: 13 }}>
            <div><span style={{ color: '#64748b' }}>Logs:</span> <span style={{ color: data.disk.logs_mb > 500 ? '#ef4444' : data.disk.logs_mb > 200 ? '#f59e0b' : '#e2e8f0', fontWeight: 600 }}>{data.disk.logs_mb} MB</span></div>
            <div><span style={{ color: '#64748b' }}>Runtime DBs:</span> <span style={{ color: '#e2e8f0' }}>{data.disk.runtime_db_mb} MB</span></div>
            <div><span style={{ color: '#64748b' }}>History DB:</span> <span style={{ color: '#e2e8f0' }}>{data.disk.history_db_mb} MB</span></div>
          </div>

          {/* GC stats */}
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr 1fr', gap: '6px 16px', fontSize: 12, padding: '8px 12px', background: 'rgba(255,255,255,0.02)', borderRadius: 6, border: '1px solid rgba(255,255,255,0.06)' }}>
            <div style={{ gridColumn: '1 / -1', fontSize: 11, color: '#64748b', marginBottom: 2 }}>Garbage Collector</div>
            {data.gc.collections.map((g) => (
              <div key={g.gen}>
                <span style={{ color: '#64748b' }}>Gen{g.gen}:</span>{' '}
                <span style={{ color: '#e2e8f0' }}>{g.collections} runs</span>{' '}
                <span style={{ color: '#94a3b8' }}>({g.collected} collected)</span>
              </div>
            ))}
          </div>

          {/* Top log files */}
          {data.log_files.length > 0 && (
            <div style={{ padding: '8px 12px', background: 'rgba(255,255,255,0.02)', borderRadius: 6, border: '1px solid rgba(255,255,255,0.06)' }}>
              <div style={{ fontSize: 11, color: '#64748b', marginBottom: 6 }}>Log Files (top {Math.min(data.log_files.length, 8)})</div>
              <div style={{ display: 'grid', gap: 3, fontSize: 12 }}>
                {data.log_files.slice(0, 8).map((lf) => (
                  <div key={lf.name} style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                    <span style={{ color: '#e2e8f0', fontFamily: 'monospace', fontSize: 11 }}>{lf.name}</span>
                    <span style={{ color: lf.size_mb > 50 ? '#ef4444' : lf.size_mb > 10 ? '#f59e0b' : '#94a3b8', fontSize: 11 }}>
                      {lf.size_mb} MB · {lf.age_days}d ago
                    </span>
                  </div>
                ))}
              </div>
            </div>
          )}
        </div>
      ) : (
        <div style={{ color: '#64748b', fontSize: 13 }}>Unable to load system health data</div>
      )}
    </ConfigPanelCard>
  )
}

function LogMaintenanceCard({ showToast }: { showToast: (type: 'ok' | 'err', msg: string) => void }) {
  const cleanupMutation = useCleanupOldLogs()
  const rotationMutation = useSetupLogRotation()
  const [maxAgeDays, setMaxAgeDays] = React.useState(7)

  return (
    <ConfigPanelCard
      title="📋 Log Rotation & Cleanup"
      subtitle="Auto-rotate logs to prevent unbounded growth + clean old simulation logs"
      accent="green"
    >
      {/* Log Rotation */}
      <div style={{ marginBottom: 16 }}>
        <div style={{ fontSize: 13, color: '#e2e8f0', fontWeight: 600, marginBottom: 6 }}>🔄 Log Rotation</div>
        <div style={{ fontSize: 12, color: '#94a3b8', marginBottom: 10 }}>
          Enables RotatingFileHandler: 10 MB max per file × 5 backups = 50 MB total cap.
          Prevents main.log from growing to 100+ MB.
        </div>
        {rotationMutation.data?.data && (
          <div style={{ marginBottom: 8, padding: '6px 10px', background: 'rgba(34,197,94,0.08)', border: '1px solid rgba(34,197,94,0.2)', borderRadius: 4, fontSize: 12, color: '#86efac' }}>
            ✓ {rotationMutation.data.data.message}
          </div>
        )}
        <button
          className="btn btn-gold"
          style={{ fontSize: 12 }}
          disabled={rotationMutation.isPending}
          onClick={() => {
            rotationMutation.mutateAsync()
              .then((r) => showToast('ok', `✓ ${r?.data?.message ?? 'Log rotation enabled'}`))
              .catch(() => showToast('err', 'Failed to enable log rotation'))
          }}
        >
          {rotationMutation.isPending ? 'Enabling...' : '🔄 Enable Log Rotation'}
        </button>
      </div>

      {/* Old Log Cleanup */}
      <div style={{ borderTop: '1px solid rgba(255,255,255,0.06)', paddingTop: 14 }}>
        <div style={{ fontSize: 13, color: '#e2e8f0', fontWeight: 600, marginBottom: 6 }}>🗑️ Cleanup Old Logs</div>
        <div style={{ fontSize: 12, color: '#94a3b8', marginBottom: 10 }}>
          Deletes simulation/debug log files older than the specified age.
          <code style={{ color: '#fcd34d', marginLeft: 4 }}>main.log</code> is never deleted (use "Purge Log Files" to truncate it).
        </div>
        <div style={{ display: 'flex', gap: 10, alignItems: 'center', marginBottom: 10 }}>
          <label style={{ fontSize: 12, color: '#94a3b8' }}>Older than:</label>
          <input
            type="number"
            min={1}
            max={90}
            value={maxAgeDays}
            onChange={e => setMaxAgeDays(parseInt(e.target.value) || 7)}
            style={{
              width: 60, background: 'rgba(255,255,255,0.05)', border: '1px solid rgba(255,255,255,0.12)',
              borderRadius: 4, color: '#e2e8f0', padding: '4px 8px', fontSize: 13, textAlign: 'center',
            }}
          />
          <span style={{ fontSize: 12, color: '#94a3b8' }}>days</span>
        </div>
        {cleanupMutation.data?.data && cleanupMutation.data.data.count > 0 && (
          <div style={{ marginBottom: 8, padding: '6px 10px', background: 'rgba(34,197,94,0.08)', border: '1px solid rgba(34,197,94,0.2)', borderRadius: 4, fontSize: 12, color: '#86efac' }}>
            ✓ Deleted {cleanupMutation.data.data.count} file(s), freed {cleanupMutation.data.data.freed_mb} MB
          </div>
        )}
        <button
          className="btn btn-gold"
          style={{ fontSize: 12 }}
          disabled={cleanupMutation.isPending}
          onClick={() => {
            if (window.confirm(`Delete all .log files older than ${maxAgeDays} days?\n\nmain.log will NOT be deleted.\nThis cannot be undone.`)) {
              cleanupMutation.mutateAsync({ max_age_days: maxAgeDays })
                .then((r) => showToast('ok', `✓ Cleaned ${r?.data?.count ?? 0} files, freed ${r?.data?.freed_mb ?? 0} MB`))
                .catch(() => showToast('err', 'Cleanup failed'))
            }
          }}
        >
          {cleanupMutation.isPending ? 'Cleaning...' : `🗑️ Delete Logs > ${maxAgeDays} Days`}
        </button>
      </div>
    </ConfigPanelCard>
  )
}

function VacuumMarketDataCard({ showToast }: { showToast: (type: 'ok' | 'err', msg: string) => void }) {
  const vacuumMutation = useVacuumMarketData()

  return (
    <ConfigPanelCard
      title="🗄️ VACUUM Market Data DB"
      subtitle="Defragment the 414 MB backtesting database for faster sequential reads"
      accent="slate"
    >
      <div style={{ fontSize: 12, color: '#94a3b8', marginBottom: 12 }}>
        Rewrites <code style={{ color: '#e2e8f0', background: 'rgba(255,255,255,0.05)', padding: '1px 5px', borderRadius: 3 }}>data/history/market_data.db</code> into
        a contiguous file. Improves backtest read performance. Takes 10-30 seconds.
      </div>
      {vacuumMutation.data?.data?.success && (
        <div style={{ marginBottom: 10, padding: '8px 12px', background: 'rgba(34,197,94,0.08)', border: '1px solid rgba(34,197,94,0.2)', borderRadius: 4, fontSize: 12, color: '#86efac' }}>
          ✓ VACUUM complete in {vacuumMutation.data.data.elapsed_seconds}s — freed {vacuumMutation.data.data.freed_mb} MB
          ({vacuumMutation.data.data.size_before_mb} MB → {vacuumMutation.data.data.size_after_mb} MB)
        </div>
      )}
      <button
        className="btn btn-gold"
        style={{ fontSize: 12 }}
        disabled={vacuumMutation.isPending}
        onClick={() => {
          if (window.confirm('Run VACUUM on market_data.db?\n\nThis defragments the backtesting database. It may take 10-30 seconds and will briefly lock the DB.\n\nBacktests should not be running during this operation.')) {
            vacuumMutation.mutateAsync()
              .then((r) => {
                if (r?.data?.success) {
                  showToast('ok', `✓ VACUUM done: freed ${r.data.freed_mb} MB in ${r.data.elapsed_seconds}s`)
                } else {
                  showToast('err', r?.data?.reason ?? 'VACUUM failed')
                }
              })
              .catch(() => showToast('err', 'VACUUM failed'))
          }
        }}
      >
        {vacuumMutation.isPending ? 'Running VACUUM...' : '🗄️ VACUUM Market Data'}
      </button>
    </ConfigPanelCard>
  )
}

function SystemMaintenanceCard({ showToast }: { showToast: (type: 'ok' | 'err', msg: string) => void }) {
  const cleanMutation = useCleanArtifacts()
  const vacuumRtMutation = useVacuumRuntimeDbs()
  const gcMutation = useGcCollect()

  return (
    <ConfigPanelCard
      title="🧹 System Maintenance"
      subtitle="Clean artifacts, compact databases, reclaim memory"
      accent="slate"
    >
      <div style={{ display: 'flex', flexWrap: 'wrap', gap: 8, marginBottom: 10 }}>
        <button
          className="btn btn-neutral"
          style={{ fontSize: 12 }}
          disabled={cleanMutation.isPending}
          onClick={() => {
            cleanMutation.mutateAsync()
              .then((r) => {
                const d = r?.data
                showToast('ok', `✓ Cleaned: ${d?.pycache_dirs ?? 0} pycache, ${d?.old_db_backups ?? 0} old backups — freed ${d?.freed_mb ?? 0} MB`)
              })
              .catch(() => showToast('err', 'Clean failed'))
          }}
        >
          {cleanMutation.isPending ? '⏳ Cleaning...' : '🧹 Clean Artifacts'}
        </button>

        <button
          className="btn btn-neutral"
          style={{ fontSize: 12 }}
          disabled={vacuumRtMutation.isPending}
          onClick={() => {
            vacuumRtMutation.mutateAsync()
              .then((r) => {
                showToast('ok', `✓ VACUUM done — freed ${r?.data?.total_freed_mb ?? 0} MB across runtime DBs`)
              })
              .catch(() => showToast('err', 'VACUUM failed'))
          }}
        >
          {vacuumRtMutation.isPending ? '⏳ Running...' : '🔧 VACUUM Runtime DBs'}
        </button>

        <button
          className="btn btn-neutral"
          style={{ fontSize: 12 }}
          disabled={gcMutation.isPending}
          onClick={() => {
            gcMutation.mutateAsync()
              .then((r) => {
                const d = r?.data
                showToast('ok', `✓ GC: collected ${d?.collected_objects ?? 0} objects, RSS ${d?.rss_before_mb ?? 0} → ${d?.rss_after_mb ?? 0} MB (freed ${d?.freed_mb ?? 0} MB)`)
              })
              .catch(() => showToast('err', 'GC failed'))
          }}
        >
          {gcMutation.isPending ? '⏳ Collecting...' : '♻️ Force GC'}
        </button>
      </div>

      <div style={{ fontSize: 11, color: '#64748b', lineHeight: 1.5 }}>
        <b>Clean Artifacts:</b> Removes __pycache__, .DS_Store, old DB backups, stale .tmp files<br/>
        <b>VACUUM Runtime:</b> Compacts config.db + runtime.db — reclaims space after trade deletions<br/>
        <b>Force GC:</b> Triggers Python garbage collection — reclaims memory immediately
      </div>
    </ConfigPanelCard>
  )
}

function SymbolsConfigSection({ env }: ConfigSectionProps) {
  return (
    <div className="config-section-stack">
      <InstrumentRegistryPanel />
    </div>
  )
}

// ═══════════════════════════════════════════════════════════════════════════════
// SPREAD SHIELDS CONFIG SECTION
// ═══════════════════════════════════════════════════════════════════════════════
// SPREAD ENGINE CONFIG SECTION (Global spread-specific settings only)
// ═══════════════════════════════════════════════════════════════════════════════
// ═══════════════════════════════════════════════════════════════════════════════
// OPTION STRIKE SCANNER SECTION
// ═══════════════════════════════════════════════════════════════════════════════

const OSS_INSTRUMENTS = ['ACTIVE', 'SPX', 'ES', 'NQ', 'SPY', 'QQQ'] as const
const OSS_DIRECTIONS  = ['BOTH', 'CALL', 'PUT'] as const
const OSS_TIMEFRAMES  = [{ value: 120, label: '2 minutes (default)' }, { value: 300, label: '5 minutes' }] as const

// ─────────────────────────────────────────────────────────────────────────────
// OSS CARD — flat single-panel design, all conditions visible at once
// No tabs, no sections A/B/C, no wizard. Toggle what you want, configure inline.
// ─────────────────────────────────────────────────────────────────────────────

/** Tiny inline row: label on left, control(s) on right */
function OSSRow({ label, hint, children }: { label: string; hint?: string; children: React.ReactNode }) {
  return (
    <div style={{ display: 'flex', alignItems: 'center', gap: 8, padding: '4px 0', borderBottom: '1px solid rgba(255,255,255,0.03)' }}>
      <div style={{ flex: '0 0 180px' }}>
        <div style={{ fontSize: 10, color: '#94a3b8', fontWeight: 600 }}>{label}</div>
        {hint && <div style={{ fontSize: 8, color: '#475569', lineHeight: 1.3, marginTop: 1 }}>{hint}</div>}
      </div>
      <div style={{ flex: 1, display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>{children}</div>
    </div>
  )
}

/** Group divider */
function OSSGroup({ label, color, active }: { label: string; color: string; active?: boolean }) {
  return (
    <div style={{ display: 'flex', alignItems: 'center', gap: 8, padding: '8px 0 4px', marginTop: 6 }}>
      <div style={{ fontSize: 9, fontWeight: 800, letterSpacing: 0.6, textTransform: 'uppercase', color: active ? color : '#334155' }}>{label}</div>
      <div style={{ flex: 1, height: 1, background: active ? `${color}33` : '#1e293b' }} />
      {active && <div style={{ fontSize: 8, padding: '1px 5px', borderRadius: 3, background: `${color}15`, color, border: `1px solid ${color}33` }}>ON</div>}
    </div>
  )
}

function OSSCard({
  scanner, onSave, onDelete,
}: { scanner: OSSConfig; onSave: (id: string, data: Partial<OSSConfig>) => void; onDelete: (id: string) => void }) {
  const [draft, setDraft] = React.useState<Partial<OSSConfig>>({})
  const [confirmDel, setConfirmDel] = React.useState(false)
  const [expanded, setExpanded] = React.useState(false)  // collapsed by default — list is visible

  const get = <K extends keyof OSSConfig>(field: K, def: OSSConfig[K]): OSSConfig[K] =>
    (draft[field] !== undefined ? draft[field] : scanner[field]) ?? def

  const upd = (field: keyof OSSConfig, value: unknown) =>
    setDraft(d => ({ ...d, [field]: value }))

  const b = (f: keyof OSSConfig, def = false) => Boolean(get(f, def as OSSConfig[typeof f]))
  const n = (f: keyof OSSConfig, def: number) => Number(get(f, def as OSSConfig[typeof f]))
  const s = (f: keyof OSSConfig, def: string) => String(get(f, def as OSSConfig[typeof f]) ?? def)

  const vGet = (field: SharedVeeraRuleField) =>
    Boolean((draft as unknown as Record<string, unknown>)[field] ?? (scanner as unknown as Record<string, unknown>)[field] ?? false)
  const vGetFloat = (field: string) =>
    Number((draft as unknown as Record<string, unknown>)[field] ?? (scanner as unknown as Record<string, unknown>)[field] ?? 0)
  const vToggle = (field: Exclude<SharedVeeraRuleField, 'veera_rules_enabled'>, next: boolean) =>
    upd(field as keyof OSSConfig, next)
  const vFloat = (field: string, next: number) =>
    upd(field as keyof OSSConfig, next)

  const isDirty = Object.keys(draft).length > 0

  // Header chips
  const chips: string[] = []
  if (b('oss_ema_cross_enabled', true)) {
    chips.push(`${b('oss_ema_cross_live', true) ? '⚡' : ''}EMA${n('oss_ema_fast', 8)}/${n('oss_ema_slow', 21)}${b('oss_ema_cross_above', true) ? '↑' : '↓'}`)
  }
  if (s('oss_trigger_mode', 'ema_cross') === 'ema_cross_then_sma18_retest') {
    chips.push(`EMA${n('oss_cross_fast', 21)}/${n('oss_cross_slow', 50)} cross → SMA${n('oss_sma18_period', 18)} retest`)
  } else if (s('oss_trigger_mode', 'ema_cross') !== 'ema_cross') {
    chips.push(s('oss_trigger_mode', 'ema_cross'))
  }
  if (b('oss_moxy_enabled', false)) chips.push('Moxy')
  if (b('oss_ha_enabled', false))   chips.push(b('oss_ha_green', true) ? 'HA🟢' : 'HA🔴')
  if (b('oss_sma18_enabled', false)) chips.push(`SMA${n('oss_sma18_period', 18)}${b('oss_sma18_above', true) ? '↑' : '↓'}`)
  if (b('oss_price_ema_enabled', false)) {
    const emaChips: string[] = []
    if (b('oss_price_ema_8_enabled',  false)) emaChips.push(`P${b('oss_price_ema_8_above',  true) ? '>' : '<'}8`)
    if (b('oss_price_ema_21_enabled', false)) emaChips.push(`P${b('oss_price_ema_21_above', true) ? '>' : '<'}21`)
    if (b('oss_price_ema_50_enabled', false)) emaChips.push(`P${b('oss_price_ema_50_above', true) ? '>' : '<'}50`)
    if (b('oss_ema_align_8_vs_21_enabled',  false)) emaChips.push(`8${b('oss_ema_align_8_vs_21_above',  true) ? '>' : '<'}21`)
    if (b('oss_ema_align_8_vs_50_enabled',  false)) emaChips.push(`8${b('oss_ema_align_8_vs_50_above',  true) ? '>' : '<'}50`)
    if (b('oss_ema_align_21_vs_50_enabled', false)) emaChips.push(`21${b('oss_ema_align_21_vs_50_above', true) ? '>' : '<'}50`)
    if (emaChips.length) chips.push(emaChips.join(' '))
  }
  const vCount = VEERA_RULE_SPECS.filter(r => vGet(r.key)).length
  if (vCount > 0) chips.push(`+${vCount} Veera`)

  const enabled = b('enabled', true)

  // inline number input
  const Num = ({ field, def, min = 1, max = 500, w = 52 }: { field: keyof OSSConfig; def: number; min?: number; max?: number; w?: number }) => (
    <input type="number" min={min} max={max} value={n(field, def)}
      onChange={e => upd(field, Number(e.target.value))}
      style={{ width: w, padding: '2px 5px', borderRadius: 4, border: '1px solid #1e293b', background: '#0f172a', color: '#e2e8f0', fontSize: 11, fontFamily: 'monospace' }} />
  )
  // inline radio pill
  const Radio = ({ field, val, label, color }: { field: keyof OSSConfig; val: boolean; label: string; color: string }) => {
    const active = b(field, false) === val
    return (
      <label style={{ display: 'flex', alignItems: 'center', gap: 4, cursor: 'pointer', padding: '2px 8px', borderRadius: 4, border: `1px solid ${active ? color + '66' : '#1e293b'}`, background: active ? `${color}11` : 'transparent', fontSize: 10, userSelect: 'none' }}>
        <input type="radio" checked={active} onChange={() => upd(field, val)} style={{ margin: 0 }} />
        <span style={{ color: active ? color : '#64748b' }}>{label}</span>
      </label>
    )
  }

  return (
    <div style={{ borderRadius: 10, border: `1px solid ${enabled ? '#06b6d455' : '#1e293b'}`, background: enabled ? 'rgba(6,182,212,0.02)' : 'rgba(0,0,0,0.2)', overflow: 'hidden' }}>

      {/* ── Header — always visible, click to expand/collapse ───────────────── */}
      <div
        onClick={() => setExpanded(x => !x)}
        style={{ display: 'flex', alignItems: 'center', gap: 10, padding: '10px 14px', borderBottom: expanded ? '1px solid #1e293b' : 'none', cursor: 'pointer', userSelect: 'none', background: expanded ? 'rgba(6,182,212,0.03)' : 'transparent' }}
      >
        <span style={{ fontSize: 15 }}>📡</span>
        <div style={{ flex: 1, minWidth: 0 }}>
          <div style={{ fontSize: 12, fontWeight: 700, color: enabled ? '#e2e8f0' : '#475569', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
            {s('name', '') || s('scanner_id', '')}
          </div>
          <div style={{ fontSize: 9, color: '#475569' }}>
            {s('instrument', 'ACTIVE')} · {s('direction', 'BOTH')} · ${n('price_min', 2.5).toFixed(2)}–${n('price_max', 5).toFixed(2)} · {n('timeframe_seconds', 120) === 120 ? '2m' : '5m'}
          </div>
        </div>
        {chips.map(c => (
          <span key={c} style={{ fontSize: 8, padding: '1px 6px', borderRadius: 3, background: 'rgba(6,182,212,0.1)', color: '#67e8f9', border: '1px solid rgba(6,182,212,0.2)', fontWeight: 700, whiteSpace: 'nowrap' }}>{c}</span>
        ))}
        <label onClick={e => e.stopPropagation()} style={{ flexShrink: 0, display: 'flex', alignItems: 'center', gap: 4, cursor: 'pointer' }}>
          <input type="checkbox" checked={enabled} onChange={e => { upd('enabled', e.target.checked); onSave(scanner.scanner_id, { enabled: e.target.checked }) }} />
          <span style={{ fontSize: 9, color: enabled ? '#22c55e' : '#475569' }}>{enabled ? 'ON' : 'OFF'}</span>
        </label>
        <span style={{ fontSize: 10, color: '#475569', marginLeft: 4 }}>{expanded ? '▲' : '▼'}</span>
      </div>

      {/* ── Body — all conditions flat (only shown when expanded) ───────────── */}
      {expanded && <div style={{ padding: '12px 16px', display: 'flex', flexDirection: 'column', gap: 0 }}>

        {/* ── Identity & Price ────────────────────────────────── */}
        <OSSGroup label="Identity & Price Filter" color="#38bdf8" active />
        <OSSRow label="Name">
          <input value={s('name', '')} onChange={e => upd('name', e.target.value)} placeholder="Scanner name"
            style={{ flex: 1, padding: '4px 8px', borderRadius: 5, border: '1px solid #1e293b', background: '#0f172a', color: '#e2e8f0', fontSize: 11 }} />
        </OSSRow>
        <OSSRow label="Instrument / Direction">
          <select value={s('instrument', 'ACTIVE')} onChange={e => upd('instrument', e.target.value)}
            style={{ padding: '4px 8px', borderRadius: 5, border: '1px solid #1e293b', background: '#0f172a', color: '#e2e8f0', fontSize: 11 }}>
            {OSS_INSTRUMENTS.map(i => <option key={i} value={i}>{i}</option>)}
          </select>
          <select value={s('direction', 'BOTH')} onChange={e => upd('direction', e.target.value)}
            style={{ padding: '4px 8px', borderRadius: 5, border: '1px solid #1e293b', background: '#0f172a', color: '#e2e8f0', fontSize: 11 }}>
            {OSS_DIRECTIONS.map(d => <option key={d} value={d}>{d === 'BOTH' ? 'BOTH (C+P)' : d}</option>)}
          </select>
        </OSSRow>
        <OSSRow label="Option Price ($)" hint="Filter on option mid price">
          <span style={{ fontSize: 9, color: '#475569' }}>min</span>
          <Num field="price_min" def={2.5} min={0.1} max={100} w={60} />
          <span style={{ fontSize: 9, color: '#475569' }}>max</span>
          <Num field="price_max" def={5.0} min={0.1} max={100} w={60} />
        </OSSRow>
        <OSSRow label="Min Bars / Timeframe">
          <Num field="min_bars_required" def={50} min={10} max={300} w={60} />
          <span style={{ fontSize: 9, color: '#475569' }}>bars</span>
          <select value={n('timeframe_seconds', 120)} onChange={e => upd('timeframe_seconds', Number(e.target.value))}
            style={{ padding: '3px 8px', borderRadius: 4, border: '1px solid #1e293b', background: '#0f172a', color: '#e2e8f0', fontSize: 10 }}>
            {OSS_TIMEFRAMES.map(tf => <option key={tf.value} value={tf.value}>{tf.label}</option>)}
          </select>
        </OSSRow>

        {/* ── Option Chart Conditions ──────────────────────────── */}
        <OSSGroup label="📈 On Option Strike Chart" color="#f59e0b" active={b('oss_ema_cross_enabled', true) || b('oss_moxy_enabled', false) || b('oss_ha_enabled', false)} />

        {/* Trigger mode — what fires the scanner on the option chart */}
        <OSSRow label="Trigger mode" hint="What fires the scanner on the option chart. 'EMA crossover' is the plain fast/slow cross below.">
          <select value={s('oss_trigger_mode', 'ema_cross')} onChange={e => upd('oss_trigger_mode', e.target.value)}
            style={{ padding: '3px 8px', borderRadius: 4, border: '1px solid #1e293b', background: '#0f172a', color: '#e2e8f0', fontSize: 10 }}>
            <option value="ema_cross">EMA crossover (default)</option>
            <option value="ema_cross_then_sma18_retest">EMA cross, then retest under a rising SMA</option>
            <option value="ema8_cross_then_ema21_pullback">EMA8 cross, then first close under EMA21</option>
            <option value="ema50_pullback">EMA50 pullback (Moxy trend)</option>
            <option value="moxy_aggregate_zero_cross">Moxy aggregate zero cross</option>
          </select>
        </OSSRow>
        {s('oss_trigger_mode', 'ema_cross') === 'ema_cross_then_sma18_retest' && <>
          <OSSRow label="  Cross EMAs" hint="EMA (fast) must have crossed above EMA (slow) within the window">
            <span style={{ fontSize: 9, color: '#64748b' }}>Fast</span><Num field="oss_cross_fast" def={21} min={2} max={200} w={52} />
            <span style={{ fontSize: 9, color: '#64748b' }}>Slow</span><Num field="oss_cross_slow" def={50} min={3} max={500} w={52} />
            <span style={{ fontSize: 9, color: '#64748b' }}>within</span><Num field="oss_cross_window_bars" def={30} min={1} max={200} w={52} />
            <span style={{ fontSize: 9, color: '#64748b' }}>bars</span>
          </OSSRow>
          <OSSRow label="  Retest" hint="Close at/under the rising SMA (period below), at most this % above it. EMA (Fast EMA period above) must be over the fast cross EMA. Moxy momentum must be above zero.">
            <span style={{ fontSize: 9, color: '#64748b' }}>SMA</span><Num field="oss_sma18_period" def={18} min={2} max={200} w={52} />
            <span style={{ fontSize: 9, color: '#64748b' }}>max above %</span>
            <input type="number" min={0} max={20} step={0.5} value={n('oss_retest_max_above_pct', 0)}
              onChange={e => upd('oss_retest_max_above_pct', Number(e.target.value))}
              style={{ width: 52, padding: '2px 5px', borderRadius: 4, border: '1px solid #1e293b', background: '#0f172a', color: '#e2e8f0', fontSize: 11, fontFamily: 'monospace' }} />
          </OSSRow>
        </>}

        {/* EMA Crossover */}
        <OSSRow label="EMA Crossover" hint="Fires when fast EMA crosses slow EMA">
          <label style={{ display: 'flex', alignItems: 'center', gap: 4, cursor: 'pointer', fontSize: 10 }}>
            <input type="checkbox" checked={b('oss_ema_cross_enabled', true)} onChange={e => upd('oss_ema_cross_enabled', e.target.checked)} />
            <span style={{ color: b('oss_ema_cross_enabled', true) ? '#f59e0b' : '#475569' }}>Enable</span>
          </label>
        </OSSRow>
        {b('oss_ema_cross_enabled', true) && <>
          <OSSRow label="  Cross direction">
            <Radio field="oss_ema_cross_above" val={true}  label="↑ Above (bullish)" color="#22c55e" />
            <Radio field="oss_ema_cross_above" val={false} label="↓ Below (bearish)"  color="#ef4444" />
          </OSSRow>
          <OSSRow label="  Fast / Slow EMA periods">
            <span style={{ fontSize: 9, color: '#64748b' }}>Fast</span><Num field="oss_ema_fast" def={8} min={2} max={200} w={52} />
            <span style={{ fontSize: 9, color: '#64748b' }}>Slow</span><Num field="oss_ema_slow" def={21} min={2} max={500} w={52} />
          </OSSRow>
          <OSSRow label="  Trigger timing">
            <label style={{ display: 'flex', alignItems: 'center', gap: 4, cursor: 'pointer', fontSize: 10 }}>
              <input type="checkbox" checked={b('oss_ema_cross_live', true)} onChange={e => upd('oss_ema_cross_live', e.target.checked)} />
              <span style={{ color: b('oss_ema_cross_live', true) ? '#fbbf24' : '#64748b' }}>⚡ Live tick (instant, no wait for bar close)</span>
            </label>
          </OSSRow>
          <OSSRow label="  3rd EMA filter" hint="Optional: slow EMA must also be above/below a 3rd EMA">
            <label style={{ display: 'flex', alignItems: 'center', gap: 4, cursor: 'pointer', fontSize: 10 }}>
              <input type="checkbox" checked={b('oss_ema_third_enabled', false)} onChange={e => upd('oss_ema_third_enabled', e.target.checked)} />
              <span style={{ color: b('oss_ema_third_enabled', false) ? '#fbbf24' : '#475569' }}>Enable 3rd EMA</span>
            </label>
            {b('oss_ema_third_enabled', false) && <>
              <span style={{ fontSize: 9, color: '#64748b' }}>Period</span>
              <Num field="oss_ema_third" def={50} min={2} max={500} w={52} />
              <span style={{ fontSize: 8, color: '#475569' }}>(slow EMA must be {b('oss_ema_cross_above', true) ? 'above' : 'below'} this)</span>
            </>}
          </OSSRow>
        </>}

        {/* Option chart Moxy */}
        <OSSRow label="Moxy on option chart" hint="ATR-normalized MACD on option price bars">
          <label style={{ display: 'flex', alignItems: 'center', gap: 4, cursor: 'pointer', fontSize: 10 }}>
            <input type="checkbox" checked={b('oss_moxy_enabled', false)} onChange={e => upd('oss_moxy_enabled', e.target.checked)} />
            <span style={{ color: b('oss_moxy_enabled', false) ? '#00bcd4' : '#475569' }}>Enable</span>
          </label>
        </OSSRow>
        {b('oss_moxy_enabled', false) && <>
          <OSSRow label="  Fast vs Slow" hint="Direction of the momentum line relative to signal">
            <Radio field="oss_moxy_fast_dir" val={true}  label="Fast > Slow (bullish)" color="#00bcd4" />
            <Radio field="oss_moxy_fast_dir" val={false} label="Fast < Slow (bearish)" color="#f87171" />
          </OSSRow>
          <OSSRow label="  Zero line" hint="Enable check + direction">
            <label style={{ display: 'flex', alignItems: 'center', gap: 4, cursor: 'pointer', fontSize: 10 }}>
              <input type="checkbox" checked={b('oss_moxy_above_zero', false)} onChange={e => upd('oss_moxy_above_zero', e.target.checked)} />
              <span style={{ color: b('oss_moxy_above_zero', false) ? '#00bcd4' : '#475569' }}>Check zero line</span>
            </label>
            {b('oss_moxy_above_zero', false) && <>
              <Radio field="oss_moxy_zero_dir" val={true}  label="Above zero" color="#4ade80" />
              <Radio field="oss_moxy_zero_dir" val={false} label="Below zero" color="#f87171" />
            </>}
          </OSSRow>
          <OSSRow label="  Acceleration" hint="Enable check + direction of histogram">
            <label style={{ display: 'flex', alignItems: 'center', gap: 4, cursor: 'pointer', fontSize: 10 }}>
              <input type="checkbox" checked={b('oss_moxy_accel', false)} onChange={e => upd('oss_moxy_accel', e.target.checked)} />
              <span style={{ color: b('oss_moxy_accel', false) ? '#00bcd4' : '#475569' }}>Check accel</span>
            </label>
            {b('oss_moxy_accel', false) && <>
              <Radio field="oss_moxy_accel_dir" val={true}  label="↑ Growing (accel up)" color="#4ade80" />
              <Radio field="oss_moxy_accel_dir" val={false} label="↓ Shrinking (accel dn)" color="#f87171" />
            </>}
          </OSSRow>
          <OSSRow label="  Params (F/S/Sig/ATR)">
            {([['oss_moxy_fast_length', 12, 'F'], ['oss_moxy_slow_length', 26, 'S'], ['oss_moxy_signal_length', 9, 'Sig'], ['oss_moxy_atr_length', 14, 'ATR']] as const).map(([f, def, lbl]) => (
              <span key={f} style={{ display: 'flex', alignItems: 'center', gap: 3 }}>
                <span style={{ fontSize: 8, color: '#475569' }}>{lbl}</span><Num field={f} def={def} min={1} max={200} w={46} />
              </span>
            ))}
          </OSSRow>
        </>}

        {/* Option chart HA */}
        <OSSRow label="Heikin-Ashi on option chart" hint="Consecutive HA candles in same direction">
          <label style={{ display: 'flex', alignItems: 'center', gap: 4, cursor: 'pointer', fontSize: 10 }}>
            <input type="checkbox" checked={b('oss_ha_enabled', false)} onChange={e => upd('oss_ha_enabled', e.target.checked)} />
            <span style={{ color: b('oss_ha_enabled', false) ? '#4ade80' : '#475569' }}>Enable</span>
          </label>
        </OSSRow>
        {b('oss_ha_enabled', false) && <>
          <OSSRow label="  Direction">
            <Radio field="oss_ha_green" val={true}  label="🟢 Green (bullish)" color="#4ade80" />
            <Radio field="oss_ha_green" val={false} label="🔴 Red (bearish)"   color="#ef4444" />
          </OSSRow>
          <OSSRow label="  Lookback / Timeframe">
            <Num field="oss_ha_lookback" def={2} min={1} max={5} w={46} />
            <span style={{ fontSize: 9, color: '#475569' }}>bars</span>
            <select value={n('oss_ha_tf_seconds', 120)} onChange={e => upd('oss_ha_tf_seconds', Number(e.target.value))}
              style={{ padding: '3px 7px', borderRadius: 4, border: '1px solid #1e293b', background: '#0f172a', color: '#e2e8f0', fontSize: 10 }}>
              <option value={120}>2 min</option><option value={300}>5 min</option>
            </select>
          </OSSRow>
        </>}

        {/* ── SMA 18 on option chart ───────────────────────────── */}
        <OSSRow label="SMA 18 on option chart" hint="Left-chart purple line — where is price vs the SMA?">
          <label style={{ display: 'flex', alignItems: 'center', gap: 4, cursor: 'pointer', fontSize: 10 }}>
            <input type="checkbox" checked={b('oss_sma18_enabled', false)} onChange={e => upd('oss_sma18_enabled', e.target.checked)} />
            <span style={{ color: b('oss_sma18_enabled', false) ? '#c084fc' : '#475569' }}>Enable</span>
          </label>
        </OSSRow>
        {b('oss_sma18_enabled', false) && <>
          <OSSRow label="  Price vs SMA">
            <Radio field="oss_sma18_above" val={true}  label="Price above SMA" color="#4ade80" />
            <Radio field="oss_sma18_above" val={false} label="Price below SMA"  color="#f87171" />
          </OSSRow>
          <OSSRow label="  SMA period">
            <Num field="oss_sma18_period" def={18} min={2} max={200} w={52} />
            <span style={{ fontSize: 8, color: '#475569' }}>default 18 (matches TOS left chart)</span>
          </OSSRow>
          <OSSRow label="  Slope check" hint="Optionally require SMA to be rising or falling">
            <label style={{ display: 'flex', alignItems: 'center', gap: 4, cursor: 'pointer', fontSize: 10 }}>
              <input type="checkbox" checked={b('oss_sma18_slope_enabled', false)} onChange={e => upd('oss_sma18_slope_enabled', e.target.checked)} />
              <span style={{ color: b('oss_sma18_slope_enabled', false) ? '#c084fc' : '#475569' }}>Require slope</span>
            </label>
            {b('oss_sma18_slope_enabled', false) && <>
              <Radio field="oss_sma18_slope_above" val={true}  label="↑ Rising"  color="#4ade80" />
              <Radio field="oss_sma18_slope_above" val={false} label="↓ Falling" color="#f87171" />
            </>}
          </OSSRow>
        </>}

        {/* ── Price vs EMA + EMA alignment on option chart ─────── */}
        <OSSRow label="EMA checks on option chart" hint="Price position vs EMA AND EMA-vs-EMA alignment (right-chart lines)">
          <label style={{ display: 'flex', alignItems: 'center', gap: 4, cursor: 'pointer', fontSize: 10 }}>
            <input type="checkbox" checked={b('oss_price_ema_enabled', false)} onChange={e => upd('oss_price_ema_enabled', e.target.checked)} />
            <span style={{ color: b('oss_price_ema_enabled', false) ? '#fbbf24' : '#475569' }}>Enable</span>
          </label>
        </OSSRow>
        {b('oss_price_ema_enabled', false) && (
          <OSSRow label="  Configure checks">
            <div style={{ display: 'flex', flexDirection: 'column', gap: 6, width: '100%' }}>

              {/* Sub-header: Price vs EMA */}
              <div style={{ fontSize: 8, color: '#f59e0b', fontWeight: 700, letterSpacing: 0.5, textTransform: 'uppercase', marginTop: 2 }}>
                Price vs EMA — where is price relative to the line?
              </div>
              {([
                ['oss_price_ema_8_enabled',  'oss_price_ema_8_above',  'EMA 8  (white)',  '#fbbf24'],
                ['oss_price_ema_21_enabled', 'oss_price_ema_21_above', 'EMA 21 (orange)', '#f59e0b'],
                ['oss_price_ema_50_enabled', 'oss_price_ema_50_above', 'EMA 50',          '#d97706'],
              ] as const).map(([enabledF, aboveF, label, color]) => (
                <div key={enabledF} style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                  <label style={{ display: 'flex', alignItems: 'center', gap: 4, cursor: 'pointer', fontSize: 10, minWidth: 110 }}>
                    <input type="checkbox" checked={b(enabledF, false)} onChange={e => upd(enabledF, e.target.checked)} />
                    <span style={{ color: b(enabledF, false) ? color : '#475569', fontWeight: 700 }}>{label}</span>
                  </label>
                  {b(enabledF, false) && <>
                    <Radio field={aboveF} val={true}  label="↑ Price above" color="#4ade80" />
                    <Radio field={aboveF} val={false} label="↓ Price below" color="#f87171" />
                  </>}
                </div>
              ))}

              {/* Sub-header: EMA vs EMA */}
              <div style={{ fontSize: 8, color: '#34d399', fontWeight: 700, letterSpacing: 0.5, textTransform: 'uppercase', marginTop: 6 }}>
                EMA vs EMA — is one line above or below another?
              </div>
              {([
                ['oss_ema_align_8_vs_21_enabled',  'oss_ema_align_8_vs_21_above',  'EMA 8 vs EMA 21',  '#34d399', 'e.g. 8 above 21 = bullish short-term'],
                ['oss_ema_align_8_vs_50_enabled',  'oss_ema_align_8_vs_50_above',  'EMA 8 vs EMA 50',  '#10b981', 'e.g. 8 above 50 = medium-term bullish'],
                ['oss_ema_align_21_vs_50_enabled', 'oss_ema_align_21_vs_50_above', 'EMA 21 vs EMA 50', '#059669', 'e.g. 21 above 50 = trend structure bullish'],
              ] as const).map(([enabledF, aboveF, label, color, hint]) => (
                <div key={enabledF} style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                  <label style={{ display: 'flex', alignItems: 'center', gap: 4, cursor: 'pointer', fontSize: 10, minWidth: 130 }}>
                    <input type="checkbox" checked={b(enabledF, false)} onChange={e => upd(enabledF, e.target.checked)} />
                    <span style={{ color: b(enabledF, false) ? color : '#475569', fontWeight: 700 }}>{label}</span>
                  </label>
                  {b(enabledF, false) && <>
                    <Radio field={aboveF} val={true}  label="Fast above slow" color="#4ade80" />
                    <Radio field={aboveF} val={false} label="Fast below slow" color="#f87171" />
                    <span style={{ fontSize: 8, color: '#475569', flexBasis: '100%', paddingLeft: 22 }}>{hint}</span>
                  </>}
                </div>
              ))}

              <div style={{ fontSize: 8, color: '#475569', lineHeight: 1.4, marginTop: 2 }}>
                All enabled checks must pass. EMA values computed live (same moment as the crossover trigger).
              </div>
            </div>
          </OSSRow>
        )}

        {/* ── Underlying Veera Rules ───────────────────────────── */}
        <OSSGroup label="📋 On Underlying Instrument" color="#a78bfa" active={b('veera_rules_enabled', false)} />
        <OSSRow label="Veera Rules master switch" hint="All rules below are AND-logic — every enabled rule must pass">
          <label style={{ display: 'flex', alignItems: 'center', gap: 4, cursor: 'pointer', fontSize: 10 }}>
            <input type="checkbox" checked={b('veera_rules_enabled', false)} onChange={e => upd('veera_rules_enabled', e.target.checked)} />
            <span style={{ color: b('veera_rules_enabled', false) ? '#a78bfa' : '#475569' }}>{b('veera_rules_enabled', false) ? 'Enabled — rules below active' : 'Disabled — rules below ignored'}</span>
          </label>
        </OSSRow>

        {/* Reuse VeeraRuleRows for all 31 rules — already has every group */}
        <div style={{ opacity: b('veera_rules_enabled', false) ? 1 : 0.35, pointerEvents: b('veera_rules_enabled', false) ? undefined : 'none', marginTop: 4 }}>
          <VeeraRuleRows
            enabled={b('veera_rules_enabled', false)}
            getValue={vGet}
            getFloat={vGetFloat}
            onEnabledChange={next => upd('veera_rules_enabled', next)}
            onToggle={vToggle}
            onUpdateFloat={vFloat}
            engineId={`oss:${scanner.scanner_id}`}
          />
        </div>

        {/* ── Actions ─────────────────────────────────────────────── */}
        <div style={{ display: 'flex', gap: 8, paddingTop: 12, marginTop: 8, borderTop: '1px solid #1e293b' }}>
          <button onClick={() => { onSave(scanner.scanner_id, draft); setDraft({}) }} disabled={!isDirty}
            style={{ flex: 1, padding: '8px 0', borderRadius: 6, background: isDirty ? 'rgba(6,182,212,0.15)' : 'rgba(30,41,59,0.4)', border: `1px solid ${isDirty ? 'rgba(6,182,212,0.4)' : '#1e293b'}`, color: isDirty ? '#06b6d4' : '#475569', fontWeight: 700, fontSize: 12, cursor: isDirty ? 'pointer' : 'default' }}>
            {isDirty ? '💾 Save Changes' : '✓ Saved'}
          </button>
          {confirmDel ? (
            <>
              <button onClick={() => { onDelete(scanner.scanner_id); setConfirmDel(false) }}
                style={{ padding: '8px 14px', borderRadius: 6, background: 'rgba(239,68,68,0.2)', border: '1px solid rgba(239,68,68,0.4)', color: '#ef4444', fontWeight: 700, fontSize: 11, cursor: 'pointer' }}>Confirm Delete</button>
              <button onClick={() => setConfirmDel(false)}
                style={{ padding: '8px 14px', borderRadius: 6, background: 'rgba(30,41,59,0.5)', border: '1px solid #1e293b', color: '#64748b', fontSize: 11, cursor: 'pointer' }}>Cancel</button>
            </>
          ) : (
            <button onClick={() => setConfirmDel(true)}
              style={{ padding: '8px 12px', borderRadius: 6, background: 'transparent', border: '1px solid rgba(239,68,68,0.25)', color: '#ef4444', fontSize: 11, cursor: 'pointer' }}>🗑 Delete</button>
          )}
        </div>
      </div>}
    </div>
  )
}

// ─────────────────────────────────────────────────────────────────────────────
// OPTION STRIKE SCANNER SECTION
// ─────────────────────────────────────────────────────────────────────────────
function OptionStrikeScannerSection({ showToast }: ConfigSectionProps) {
  const { data, isLoading } = useOptionStrikeScanners()
  const createMutation  = useCreateOptionStrikeScanner()
  const updateMutation  = useUpdateOptionStrikeScanner()
  const deleteMutation  = useDeleteOptionStrikeScanner()

  const [showCreate, setShowCreate]       = React.useState(false)
  const [newId, setNewId]                 = React.useState('')
  const [newName, setNewName]             = React.useState('')
  const [newInstrument, setNewInstrument] = React.useState('SPX')
  const [newDirection, setNewDirection]   = React.useState('CALL')
  const [newPriceMin, setNewPriceMin]     = React.useState(2.50)
  const [newPriceMax, setNewPriceMax]     = React.useState(5.00)
  // Option chart toggles in create form
  const [newEmaCross,    setNewEmaCross]    = React.useState(true)
  const [newEmaLive,     setNewEmaLive]     = React.useState(true)
  const [newEmaCrossDir, setNewEmaCrossDir] = React.useState(true)   // true = above
  const [newEmaFast,     setNewEmaFast]     = React.useState(8)
  const [newEmaSlow,     setNewEmaSlow]     = React.useState(21)
  const [newMoxyOpt,     setNewMoxyOpt]     = React.useState(false)
  const [newMoxyFgtS,    setNewMoxyFgtS]    = React.useState(true)   // fast dir: true=fast>slow
  const [newMoxyZeroEn,  setNewMoxyZeroEn]  = React.useState(false)  // zero check enabled
  const [newMoxyZeroDir, setNewMoxyZeroDir] = React.useState(true)   // true=above, false=below
  const [newMoxyAccelEn, setNewMoxyAccelEn] = React.useState(false)  // accel check enabled
  const [newMoxyAccelDir,setNewMoxyAccelDir]= React.useState(true)   // true=up, false=down
  const [newHaOpt,       setNewHaOpt]       = React.useState(false)
  const [newHaGreen,     setNewHaGreen]     = React.useState(true)
  const [newHaLookback,  setNewHaLookback]  = React.useState(2)
  // Underlying Veera Rules toggles
  const [newVeeraEnabled, setNewVeeraEnabled] = React.useState(false)
  const [newVeeraMoxy2m,  setNewVeeraMoxy2m]  = React.useState(false)
  const [newVeeraHa2m,    setNewVeeraHa2m]    = React.useState(false)
  const [newVeeraSma18,   setNewVeeraSma18]   = React.useState(false)

  const scanners: OSSConfig[] = data?.data?.scanners ?? []

  const handleSave = async (id: string, patch: Partial<OSSConfig>) => {
    try { await updateMutation.mutateAsync({ id, data: patch }); showToast('ok', 'Saved') }
    catch { showToast('err', 'Save failed') }
  }
  const handleDelete = async (id: string) => {
    try { await deleteMutation.mutateAsync(id); showToast('ok', 'Deleted') }
    catch { showToast('err', 'Delete failed') }
  }
  const handleCreate = async () => {
    const id = newId.trim().toLowerCase().replace(/[^a-z0-9_]/g, '_').replace(/^_|_$/g, '')
    if (!id) { showToast('err', 'Scanner ID required'); return }
    if (!newName.trim()) { showToast('err', 'Name required'); return }
    try {
      await createMutation.mutateAsync({
        scanner_id: id, name: newName.trim(), enabled: true,
        instrument: newInstrument, direction: newDirection,
        price_min: newPriceMin, price_max: newPriceMax,
        min_bars_required: 50, timeframe_seconds: 120,
        // Option chart crossover
        oss_ema_cross_enabled: newEmaCross,
        oss_ema_cross_live: newEmaLive,
        oss_ema_cross_above: newEmaCrossDir,
        oss_ema_fast: newEmaFast,
        oss_ema_slow: newEmaSlow,
        // Option chart Moxy
        oss_moxy_enabled: newMoxyOpt,
        oss_moxy_fast_dir: newMoxyFgtS,
        oss_moxy_fast_gt_slow: newMoxyFgtS,  // legacy compat
        oss_moxy_above_zero: newMoxyZeroEn,
        oss_moxy_zero_dir: newMoxyZeroDir,
        oss_moxy_accel: newMoxyAccelEn,
        oss_moxy_accel_dir: newMoxyAccelDir,
        // Option chart HA
        oss_ha_enabled: newHaOpt,
        oss_ha_green: newHaGreen,
        oss_ha_lookback: newHaLookback,
        // Underlying Veera Rules
        veera_rules_enabled: newVeeraEnabled,
        veera_rule_moxy_2m_enabled: newVeeraMoxy2m,
        veera_rule_moxy_2m_mom: newVeeraMoxy2m,
        veera_rule_ha_2m_enabled: newVeeraHa2m,
        veera_rule_sma18_2m_enabled: newVeeraSma18,
      })
      // Reset form
      setNewId(''); setNewName(''); setShowCreate(false)
      setNewPriceMin(2.50); setNewPriceMax(5.00)
      setNewEmaCross(true); setNewEmaLive(true); setNewEmaCrossDir(true)
      setNewEmaFast(8); setNewEmaSlow(21)
      setNewMoxyOpt(false); setNewMoxyFgtS(true); setNewMoxyZeroEn(false); setNewMoxyZeroDir(true)
      setNewMoxyAccelEn(false); setNewMoxyAccelDir(true)
      setNewHaOpt(false)
      setNewVeeraEnabled(false); setNewVeeraMoxy2m(false); setNewVeeraHa2m(false); setNewVeeraSma18(false)
      showToast('ok', `Scanner "${newName.trim()}" created`)
    } catch (e: unknown) { showToast('err', (e as Error).message || 'Create failed') }
  }

  const activeCount = scanners.filter(s => s.enabled).length
  const withVeera   = scanners.filter(s => s.veera_rules_enabled).length

  return (
    <div className="config-section-stack">

      {/* ── Header ─────────────────────────────────────── */}
      <div style={{ padding: '14px 18px', borderRadius: 10, background: 'rgba(6,182,212,0.05)', border: '1px solid rgba(6,182,212,0.18)' }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
          <div style={{ flex: 1 }}>
            <div style={{ fontSize: 14, fontWeight: 800, color: '#06b6d4' }}>📡 Option Strike Scanners</div>
            <div style={{ fontSize: 10, color: '#64748b', marginTop: 2 }}>
              Watch option strike charts. Combine any conditions: EMA crossover, Moxy, HA, SMA18, EMA stack (incl. price below EMA), Spike Guard — all Veera Rules available. One strike fires per direction per tick.
            </div>
          </div>
          {scanners.length > 0 && (
            <div style={{ display: 'flex', gap: 16, flexShrink: 0 }}>
              {[{ v: scanners.length, l: 'Total', c: '#06b6d4' }, { v: activeCount, l: 'Active', c: '#22c55e' }, { v: withVeera, l: 'With Rules', c: '#a78bfa' }].map(({ v, l, c }) => (
                <div key={l} style={{ textAlign: 'center' }}>
                  <div style={{ fontSize: 15, fontWeight: 800, color: c }}>{v}</div>
                  <div style={{ fontSize: 8, color: '#475569', textTransform: 'uppercase' }}>{l}</div>
                </div>
              ))}
            </div>
          )}
          <button onClick={() => { setShowCreate(x => !x); setNewId(''); setNewName('') }}
            style={{ flexShrink: 0, padding: '6px 14px', borderRadius: 7, background: showCreate ? 'rgba(100,116,139,0.2)' : 'rgba(6,182,212,0.15)', border: `1px solid ${showCreate ? '#334155' : 'rgba(6,182,212,0.35)'}`, color: showCreate ? '#64748b' : '#06b6d4', fontWeight: 700, fontSize: 11, cursor: 'pointer' }}>
            {showCreate ? '✕ Cancel' : '+ New'}
          </button>
        </div>
      </div>

      {/* ── Create form — full inline condition builder ─────────────── */}
      {showCreate && (
        <div style={{ padding: '16px', borderRadius: 10, border: '1px solid rgba(6,182,212,0.25)', background: 'rgba(0,0,0,0.2)' }}>
          <div style={{ fontSize: 11, fontWeight: 700, color: '#06b6d4', marginBottom: 12 }}>🆕 New Scanner</div>

          {/* Row 1 — Identity */}
          <div style={{ display: 'grid', gridTemplateColumns: '1.5fr 1.5fr 1fr 1fr', gap: 10, marginBottom: 12 }}>
            <div>
              <div style={{ fontSize: 9, color: '#64748b', marginBottom: 3 }}>Scanner ID</div>
              <input value={newId} onChange={e => setNewId(e.target.value.toLowerCase().replace(/[^a-z0-9_]/g, '_'))}
                placeholder="spx_call_oss" autoFocus
                style={{ width: '100%', padding: '6px 9px', borderRadius: 5, border: '1px solid #1e293b', background: '#0f172a', color: '#e2e8f0', fontSize: 11 }} />
            </div>
            <div>
              <div style={{ fontSize: 9, color: '#64748b', marginBottom: 3 }}>Display Name</div>
              <input value={newName} onChange={e => setNewName(e.target.value)}
                placeholder="SPX Call Options"
                style={{ width: '100%', padding: '6px 9px', borderRadius: 5, border: '1px solid #1e293b', background: '#0f172a', color: '#e2e8f0', fontSize: 11 }} />
            </div>
            <div>
              <div style={{ fontSize: 9, color: '#64748b', marginBottom: 3 }}>Instrument</div>
              <select value={newInstrument} onChange={e => setNewInstrument(e.target.value)}
                style={{ width: '100%', padding: '6px 9px', borderRadius: 5, border: '1px solid #1e293b', background: '#0f172a', color: '#e2e8f0', fontSize: 11 }}>
                {OSS_INSTRUMENTS.map(i => <option key={i} value={i}>{i}</option>)}
              </select>
            </div>
            <div>
              <div style={{ fontSize: 9, color: '#64748b', marginBottom: 3 }}>Direction</div>
              <select value={newDirection} onChange={e => { setNewDirection(e.target.value); setNewEmaCrossDir(e.target.value !== 'PUT') }}
                style={{ width: '100%', padding: '6px 9px', borderRadius: 5, border: '1px solid #1e293b', background: '#0f172a', color: '#e2e8f0', fontSize: 11 }}>
                {OSS_DIRECTIONS.map(d => <option key={d} value={d}>{d}</option>)}
              </select>
            </div>
          </div>

          {/* Row 2 — Price */}
          <div style={{ display: 'flex', gap: 10, alignItems: 'center', marginBottom: 14, padding: '8px 10px', background: 'rgba(0,0,0,0.15)', borderRadius: 6 }}>
            <span style={{ fontSize: 9, color: '#64748b' }}>Option price ($)</span>
            <span style={{ fontSize: 9, color: '#475569' }}>min</span>
            <input type="number" min={0.1} max={100} step={0.25} value={newPriceMin} onChange={e => setNewPriceMin(Number(e.target.value))}
              style={{ width: 60, padding: '3px 6px', borderRadius: 4, border: '1px solid #1e293b', background: '#0f172a', color: '#e2e8f0', fontSize: 11 }} />
            <span style={{ fontSize: 9, color: '#475569' }}>max</span>
            <input type="number" min={0.1} max={100} step={0.25} value={newPriceMax} onChange={e => setNewPriceMax(Number(e.target.value))}
              style={{ width: 60, padding: '3px 6px', borderRadius: 4, border: '1px solid #1e293b', background: '#0f172a', color: '#e2e8f0', fontSize: 11 }} />
            <span style={{ fontSize: 9, color: '#06b6d4', marginLeft: 4 }}>${newPriceMin.toFixed(2)} – ${newPriceMax.toFixed(2)}</span>
          </div>

          {/* Row 3 — Option chart conditions */}
          <div style={{ fontSize: 9, color: '#38bdf8', fontWeight: 700, letterSpacing: 0.5, textTransform: 'uppercase', marginBottom: 8 }}>📈 On Option Strike Chart</div>
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr 1fr', gap: 8, marginBottom: 14 }}>

            {/* EMA crossover */}
            <div style={{ padding: 10, borderRadius: 7, border: `1px solid ${newEmaCross ? '#f59e0b55' : '#1e293b'}`, background: newEmaCross ? 'rgba(245,158,11,0.04)' : 'rgba(0,0,0,0.1)' }}>
              <label style={{ display: 'flex', alignItems: 'center', gap: 5, cursor: 'pointer', marginBottom: 6 }}>
                <input type="checkbox" checked={newEmaCross} onChange={e => setNewEmaCross(e.target.checked)} />
                <span style={{ fontSize: 10, fontWeight: 700, color: newEmaCross ? '#f59e0b' : '#475569' }}>📈 EMA Crossover</span>
              </label>
              {newEmaCross && (
                <div style={{ display: 'flex', flexDirection: 'column', gap: 5 }}>
                  <div style={{ display: 'flex', gap: 5 }}>
                    {[{ v: true, l: '↑ Above' }, { v: false, l: '↓ Below' }].map(({ v, l }) => (
                      <label key={String(v)} style={{ flex: 1, display: 'flex', alignItems: 'center', gap: 3, cursor: 'pointer', fontSize: 9, padding: '3px 5px', borderRadius: 4, border: `1px solid ${newEmaCrossDir === v ? '#f59e0b55' : '#1e293b'}`, background: newEmaCrossDir === v ? 'rgba(245,158,11,0.08)' : 'transparent' }}>
                        <input type="radio" checked={newEmaCrossDir === v} onChange={() => setNewEmaCrossDir(v)} />
                        <span style={{ color: newEmaCrossDir === v ? '#fbbf24' : '#64748b' }}>{l}</span>
                      </label>
                    ))}
                  </div>
                  <div style={{ display: 'flex', gap: 5, alignItems: 'center' }}>
                    <span style={{ fontSize: 8, color: '#64748b' }}>Fast</span>
                    <input type="number" min={2} max={200} value={newEmaFast} onChange={e => setNewEmaFast(Number(e.target.value))}
                      style={{ width: 44, padding: '2px 4px', borderRadius: 4, border: '1px solid #1e293b', background: '#0f172a', color: '#e2e8f0', fontSize: 10 }} />
                    <span style={{ fontSize: 8, color: '#64748b' }}>Slow</span>
                    <input type="number" min={2} max={200} value={newEmaSlow} onChange={e => setNewEmaSlow(Number(e.target.value))}
                      style={{ width: 44, padding: '2px 4px', borderRadius: 4, border: '1px solid #1e293b', background: '#0f172a', color: '#e2e8f0', fontSize: 10 }} />
                  </div>
                  <label style={{ display: 'flex', alignItems: 'center', gap: 4, cursor: 'pointer', fontSize: 9 }}>
                    <input type="checkbox" checked={newEmaLive} onChange={e => setNewEmaLive(e.target.checked)} />
                    <span style={{ color: newEmaLive ? '#fbbf24' : '#64748b' }}>⚡ Live tick</span>
                  </label>
                </div>
              )}
            </div>

            {/* Option Moxy */}
            <div style={{ padding: 10, borderRadius: 7, border: `1px solid ${newMoxyOpt ? '#00bcd455' : '#1e293b'}`, background: newMoxyOpt ? 'rgba(0,188,212,0.04)' : 'rgba(0,0,0,0.1)' }}>
              <label style={{ display: 'flex', alignItems: 'center', gap: 5, cursor: 'pointer', marginBottom: 6 }}>
                <input type="checkbox" checked={newMoxyOpt} onChange={e => setNewMoxyOpt(e.target.checked)} />
                <span style={{ fontSize: 10, fontWeight: 700, color: newMoxyOpt ? '#00bcd4' : '#475569' }}>🌊 Moxy (option chart)</span>
              </label>
              {newMoxyOpt && (
                <div style={{ display: 'flex', flexDirection: 'column', gap: 5 }}>
                  {/* Fast vs Slow direction */}
                  <div style={{ display: 'flex', gap: 4 }}>
                    {[{ v: true, l: '↑ Fast>Slow' }, { v: false, l: '↓ Fast<Slow' }].map(({ v, l }) => (
                      <label key={String(v)} style={{ flex: 1, display: 'flex', alignItems: 'center', gap: 3, cursor: 'pointer', fontSize: 9, padding: '3px 5px', borderRadius: 4, border: `1px solid ${newMoxyFgtS === v ? (v ? '#00bcd455' : '#f8717155') : '#1e293b'}`, background: newMoxyFgtS === v ? (v ? 'rgba(0,188,212,0.08)' : 'rgba(248,113,113,0.08)') : 'transparent' }}>
                        <input type="radio" checked={newMoxyFgtS === v} onChange={() => setNewMoxyFgtS(v)} />
                        <span style={{ color: newMoxyFgtS === v ? (v ? '#67e8f9' : '#fca5a5') : '#64748b' }}>{l}</span>
                      </label>
                    ))}
                  </div>
                  {/* Zero line */}
                  <div style={{ display: 'flex', alignItems: 'center', gap: 4, flexWrap: 'wrap' }}>
                    <label style={{ display: 'flex', alignItems: 'center', gap: 3, cursor: 'pointer', fontSize: 9 }}>
                      <input type="checkbox" checked={newMoxyZeroEn} onChange={e => setNewMoxyZeroEn(e.target.checked)} />
                      <span style={{ color: newMoxyZeroEn ? '#00bcd4' : '#475569' }}>Zero line</span>
                    </label>
                    {newMoxyZeroEn && [{ v: true, l: 'Above' }, { v: false, l: 'Below' }].map(({ v, l }) => (
                      <label key={String(v)} style={{ display: 'flex', alignItems: 'center', gap: 3, cursor: 'pointer', fontSize: 9, padding: '2px 5px', borderRadius: 4, border: `1px solid ${newMoxyZeroDir === v ? (v ? '#4ade8055' : '#f8717155') : '#1e293b'}`, background: 'transparent' }}>
                        <input type="radio" checked={newMoxyZeroDir === v} onChange={() => setNewMoxyZeroDir(v)} />
                        <span style={{ color: newMoxyZeroDir === v ? (v ? '#4ade80' : '#f87171') : '#64748b' }}>{l}</span>
                      </label>
                    ))}
                  </div>
                  {/* Accel */}
                  <div style={{ display: 'flex', alignItems: 'center', gap: 4, flexWrap: 'wrap' }}>
                    <label style={{ display: 'flex', alignItems: 'center', gap: 3, cursor: 'pointer', fontSize: 9 }}>
                      <input type="checkbox" checked={newMoxyAccelEn} onChange={e => setNewMoxyAccelEn(e.target.checked)} />
                      <span style={{ color: newMoxyAccelEn ? '#00bcd4' : '#475569' }}>Accel</span>
                    </label>
                    {newMoxyAccelEn && [{ v: true, l: '↑ Up' }, { v: false, l: '↓ Down' }].map(({ v, l }) => (
                      <label key={String(v)} style={{ display: 'flex', alignItems: 'center', gap: 3, cursor: 'pointer', fontSize: 9, padding: '2px 5px', borderRadius: 4, border: `1px solid ${newMoxyAccelDir === v ? (v ? '#4ade8055' : '#f8717155') : '#1e293b'}`, background: 'transparent' }}>
                        <input type="radio" checked={newMoxyAccelDir === v} onChange={() => setNewMoxyAccelDir(v)} />
                        <span style={{ color: newMoxyAccelDir === v ? (v ? '#4ade80' : '#f87171') : '#64748b' }}>{l}</span>
                      </label>
                    ))}
                  </div>
                </div>
              )}
            </div>

            {/* Option HA */}
            <div style={{ padding: 10, borderRadius: 7, border: `1px solid ${newHaOpt ? '#4ade8055' : '#1e293b'}`, background: newHaOpt ? 'rgba(74,222,128,0.04)' : 'rgba(0,0,0,0.1)' }}>
              <label style={{ display: 'flex', alignItems: 'center', gap: 5, cursor: 'pointer', marginBottom: 6 }}>
                <input type="checkbox" checked={newHaOpt} onChange={e => setNewHaOpt(e.target.checked)} />
                <span style={{ fontSize: 10, fontWeight: 700, color: newHaOpt ? '#4ade80' : '#475569' }}>🕯 HA (option chart)</span>
              </label>
              {newHaOpt && (
                <div style={{ display: 'flex', flexDirection: 'column', gap: 5 }}>
                  <div style={{ display: 'flex', gap: 5 }}>
                    {[{ v: true, l: '🟢 Green' }, { v: false, l: '🔴 Red' }].map(({ v, l }) => (
                      <label key={String(v)} style={{ flex: 1, display: 'flex', alignItems: 'center', gap: 3, cursor: 'pointer', fontSize: 9, padding: '3px 5px', borderRadius: 4, border: `1px solid ${newHaGreen === v ? (v ? '#4ade8055' : '#ef444455') : '#1e293b'}`, background: newHaGreen === v ? (v ? 'rgba(74,222,128,0.08)' : 'rgba(239,68,68,0.08)') : 'transparent' }}>
                        <input type="radio" checked={newHaGreen === v} onChange={() => setNewHaGreen(v)} />
                        <span style={{ color: newHaGreen === v ? (v ? '#4ade80' : '#ef4444') : '#64748b' }}>{l}</span>
                      </label>
                    ))}
                  </div>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 5 }}>
                    <span style={{ fontSize: 8, color: '#64748b' }}>Lookback</span>
                    <input type="number" min={1} max={5} value={newHaLookback} onChange={e => setNewHaLookback(Number(e.target.value))}
                      style={{ width: 40, padding: '2px 4px', borderRadius: 4, border: '1px solid #1e293b', background: '#0f172a', color: '#e2e8f0', fontSize: 10 }} />
                    <span style={{ fontSize: 8, color: '#475569' }}>bars</span>
                  </div>
                </div>
              )}
            </div>
          </div>

          {/* Row 4 — Underlying Veera Rules quick-select */}
          <div style={{ fontSize: 9, color: '#a78bfa', fontWeight: 700, letterSpacing: 0.5, textTransform: 'uppercase', marginBottom: 8 }}>📋 On Underlying Instrument</div>
          <div style={{ padding: '10px 12px', borderRadius: 7, border: `1px solid ${newVeeraEnabled ? '#a78bfa44' : '#1e293b'}`, background: newVeeraEnabled ? 'rgba(167,139,250,0.04)' : 'rgba(0,0,0,0.1)', marginBottom: 14 }}>
            <label style={{ display: 'flex', alignItems: 'center', gap: 5, cursor: 'pointer', marginBottom: newVeeraEnabled ? 8 : 0 }}>
              <input type="checkbox" checked={newVeeraEnabled} onChange={e => setNewVeeraEnabled(e.target.checked)} />
              <span style={{ fontSize: 10, fontWeight: 700, color: newVeeraEnabled ? '#a78bfa' : '#475569' }}>Enable Veera Rules on underlying</span>
            </label>
            {newVeeraEnabled && (
              <div style={{ display: 'flex', gap: 16, flexWrap: 'wrap' }}>
                <label style={{ display: 'flex', alignItems: 'center', gap: 5, cursor: 'pointer', fontSize: 10 }}>
                  <input type="checkbox" checked={newVeeraMoxy2m} onChange={e => setNewVeeraMoxy2m(e.target.checked)} />
                  <span style={{ color: newVeeraMoxy2m ? '#00bcd4' : '#64748b' }}>🌊 Moxy 2m (fast &gt; slow)</span>
                </label>
                <label style={{ display: 'flex', alignItems: 'center', gap: 5, cursor: 'pointer', fontSize: 10 }}>
                  <input type="checkbox" checked={newVeeraHa2m} onChange={e => setNewVeeraHa2m(e.target.checked)} />
                  <span style={{ color: newVeeraHa2m ? '#4ade80' : '#64748b' }}>🕯 HA 2m ({newDirection === 'PUT' ? 'red' : 'green'})</span>
                </label>
                <label style={{ display: 'flex', alignItems: 'center', gap: 5, cursor: 'pointer', fontSize: 10 }}>
                  <input type="checkbox" checked={newVeeraSma18} onChange={e => setNewVeeraSma18(e.target.checked)} />
                  <span style={{ color: newVeeraSma18 ? '#60a5fa' : '#64748b' }}>📊 SMA 18 2m</span>
                </label>
                <span style={{ fontSize: 8, color: '#475569', flex: 1, alignSelf: 'center' }}>More rules available in the card after creation</span>
              </div>
            )}
          </div>

          {/* Create button */}
          <div style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
            <button onClick={handleCreate} disabled={createMutation.isPending || !newId.trim() || !newName.trim()}
              style={{ padding: '8px 20px', borderRadius: 6, background: 'rgba(6,182,212,0.18)', border: '1px solid rgba(6,182,212,0.4)', color: '#06b6d4', fontWeight: 700, fontSize: 12, cursor: 'pointer', opacity: (!newId.trim() || !newName.trim()) ? 0.4 : 1 }}>
              {createMutation.isPending ? 'Creating…' : 'Create Scanner'}
            </button>
            <span style={{ fontSize: 9, color: '#475569' }}>Opens immediately in the list below — expand to add more conditions.</span>
          </div>
        </div>
      )}

      {isLoading && <div style={{ padding: 20, color: '#64748b', textAlign: 'center' }}>Loading…</div>}

      {!isLoading && scanners.length === 0 && !showCreate && (
        <div style={{ textAlign: 'center', padding: '32px 20px', color: '#475569' }}>
          <div style={{ fontSize: 36, marginBottom: 8 }}>📡</div>
          <div style={{ fontSize: 13, fontWeight: 700, color: '#e2e8f0', marginBottom: 6 }}>No Option Strike Scanners</div>
          <div style={{ fontSize: 11, marginBottom: 14, color: '#64748b' }}>Create a scanner, then toggle on any combination of conditions — EMA crossover, Moxy, HA, SMA18, EMA stack with price-below, and all Veera Rules.</div>
          <button onClick={() => setShowCreate(true)}
            style={{ padding: '8px 18px', background: 'rgba(6,182,212,0.18)', color: '#06b6d4', border: '1px solid rgba(6,182,212,0.4)', borderRadius: 7, cursor: 'pointer', fontSize: 12, fontWeight: 700 }}>
            + Create First Scanner
          </button>
        </div>
      )}

      {scanners.map(scanner => (
        <OSSCard key={scanner.scanner_id} scanner={scanner} onSave={handleSave} onDelete={handleDelete} />
      ))}
    </div>
  )
}
function SpreadEngineConfigSection({ env, onConfigChanged, showToast, registerSave }: ConfigSectionProps) {
  const editor = useDomainDraftEditor({
    domain: 'spread_engine',
    env,
    onConfigChanged,
    showToast,
    registerSave,
    successMessage: (drafts) => {
      const keys = Object.keys(drafts)
      if (keys.includes('enabled')) return Boolean(drafts['enabled']) ? 'Spread engine enabled' : 'Spread engine disabled'
      if (keys.length === 1) return 'Spread engine updated'
      return `Spread engine: ${keys.length} settings saved`
    },
  })

  if (editor.isLoading) return <div className="scanner-loading">Loading spread_engine...</div>
  if (editor.error) return <div className="scanner-loading">Unable to load spread_engine: {(editor.error as Error).message}</div>

  const getBool = (path: string, fallback = false) => asBoolean(editor.getValue(path, fallback), fallback)
  const getNum = (path: string, fallback = 0) => asNumber(editor.getValue(path, fallback), fallback)
  const getText = (path: string, fallback = '') => asString(editor.getValue(path, fallback), fallback)
  const masterEnabled = getBool('enabled', false)

  return (
    <div className="config-section-stack">
      <ConfigPanelCard
        title="Spread Strategy Engine"
        subtitle="Multi-leg execution mode. Per-strategy width & delta configured in Strategy Lanes."
        accent="purple"
        className="config-panel-card-emphasis"
      >
        <ConfigToggleRow
          label="Spread Engine Enabled"
          help="Master switch. When OFF, all strategies run single-leg only regardless of lane settings."
          checked={masterEnabled}
          onChange={next => editor.updateDraft('enabled', next)}
        />
      </ConfigPanelCard>

      <div style={masterEnabled ? undefined : { opacity: 0.45, pointerEvents: 'none' }}>

        <ConfigPanelCard title="Spread Shields" subtitle="Exit rules unique to multi-leg positions (held for hours, not minutes)" accent="red">
          <ConfigRangeRow label="Profit Target (%)" help="Close spread when this % of max credit is captured. Industry standard: 50%." min={10} max={90} step={5} value={getNum('take_profit_pct', 50)} onChange={next => editor.updateDraft('take_profit_pct', next)} display={`${getNum('take_profit_pct', 50)}%`} />
          <ConfigRangeRow label="Stop Loss (%)" help="Close when loss = this % of max possible loss. 100% = the 2× credit rule." min={25} max={200} step={5} value={getNum('stop_loss_pct', 100)} onChange={next => editor.updateDraft('stop_loss_pct', next)} display={`${getNum('stop_loss_pct', 100)}%`} />
          <ConfigInputRow label="EOD Force Close" help="Close ALL open spreads at this time (ET). Prevents holding into expiry." type="time" value={getText('eod_close_time', '15:50')} onChange={next => editor.updateDraft('eod_close_time', next)} />
          <ConfigToggleRow label="Gamma Shield" help="Auto-close losing spreads in the final minutes (gamma explosion risk)." checked={getBool('gamma_shield_enabled', true)} onChange={next => editor.updateDraft('gamma_shield_enabled', next)} />
          <ConfigRangeRow label="Gamma Window" help="Minutes before close to trigger gamma shield on losing positions." min={5} max={60} step={5} value={getNum('gamma_shield_minutes', 30)} onChange={next => editor.updateDraft('gamma_shield_minutes', next)} display={`${getNum('gamma_shield_minutes', 30)} min`} disabled={!getBool('gamma_shield_enabled', true)} />
          <ConfigToggleRow label="Breach Shield" help="Close when underlying crosses the short strike (max-loss territory)." checked={getBool('breach_shield_enabled', true)} onChange={next => editor.updateDraft('breach_shield_enabled', next)} />
          <ConfigToggleRow label="Breach Auto-Close" help="Instantly close on breach. If OFF, sends alert only (manual intervention)." checked={getBool('breach_auto_close', true)} onChange={next => editor.updateDraft('breach_auto_close', next)} disabled={!getBool('breach_shield_enabled', true)} />
        </ConfigPanelCard>

        <ConfigPanelCard title="Defaults" subtitle="Fallback values when strategy lane doesn't specify" accent="cyan">
          <ConfigRangeRow label="Default Width" help="Strike width between short & long leg. Per-strategy override in Strategy Lanes." min={1} max={20} step={1} value={getNum('default_width', 5)} onChange={next => editor.updateDraft('default_width', next)} display={`${getNum('default_width', 5)} strikes`} />
          <ConfigRangeRow label="Default Delta" help="Target delta for short leg. Per-strategy override in Strategy Lanes." min={0.05} max={0.50} step={0.05} value={getNum('default_delta', 0.30)} onChange={next => editor.updateDraft('default_delta', next)} display={getNum('default_delta', 0.30).toFixed(2)} />
          <ConfigRangeRow label="Max Concurrent Spreads" help="Hard cap on total open spread positions across all strategies." min={1} max={20} step={1} value={getNum('max_concurrent', 5)} onChange={next => editor.updateDraft('max_concurrent', next)} display={`${getNum('max_concurrent', 5)}`} />
          <ConfigInputRow label="Daily Loss Limit ($)" help="Circuit breaker — halt all new spread entries after this cumulative loss." type="number" value={getNum('daily_loss_limit', 2000)} onChange={next => editor.updateDraft('daily_loss_limit', Number(next))} suffix={<span className="config-inline-note">USD</span>} />
          <ConfigSelectRow label="Price Mode" help="How limit price is calculated. Market = instant fill (MKT order). Mid = midpoint of bid/ask. Aggressive = tighter price for better fills." value={getText('price_mode', 'mid')} options={[{ value: 'market', label: 'Market (MKT — instant fill)' }, { value: 'mid', label: 'Mid (natural midpoint)' }, { value: 'aggressive', label: 'Aggressive (tighter limit)' }]} onChange={next => editor.updateDraft('price_mode', next)} />
        </ConfigPanelCard>

        <ConfigPanelCard title="Fill Management" subtitle="Combo order handling" accent="slate">
          <ConfigInputRow label="Fill Timeout" help="Cancel unfilled combo order after this duration." type="number" value={getNum('fill_timeout_seconds', 120)} onChange={next => editor.updateDraft('fill_timeout_seconds', Number(next))} suffix={<span className="config-inline-note">seconds</span>} />
          <ConfigToggleRow label="Price Retry" help="Auto-resubmit at tighter price if order doesn't fill." checked={getBool('price_retry_enabled', true)} onChange={next => editor.updateDraft('price_retry_enabled', next)} />
          <ConfigRangeRow label="Max Retries" help="How many price improvements before giving up." min={1} max={10} step={1} value={getNum('price_retry_max', 3)} onChange={next => editor.updateDraft('price_retry_max', next)} display={`${getNum('price_retry_max', 3)}`} disabled={!getBool('price_retry_enabled', true)} />
        </ConfigPanelCard>

      </div>

      {/* ── Save Button ── */}
      <div style={{ marginTop: 20, padding: '0 0 20px' }}>
        <button
          onClick={() => editor.save()}
          disabled={!editor.isDirty || editor.saveMutation.isPending}
          style={{
            width: '100%', padding: '14px 0', borderRadius: 8,
            border: '1.5px solid rgba(201,168,76,0.5)',
            background: editor.isDirty
              ? 'linear-gradient(135deg, rgba(201,168,76,0.15) 0%, rgba(201,168,76,0.06) 100%)'
              : 'rgba(30,41,59,0.5)',
            color: editor.isDirty ? '#c9a84c' : '#64748b',
            fontWeight: 800, fontSize: 14, cursor: editor.isDirty ? 'pointer' : 'default',
            letterSpacing: '0.5px',
            opacity: editor.isDirty ? 1 : 0.6,
            transition: 'all 0.2s ease',
          }}
        >
          {editor.saveMutation.isPending ? 'Saving...' : editor.isDirty ? 'Save Spread Engine Config' : 'No Changes'}
        </button>
      </div>
    </div>
  )
}

// ═══════════════════════════════════════════════════════════════════════════════
// SPREAD SHIELDS SECTION (Manual page preferences — existing)
// ═══════════════════════════════════════════════════════════════════════════════

function SpreadShieldsSection({ env, onConfigChanged, showToast }: ConfigSectionProps) {
  const [config, setConfig] = useState<any>(null)
  const [saving, setSaving] = useState(false)

  useEffect(() => {
    fetch('/api/v2/manual/spread-config')
      .then(r => r.json())
      .then(setConfig)
      .catch(() => setConfig(null))
  }, [])

  const handleSave = async () => {
    if (!config) return
    setSaving(true)
    try {
      const res = await fetch('/api/v2/manual/spread-config', {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(config),
      })
      if (res.ok) { showToast?.('ok', 'Spread preferences saved') }
      else { showToast?.('err', 'Save failed') }
    } catch { showToast?.('err', 'Save failed') }
    finally { setSaving(false) }
  }

  if (!config) return <div style={{ padding: 20, color: '#64748b' }}>Loading spread config...</div>

  const MONO = "'SF Mono', 'Fira Code', Consolas, monospace"

  // Strategy preset cards (like instrument cards on Options page)
  const STRATEGY_PRESETS = [
    { key: 'conservative', label: 'Conservative', delta: 0.15, width: 10, profit: 50, desc: 'Low delta, wide wings', color: '#4ade80' },
    { key: 'balanced', label: 'Balanced', delta: 0.25, width: 5, profit: 25, desc: 'Standard 0DTE setup', color: '#60a5fa' },
    { key: 'aggressive', label: 'Aggressive', delta: 0.40, width: 3, profit: 15, desc: 'High delta, tight width', color: '#f59e0b' },
  ]

  const applyPreset = (p: typeof STRATEGY_PRESETS[0]) => {
    setConfig({ ...config, default_delta: p.delta, default_width: p.width, take_profit_pct: p.profit })
  }

  // Slider component matching Options page style
  const SliderField = ({ label, help, value, min, max, step, suffix, onChange, color = '#60a5fa' }: {
    label: string; help: string; value: number; min: number; max: number; step: number; suffix?: string; onChange: (v: number) => void; color?: string
  }) => (
    <div style={{ padding: '14px 0', borderBottom: '1px solid rgba(100,116,139,0.08)' }}>
      <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 6 }}>
        <div>
          <div style={{ fontSize: 13, fontWeight: 600, color: 'var(--text-primary)' }}>{label}</div>
          <div style={{ fontSize: 10, color: '#64748b', marginTop: 2 }}>{help}</div>
        </div>
        <div style={{
          fontSize: 14, fontWeight: 800, color, fontFamily: MONO,
          background: 'rgba(15,23,42,0.6)', padding: '4px 12px', borderRadius: 5,
          border: `1px solid ${color}30`, minWidth: 60, textAlign: 'center',
        }}>
          {value}{suffix || ''}
        </div>
      </div>
      <div style={{ position: 'relative', height: 20, display: 'flex', alignItems: 'center' }}>
        <input
          type="range" min={min} max={max} step={step} value={value}
          onChange={e => onChange(Number(e.target.value))}
          style={{
            width: '100%', height: 4, appearance: 'none', borderRadius: 2,
            background: `linear-gradient(to right, ${color} 0%, ${color} ${((value - min) / (max - min)) * 100}%, rgba(100,116,139,0.2) ${((value - min) / (max - min)) * 100}%, rgba(100,116,139,0.2) 100%)`,
            cursor: 'pointer', outline: 'none',
          }}
        />
      </div>
    </div>
  )

  // Text/number field (for non-slider values)
  const TextField = ({ label, help, value, onChange }: {
    label: string; help: string; value: string | number; onChange: (v: string) => void
  }) => (
    <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', padding: '14px 0', borderBottom: '1px solid rgba(100,116,139,0.08)' }}>
      <div>
        <div style={{ fontSize: 13, fontWeight: 600, color: 'var(--text-primary)' }}>{label}</div>
        <div style={{ fontSize: 10, color: '#64748b', marginTop: 2 }}>{help}</div>
      </div>
      <input
        type="text" value={value}
        onChange={e => onChange(e.target.value)}
        style={{
          width: 90, padding: '6px 12px', borderRadius: 5, textAlign: 'right',
          border: '1px solid rgba(100,116,139,0.2)', background: 'rgba(15,23,42,0.6)',
          color: 'var(--text-primary)', fontFamily: MONO, fontSize: 13, fontWeight: 700,
        }}
      />
    </div>
  )

  return (
    <div style={{ padding: '20px 24px' }}>
      {/* ── Header (matching Options page) ── */}
      <div style={{ marginBottom: 8 }}>
        <div style={{ fontSize: 10, fontWeight: 700, color: '#64748b', textTransform: 'uppercase', letterSpacing: '1px', marginBottom: 4 }}>Manual Trading</div>
        <div style={{ fontSize: 11, color: '#64748b', lineHeight: 1.5 }}>
          Default preferences for the spread panel. Full user control — no restrictions.
        </div>
      </div>

      {/* ── Strategy Presets (like instrument cards) ── */}
      <div style={{ marginBottom: 24, marginTop: 20 }}>
        <div style={{ fontSize: 12, fontWeight: 700, color: 'var(--text-primary)', marginBottom: 10 }}>Quick Presets</div>
        <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr 1fr', gap: 8 }}>
          {STRATEGY_PRESETS.map(p => {
            const isActive = config.default_delta === p.delta && config.default_width === p.width && config.take_profit_pct === p.profit
            return (
              <button key={p.key} onClick={() => applyPreset(p)} style={{
                padding: '12px 10px', borderRadius: 8, cursor: 'pointer',
                border: isActive ? `2px solid ${p.color}` : '1px solid rgba(100,116,139,0.2)',
                background: isActive ? `${p.color}10` : 'rgba(15,23,42,0.6)',
                textAlign: 'left',
              }}>
                <div style={{ fontSize: 12, fontWeight: 800, color: isActive ? p.color : 'var(--text-primary)', marginBottom: 4 }}>{p.label}</div>
                <div style={{ fontSize: 9, color: '#64748b', lineHeight: 1.3 }}>{p.desc}</div>
                <div style={{ fontSize: 9, color: isActive ? p.color : '#475569', marginTop: 4, fontFamily: MONO }}>
                  Δ{p.delta} · W{p.width} · TP{p.profit}%
                </div>
              </button>
            )
          })}
        </div>
      </div>

      {/* ── Delta & Width (sliders like Options page) ── */}
      <div style={{ marginBottom: 24 }}>
        <div style={{ fontSize: 11, fontWeight: 700, color: '#c9a84c', marginBottom: 4, textTransform: 'uppercase', letterSpacing: '0.8px' }}>Trade Defaults</div>
        <SliderField
          label="Default Delta" help="Pre-selected delta target when panel opens"
          value={config.default_delta} min={0.05} max={0.50} step={0.05}
          onChange={v => setConfig({ ...config, default_delta: v })} color="#60a5fa"
        />
        <SliderField
          label="Default Width (strikes)" help="Pre-selected spread width"
          value={config.default_width} min={1} max={20} step={1}
          onChange={v => setConfig({ ...config, default_width: v })} color="#fbbf24"
        />
        <TextField
          label="Price Mode" help="Default pricing: natural / mid / aggressive"
          value={config.price_mode || 'mid'}
          onChange={v => setConfig({ ...config, price_mode: v })}
        />
      </div>

      {/* ── Profit Target (slider) ── */}
      <div style={{ marginBottom: 24 }}>
        <div style={{ fontSize: 11, fontWeight: 700, color: '#4ade80', marginBottom: 4, textTransform: 'uppercase', letterSpacing: '0.8px' }}>Profit Target</div>
        <SliderField
          label="Default Take Profit %" help="Pre-selected profit target (adjustable per trade)"
          value={config.take_profit_pct} min={5} max={90} step={5} suffix="%"
          onChange={v => setConfig({ ...config, take_profit_pct: v })} color="#4ade80"
        />
      </div>

      {/* ── Position Limits ── */}
      <div style={{ marginBottom: 24 }}>
        <div style={{ fontSize: 11, fontWeight: 700, color: '#a78bfa', marginBottom: 4, textTransform: 'uppercase', letterSpacing: '0.8px' }}>Position Limits</div>
        <SliderField
          label="Max Concurrent Spreads" help="Warn when exceeding this many open spreads"
          value={config.max_concurrent_spreads} min={1} max={20} step={1}
          onChange={v => setConfig({ ...config, max_concurrent_spreads: v })} color="#a78bfa"
        />
        <TextField
          label="Daily Loss Alert ($)" help="Show alert when cumulative daily loss exceeds this"
          value={config.daily_loss_limit}
          onChange={v => setConfig({ ...config, daily_loss_limit: Number(v) || 0 })}
        />
      </div>

      {/* ── Monitor ── */}
      <div style={{ marginBottom: 24 }}>
        <div style={{ fontSize: 11, fontWeight: 700, color: '#64748b', marginBottom: 4, textTransform: 'uppercase', letterSpacing: '0.8px' }}>Monitor</div>
        <SliderField
          label="Position Poll Interval (s)" help="How often to refresh open position P&L"
          value={config.poll_interval_seconds} min={1} max={30} step={1} suffix="s"
          onChange={v => setConfig({ ...config, poll_interval_seconds: v })} color="#64748b"
        />
      </div>

      {/* ── Save Button ── */}
      <button onClick={handleSave} disabled={saving} style={{
        width: '100%', padding: '12px 0', borderRadius: 6,
        border: '1.5px solid rgba(201,168,76,0.5)',
        background: 'linear-gradient(135deg, rgba(201,168,76,0.12) 0%, rgba(201,168,76,0.06) 100%)',
        color: '#c9a84c', fontWeight: 800, fontSize: 13, cursor: 'pointer',
        opacity: saving ? 0.5 : 1, letterSpacing: '0.5px',
      }}>
        {saving ? 'Saving...' : 'Save Preferences'}
      </button>
    </div>
  )
}

function WealthConfigSection({ env, onConfigChanged, showToast, registerSave }: ConfigSectionProps) {
  const [pendingModelRename, setPendingModelRename] = useState<string | null>(null)
  const editor = useDomainDraftEditor({
    domain: 'wealth',
    env,
    onConfigChanged,
    showToast,
    registerSave,
    successMessage: 'Wealth settings saved',
    beforeSave: (merged) => {
      if (pendingModelRename !== null) {
        const models = (merged.models || {}) as Record<string, unknown>
        const oldKey = merged.active_model as string
        if (pendingModelRename && pendingModelRename !== oldKey && models[oldKey]) {
          const updated = { ...models }
          updated[pendingModelRename] = updated[oldKey]
          delete updated[oldKey]
          merged.models = updated
          merged.active_model = pendingModelRename
        }
        setPendingModelRename(null)
      }
      return merged
    },
  })

  if (editor.isLoading) return <div className="scanner-loading">Loading wealth...</div>
  if (editor.error) return <div className="scanner-loading">Unable to load wealth: {(editor.error as Error).message}</div>

  const getNum = (path: string, fallback = 0) => asNumber(editor.getValue(path, fallback), fallback)
  const getText = (path: string, fallback = '') => asString(editor.getValue(path, fallback), fallback)
  const models = ((editor.getValue('models', {}) as Record<string, Record<string, unknown>>) || {})
  const activeModel = getText('active_model', Object.keys(models)[0] || 'WM235K')
  const activeModelDef = (models[activeModel] || {}) as Record<string, unknown>
  const selectedExitTarget = getText('bracket_exit_target', 'T2')
  const exitTargets = Array.isArray(editor.getValue('exit_targets', []))
    ? (editor.getValue('exit_targets', []) as Array<{ label?: string; pct?: number }>)
    : []
  const profitOverride = getNum('profit_pct_override', 25)
  const extHoursProfit = getNum('extended_hours_profit_pct', 5)
  const isManualModel = !activeModelDef.csv_file
  const effectiveModelKey = activeModel in models ? activeModel : 'Custom'
  const profitPctKey = activeModelDef.profit_model_pct !== undefined ? 'profit_model_pct' : 'profit_pct'
  const activeProfitPct = asNumber(editor.getValue(`models.${effectiveModelKey}.${profitPctKey}`, 25) as number | undefined, 25)

  // Build default bracket tiers when exit_targets is empty
  const effectiveExitTargets = exitTargets.length > 0 ? exitTargets : [
    { label: 'T1', pct: 23 },
    { label: 'T2', pct: 51.29 },
    { label: 'T3', pct: 86.09 },
  ]

  // Model metadata for richer cards
  const modelMeta: Record<string, { desc: string; maxCap: string; weeks: number; income: string }> = {
    'WM231K': { desc: '$1K → $104K', maxCap: '$6K', weeks: 25, income: '$5K/wk' },
    'WM232K': { desc: '$2K → $209K', maxCap: '$12K', weeks: 25, income: '$10K/wk' },
    'WM235K': { desc: '$5K → $764K', maxCap: '$30K', weeks: 25, income: '$25K/wk' },
    'WM2310K': { desc: '$10K → $1M', maxCap: '$60K', weeks: 25, income: '$41K/wk' },
    'WM2320K': { desc: '$20K → $1.07M', maxCap: '$60K', weeks: 25, income: '$41K/wk' },
  }

  return (
    <div className="config-section-stack">
      {/* ─── 1. MODEL SELECTION ─── */}
      <ConfigPanelCard title="Wealth Model" subtitle="Select the capital progression plan that drives sizing, targets, and withdrawals" accent="gold">
        <div className="config-choice-grid three-up">
          {Object.entries(models).map(([name, model]) => {
            const active = activeModel === name
            const meta = modelMeta[name]
            const profitPct = asNumber((model.profit_model_pct ?? model.profit_pct) as number | undefined, 25)
            const isCsv = !!model.csv_file
            return (
              <button
                key={name}
                type="button"
                className={`config-choice-card ${active ? 'active' : ''}`}
                style={active ? { borderColor: '#c9a84c', background: '#c9a84c11' } : undefined}
                onClick={() => editor.updateDraft('active_model', name)}
              >
                <div className="config-choice-title" style={active ? { color: '#c9a84c' } : undefined}>{name}</div>
                <div className="config-choice-copy">
                  {meta ? meta.desc : `Start ${formatCurrency(asNumber(model.starting_capital, 0))}`}
                </div>
                <div className="config-choice-meta">
                  {isCsv
                    ? `${profitPct}% model • ${meta ? `Cap ${meta.maxCap}` : baseFilename(asString(model.csv_file, ''))}`
                    : `Manual • ${profitPct}% per trade`}
                  {meta && ` • ${meta.income}`}
                </div>
              </button>
            )
          })}
        </div>
      </ConfigPanelCard>

      {/* ─── 2. MANUAL MODEL DETAILS (only for non-CSV models) ─── */}
      {isManualModel && (
        <ConfigPanelCard title="Manual Model Details" subtitle={`Configure ${effectiveModelKey} — fixed capital, no ladder progression`} accent="amber">
          <ConfigInputRow label="Model Name" help="Rename your custom model." value={pendingModelRename ?? effectiveModelKey} onChange={next => setPendingModelRename(String(next))} />
          <ConfigInputRow label="Starting Capital" help="Fixed capital base. Never changes — isolated from P&L." type="number" value={asNumber(editor.getValue(`models.${effectiveModelKey}.starting_capital`, 5000), 5000)} onChange={next => editor.updateDraft(`models.${effectiveModelKey}.starting_capital`, Number(next))} />
          <ConfigInputRow label="Profit % Per Trade" help="Target profit percentage for bracket calculation." type="number" value={activeProfitPct} onChange={next => editor.updateDraft(`models.${effectiveModelKey}.${profitPctKey}`, Number(next))} suffix={<span className="config-inline-note">percent</span>} />
          {'default_contracts' in activeModelDef && (
            <ConfigInputRow label="Default Contracts" help="Optional default contract count for this manual model." type="number" value={asNumber(editor.getValue(`models.${effectiveModelKey}.default_contracts`, 1), 1)} onChange={next => editor.updateDraft(`models.${effectiveModelKey}.default_contracts`, Number(next))} />
          )}
        </ConfigPanelCard>
      )}

      {/* ─── 3. PROFIT TARGETS ─── */}
      <ConfigPanelCard title="Profit Targets" subtitle="How the system calculates sell price for each trade" accent="green">
        <ConfigRangeRow label="Global Profit Override %" help="When > 0, all trades use this as the profit target. Set to 0 to use per-model bracket logic." min={0} max={100} step={5} value={profitOverride} onChange={next => editor.updateDraft('profit_pct_override', next)} display={profitOverride > 0 ? `+${profitOverride}%` : 'OFF (use bracket)'} />
        <ConfigRangeRow label="Extended Hours %" help="Lower target for overnight and premarket sessions when volatility is lower." min={0} max={50} step={1} value={extHoursProfit} onChange={next => editor.updateDraft('extended_hours_profit_pct', next)} display={extHoursProfit > 0 ? `+${extHoursProfit}%` : 'OFF'} />

        <div className="config-domain-row" style={{ marginTop: 12, paddingTop: 12, borderTop: '1px solid #ffffff08' }}>
          <div className="config-domain-copy">
            <div className="config-domain-title">Bracket Exit Tier {profitOverride > 0 ? <span style={{ color: '#666', fontSize: 9, marginLeft: 6 }}>OVERRIDDEN</span> : ''}</div>
            <div className="config-domain-help">{profitOverride > 0 ? `Currently inactive — global override +${profitOverride}% takes priority.` : 'Active fallback when no global override. T1=23%, T2=51%, T3=86% (23% compounded 1x/2x/3x).'}</div>
          </div>
          <div className="config-pill-row">
            {effectiveExitTargets.map(target => {
              const label = String(target.label || '')
              const pct = asNumber(target.pct, 0)
              const active = selectedExitTarget === label
              return (
                <button
                  key={label}
                  type="button"
                  className={`config-pill-btn ${active ? 'active' : ''}`}
                  style={profitOverride > 0 ? { opacity: 0.4 } : undefined}
                  onClick={() => editor.updateDraft('bracket_exit_target', label)}
                >
                  {label} +{Math.round(pct)}%
                </button>
              )
            })}
          </div>
        </div>
        <div className="config-help-box">
          Priority: per-strategy custom target → global override ({profitOverride > 0 ? `+${profitOverride}%` : 'OFF'}) → bracket tier ({selectedExitTarget}).
          {activeProfitPct > 0 && !isManualModel && ` Model profit: ${activeProfitPct}% (23% per compound).`}
        </div>
      </ConfigPanelCard>

      {/* ─── 4. POSITION SIZER ─── */}
      <ConfigPanelCard title="Position Sizer" subtitle="Controls how contract quantities are calculated from the ladder capital" accent="blue">
        <div className="config-domain-row">
          <div className="config-domain-copy">
            <div className="config-domain-title">Rounding Mode</div>
            <div className="config-domain-help">When capital ÷ option cost produces a fraction, round UP (aggressive) or DOWN (conservative).</div>
          </div>
          <div className="config-pill-row">
            {['UP', 'DOWN', 'NEAREST'].map(mode => {
              const active = getText('sizer.rounding_mode', 'UP') === mode
              return (
                <button
                  key={mode}
                  type="button"
                  className={`config-pill-btn ${active ? 'active' : ''}`}
                  onClick={() => editor.updateDraft('sizer.rounding_mode', mode)}
                >
                  {mode}
                </button>
              )
            })}
          </div>
        </div>
        <ConfigRangeRow label="Allocation %" help="Percentage of ladder capital to use for sizing. 100% = full plan deployment." min={10} max={100} step={10} value={getNum('sizer.allocation_pct', 100)} onChange={next => editor.updateDraft('sizer.allocation_pct', next)} display={`${getNum('sizer.allocation_pct', 100)}%`} />
        <ConfigInputRow label="Max Contracts Cap" help="Hard ceiling on contracts per trade. 0 = no limit (plan-driven only)." type="number" value={getNum('sizer.max_contracts_cap', 0)} onChange={next => editor.updateDraft('sizer.max_contracts_cap', Number(next))} suffix={<span className="config-inline-note">contracts</span>} />
      </ConfigPanelCard>

      {/* ─── 5. FOUNDATION THROTTLE (per-model) ─── */}
      <ConfigPanelCard title="Foundation Throttle" subtitle={`Seed protection for ${effectiveModelKey} during W1–W4`} accent="amber">
        {(() => {
          const fdpValue = asNumber(editor.getValue(`models.${effectiveModelKey}.foundation_deploy_pct`, null) as number | null, 0)
          const isEnabled = fdpValue > 0
          const startCap = asNumber(activeModelDef.starting_capital as number | undefined, 5000)
          const effectiveCap = isEnabled ? Math.round(startCap * fdpValue / 100) : startCap
          return (
            <>
              <div className="config-domain-row">
                <div className="config-domain-copy">
                  <div className="config-domain-title">Foundation Deploy Limit</div>
                  <div className="config-domain-help">Throttles deployment during Foundation phase (W1–W4) to protect small seed accounts from early drawdown.</div>
                </div>
                <div className="config-pill-row">
                  <button type="button" className={`config-pill-btn ${isEnabled ? 'active' : ''}`} onClick={() => editor.updateDraft(`models.${effectiveModelKey}.foundation_deploy_pct`, isEnabled ? 0 : 50)}>
                    {isEnabled ? 'ON' : 'OFF'}
                  </button>
                </div>
              </div>
              {isEnabled && (
                <ConfigRangeRow label="Deploy %" help={`W1 effective capital: ~$${effectiveCap.toLocaleString()} of $${startCap.toLocaleString()} starting capital.`} min={10} max={100} step={5} value={fdpValue} onChange={next => editor.updateDraft(`models.${effectiveModelKey}.foundation_deploy_pct`, next)} display={`${fdpValue}%`} />
              )}
              <div className="config-help-box">
                {isEnabled
                  ? `${effectiveModelKey}: deploys ${fdpValue}% ($${effectiveCap.toLocaleString()}) during W1–W4. Full 100% resumes at W5 (Build phase).`
                  : `Throttle OFF for ${effectiveModelKey} — full ladder capital deployed from W1. Turn ON for accounts under $5K.`}
              </div>
            </>
          )
        })()}
      </ConfigPanelCard>

      <LegacySaveArea isDirty={editor.isDirty || pendingModelRename !== null} onSave={editor.save} disabled={editor.saveMutation.isPending} pending={editor.saveMutation.isPending} />
    </div>
  )
}


// ═══════════════════════════════════════════════════════════════════
// SCALAR DOMAIN FORM (IB, Orders, Options, Strategy Engine, etc.)
// ═══════════════════════════════════════════════════════════════════

function ScalarDomainForm({ domain, env, onConfigChanged, showToast }: { domain: string } & ConfigSectionProps) {
  const { data, isLoading, error } = useConfigDomain(domain, env)
  const saveMutation = useSaveConfigDomain(domain, env)
  const [drafts, setDrafts] = useState<Record<string, unknown>>({})

  const values = (data?.data?.values || {}) as Record<string, unknown>

  useEffect(() => {
    setDrafts({})
  }, [domain, env])

  const updateDraft = (key: string, value: unknown) => {
    setDrafts(d => ({ ...d, [key]: value }))
  }

  const getValue = (key: string) => {
    return drafts[key] !== undefined ? drafts[key] : getByPath(values, key)
  }

  const save = async () => {
    try {
      const merged = mergePathDrafts(values, drafts)
      await saveMutation.mutateAsync(merged)
      setDrafts({})
      onConfigChanged()
      showToast('ok', `${domain} settings saved`)
    } catch (e: unknown) { showToast('err', (e as Error).message || 'Save failed') }
  }

  const isDirty = Object.keys(drafts).length > 0

  if (isLoading) return <div className="scanner-loading">Loading {domain}...</div>
  if (error) return <div className="scanner-loading">Unable to load {domain}: {(error as Error).message}</div>

  // Render fields based on domain
  const renderField = (key: string, val: unknown, prefix = '') => {
    const fullKey = prefix ? `${prefix}.${key}` : key
    const currentVal = getValue(fullKey) ?? val

    if (typeof val === 'boolean') {
      return (
        <div key={fullKey} className="config-domain-row">
          <div className="config-domain-copy">
            <div className="config-domain-title">{key.replace(/_/g, ' ')}</div>
          </div>
          <div className="config-domain-control">
            <label className="toggle">
              <input type="checkbox" checked={currentVal as boolean} onChange={e => updateDraft(fullKey, e.target.checked)} />
              <span className="slider" />
            </label>
          </div>
        </div>
      )
    }

    if (typeof val === 'number') {
      return (
        <div key={fullKey} className="config-domain-row">
          <div className="config-domain-copy">
            <div className="config-domain-title">{key.replace(/_/g, ' ')}</div>
          </div>
          <div className="config-domain-control">
            <input type="number" className="config-domain-input small" value={currentVal as number} 
              onChange={e => updateDraft(fullKey, Number(e.target.value))} step="any" />
          </div>
        </div>
      )
    }

    if (Array.isArray(val)) {
      return (
        <div key={fullKey} className="config-domain-row">
          <div className="config-domain-copy">
            <div className="config-domain-title">{key.replace(/_/g, ' ')}</div>
          </div>
          <div className="config-domain-control" style={{ width: '100%' }}>
            <textarea
              className="config-domain-input"
              style={{ minHeight: 96, width: '100%', fontFamily: 'inherit' }}
              value={stringifyValue(currentVal)}
              onChange={e => {
                const next = e.target.value
                try {
                  updateDraft(fullKey, JSON.parse(next))
                } catch {
                  updateDraft(fullKey, next)
                }
              }}
            />
          </div>
        </div>
      )
    }

    if (typeof val === 'string') {
      // Check for dropdown options
      const options = getFieldOptions(key)
      if (options.length > 0) {
        return (
          <div key={fullKey} className="config-domain-row">
            <div className="config-domain-copy">
              <div className="config-domain-title">{key.replace(/_/g, ' ')}</div>
            </div>
            <div className="config-domain-control">
              <select className="config-domain-input" value={currentVal as string} onChange={e => updateDraft(fullKey, e.target.value)}>
                {options.map(opt => <option key={opt} value={opt}>{opt}</option>)}
              </select>
            </div>
          </div>
        )
      }

      return (
        <div key={fullKey} className="config-domain-row">
          <div className="config-domain-copy">
            <div className="config-domain-title">{key.replace(/_/g, ' ')}</div>
          </div>
          <div className="config-domain-control">
            <input type="text" className="config-domain-input" value={currentVal as string} 
              onChange={e => updateDraft(fullKey, e.target.value)} />
          </div>
        </div>
      )
    }

    if (val !== null && typeof val === 'object' && !Array.isArray(val)) {
      return (
        <div key={fullKey} className="config-nested-section">
          <div className="config-nested-title">{key.replace(/_/g, ' ')}</div>
          {Object.entries(val as Record<string, unknown>).map(([k, v]) => renderField(k, v, fullKey))}
        </div>
      )
    }

    return null
  }

  return (
    <div className="config-domain-form">
      {Object.entries(values).map(([key, val]) => renderField(key, val))}
      
      <LegacySaveArea isDirty={isDirty} onSave={save} disabled={saveMutation.isPending} pending={saveMutation.isPending} />
    </div>
  )
}

function getFieldOptions(fieldName: string): string[] {
  // trade_preference and instrument validated server-side via InstrumentRegistry.
  // This list is a UI hint only — new instruments added via CRUD will be
  // validated on save even if not listed here until the next page refresh.
  const options: Record<string, string[]> = {
    trade_preference: ['ES', 'SPX', 'SPY', 'QQQ', 'NQ', 'IWM', 'TQQQ', 'GLD'],
    entry_price_mode: ['bid', 'mid', 'ask', 'offset'],
    rounding_mode: ['UP', 'DOWN', 'NEAREST'],
    active_model: ['WM235K', 'WM2310K', 'WM2320K', 'WMTest5', 'TestModel', 'Custom'],
    bracket_exit_target: ['T1', 'T2', 'T3', 'T4', 'T5', 'T6'],
    active: ['paper', 'live'],
    direction: ['CALL', 'PUT'],
    instrument: ['ES', 'SPX', 'SPY', 'QQQ', 'NQ', 'IWM', 'TQQQ', 'GLD'],
    environment: ['paper', 'live'],
    log_level: ['DEBUG', 'INFO', 'WARNING', 'ERROR'],
    exit_mode: ['breakeven', 'trailing', 'fixed'],
  }
  return options[fieldName] || []
}

// ═══════════════════════════════════════════════════════════════════
// SCANNER BOT SECTION
// ═══════════════════════════════════════════════════════════════════

interface ScannerBotItem {
  scanner_name: string
  enabled: boolean
  updated_at: string
}

function ScannerBotSection() {
  const [scanners, setScanners] = useState<ScannerBotItem[]>([])
  const [loading, setLoading] = useState(true)
  const [filter, setFilter] = useState('')
  const [saving, setSaving] = useState(false)

  const fetchConfig = async () => {
    try {
      const res = await fetch('/api/system/scanner-bot/config')
      const json = await res.json()
      setScanners(json.data?.scanners || [])
    } catch {} finally { setLoading(false) }
  }

  useEffect(() => { fetchConfig() }, [])

  const toggle = async (name: string, enabled: boolean) => {
    setSaving(true)
    try {
      await fetch('/api/system/scanner-bot/config', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ [name]: enabled }),
      })
      setScanners(prev => prev.map(s => s.scanner_name === name ? { ...s, enabled } : s))
    } catch {} finally { setSaving(false) }
  }

  const toggleAll = async (enabled: boolean) => {
    setSaving(true)
    try {
      const updates: Record<string, boolean> = {}
      for (const s of scanners) updates[s.scanner_name] = enabled
      await fetch('/api/system/scanner-bot/config', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(updates),
      })
      setScanners(prev => prev.map(s => ({ ...s, enabled })))
    } catch {} finally { setSaving(false) }
  }

  const groups: Record<string, ScannerBotItem[]> = {}
  const filtered = scanners.filter(s => !filter || s.scanner_name.toLowerCase().includes(filter.toLowerCase()))
  for (const s of filtered) {
    const g = s.scanner_name.startsWith('es_') ? 'ES' : s.scanner_name.startsWith('spx_') ? 'SPX' : s.scanner_name.startsWith('spy_') ? 'SPY' : s.scanner_name.startsWith('nq_') ? 'NQ' : s.scanner_name.startsWith('qqq_') ? 'QQQ' : s.scanner_name.startsWith('vix_') ? 'VIX' : 'Other'
    if (!groups[g]) groups[g] = []
    groups[g].push(s)
  }

  const enabledCount = scanners.filter(s => s.enabled).length
  const groupColors: Record<string, string> = { ES: '#60a5fa', SPX: '#c084fc', SPY: '#4ade80', NQ: '#fb923c', QQQ: '#f87171', VIX: '#fbbf24', Other: '#94a3b8' }

  if (loading) return <div style={{ color: '#64748b', padding: 20 }}>Loading scanner bot config...</div>

  return (
    <div>
      <div style={{ display: 'flex', alignItems: 'center', gap: 12, marginBottom: 16 }}>
        <span style={{ fontSize: '1.4rem' }}>🔍</span>
        <div>
          <div style={{ color: '#edf3ff', fontSize: '1rem', fontWeight: 700 }}>Scanner Bot Alerts</div>
          <div style={{ color: '#64748b', fontSize: '0.78rem' }}>Control which scanners send alerts to the IntellectScanBot Telegram channel</div>
        </div>
        <div style={{ marginLeft: 'auto', display: 'flex', gap: 8 }}>
          <span style={{ color: '#4ade80', fontSize: '0.82rem', fontWeight: 700 }}>{enabledCount} ON</span>
          <span style={{ color: '#64748b', fontSize: '0.82rem' }}>/</span>
          <span style={{ color: '#f87171', fontSize: '0.82rem', fontWeight: 700 }}>{scanners.length - enabledCount} OFF</span>
        </div>
      </div>

      <div style={{ display: 'flex', gap: 8, marginBottom: 12 }}>
        <input type="text" value={filter} onChange={e => setFilter(e.target.value)} placeholder="Filter scanners..."
          style={{ flex: 1, background: '#0f172a', border: '1px solid #1e293b', borderRadius: 8, padding: '6px 12px', color: '#e2e8f0', fontSize: '0.82rem', outline: 'none' }} />
        <button onClick={() => toggleAll(true)} disabled={saving}
          style={{ background: 'rgba(74,222,128,0.08)', border: '1px solid rgba(74,222,128,0.2)', borderRadius: 8, padding: '6px 14px', color: '#4ade80', fontSize: '0.78rem', fontWeight: 700, cursor: 'pointer' }}>
          Enable All
        </button>
        <button onClick={() => toggleAll(false)} disabled={saving}
          style={{ background: 'rgba(248,113,113,0.08)', border: '1px solid rgba(248,113,113,0.2)', borderRadius: 8, padding: '6px 14px', color: '#f87171', fontSize: '0.78rem', fontWeight: 700, cursor: 'pointer' }}>
          Disable All
        </button>
      </div>

      {Object.entries(groups).map(([group, items]) => (
        <div key={group} style={{ marginBottom: 14 }}>
          <div style={{ color: groupColors[group] || '#94a3b8', fontSize: '0.78rem', fontWeight: 800, letterSpacing: '0.5px', marginBottom: 6, borderLeft: `3px solid ${groupColors[group] || '#475569'}`, paddingLeft: 8 }}>
            {group} ({items.filter(s => s.enabled).length}/{items.length})
          </div>
          <div style={{ display: 'flex', flexWrap: 'wrap', gap: 6 }}>
            {items.map(s => (
              <button key={s.scanner_name} onClick={() => toggle(s.scanner_name, !s.enabled)} disabled={saving}
                style={{
                  background: s.enabled ? 'rgba(74,222,128,0.06)' : 'rgba(30,41,59,0.5)',
                  border: `1px solid ${s.enabled ? 'rgba(74,222,128,0.2)' : 'rgba(30,41,59,0.5)'}`,
                  borderRadius: 8, padding: '5px 10px', cursor: 'pointer',
                  color: s.enabled ? '#4ade80' : '#475569',
                  fontSize: '0.76rem', fontWeight: 600, fontFamily: 'ui-monospace, monospace',
                  transition: 'all 0.15s',
                }}>
                {s.enabled ? '✅' : '⬜'} {s.scanner_name}
              </button>
            ))}
          </div>
        </div>
      ))}
    </div>
  )
}

// ═══════════════════════════════════════════════════════════════════
// NOTIFICATIONS SECTION
// ═══════════════════════════════════════════════════════════════════

function NotificationsSection({ env, onConfigChanged, showToast, registerSave }: ConfigSectionProps) {
  const editor = useDomainDraftEditor({
    domain: 'notifications',
    env,
    onConfigChanged,
    showToast,
    registerSave,
    successMessage: 'Notification settings saved',
    beforeSave: merged => {
      const next = deepClone(merged)
      const telegramToken = getByPath(next, 'telegram.bot_token')
      const emailPassword = getByPath(next, 'email.password')
      if (typeof telegramToken === 'string' && telegramToken.startsWith('****')) {
        setByPath(next, 'telegram.bot_token', '__UNCHANGED__')
      }
      if (typeof emailPassword === 'string' && emailPassword.startsWith('****')) {
        setByPath(next, 'email.password', '__UNCHANGED__')
      }
      return next
    },
  })
  const testTelegramMutation = useTestTelegram(env)
  const testEmailMutation = useTestEmail(env)
  const [activeTab, setActiveTab] = useState<'telegram' | 'email' | 'alerts' | 'sounds'>('telegram')
  const [showTelegramToken, setShowTelegramToken] = useState(false)
  const [showEmailPassword, setShowEmailPassword] = useState(false)
  // Sound prefs (localStorage-based, no backend needed)
  const [soundPrefs, setSoundPrefsState] = useState(() => getSoundPrefs())
  const [soundChoices, setSoundChoicesState] = useState(() => getSoundChoices())

  const testTelegram = async () => {
    try {
      await testTelegramMutation.mutateAsync()
      showToast('ok', 'Test Telegram sent')
    } catch (e: unknown) { showToast('err', (e as Error).message || 'Test failed') }
  }

  const testEmail = async () => {
    try {
      await testEmailMutation.mutateAsync()
      showToast('ok', 'Test email sent')
    } catch (e: unknown) { showToast('err', (e as Error).message || 'Test failed') }
  }

  if (editor.isLoading) return <div className="scanner-loading">Loading notifications...</div>
  if (editor.error) return <div className="scanner-loading">Unable to load notifications: {(editor.error as Error).message}</div>

  const getBool = (path: string, fallback = false) => asBoolean(editor.getValue(path, fallback), fallback)
  const getText = (path: string, fallback = '') => asString(editor.getValue(path, fallback), fallback)
  const getNum = (path: string, fallback = 0) => asNumber(editor.getValue(path, fallback), fallback)
  const telegramEnabled = getBool('telegram.enabled', true)
  const emailEnabled = getBool('email.enabled', true)
  const emailRecipients = Array.isArray(editor.getValue('email.to_addrs'))
    ? (editor.getValue('email.to_addrs') as unknown[]).map(item => String(item)).join(', ')
    : String(editor.getValue('email.to_addrs') || '')
  // ─── Alert Routing Matrix — 100% sourced from alert_manager.py audit ───────
  // Every send_ method checked for: _tg_on.get(), _email_on.get(), skip_email, force_email
  //
  // tgKey      : key in _tg_on.get(key)  — null if no gate exists
  // emailKey   : key in _email_on.get(key) — null if email is hardcoded
  // tgAlways   : Telegram fires unconditionally (no _tg_on gate in code)
  // emailAlways: email fires unconditionally (force_email=True, no skip_email)
  // emailNever : email hardcoded skip_email=True — config key has no effect
  // tgShared   : this row shares its tgKey with other rows in the same group
  // perCall    : delivery controlled by per-invocation flag, not global config

  type AlertRow = {
    tgKey: string | null; emailKey: string | null
    tgAlways?: boolean; emailAlways?: boolean; emailNever?: boolean
    tgShared?: boolean; perCall?: boolean
    icon: string; label: string; desc: string
    group: 'system' | 'trade' | 'risk'
  }

  const alertTypes: AlertRow[] = [
    // ── System ─────────────────────────────────────────────────────────────────────
    // send_startup()          tg: _tg_on["startup"]          email: _email_on["startup"]
    // send_shutdown()         tg: _tg_on["startup"] shared   email: _email_on["shutdown"]
    // send_circuit_breaker()  tg: _tg_on["startup"] shared   email: skip_email=True → Never
    // send_price_feed_failure() tg: _tg_on["startup"] shared email: force_email=True → Always
    { group:'system', tgKey:'startup',  emailKey:'startup',  icon:'🚀', label:'Startup',             desc:'Full health snapshot — prices, chains, scanners on start' },
    { group:'system', tgKey:'startup',  emailKey:'shutdown', icon:'🛑', label:'Shutdown / Reconnect',desc:'Clean stop, connection lost, reconnected', tgShared:true },
    { group:'system', tgKey:'startup',  emailKey:null,       icon:'⚡', label:'Circuit Breaker',     desc:'Freshness circuit open / close', tgShared:true, emailNever:true },
    { group:'system', tgKey:'startup',  emailKey:null,       icon:'🚨', label:'Price Feed Failure',  desc:'Emergency sell on sustained zero-price feed', tgShared:true, emailAlways:true },

    // ── Trade Lifecycle ─────────────────────────────────────────────────────────────
    // send_strategy_decision() tg: _tg_on["strategy_decision"]  email: skip_email=True → Never
    // send_hunter()            tg: _tg_on["hunter"]             email: skip_email=True → Never
    // send_pretrade_calc()     tg: _tg_on["pretrade_calc"]      email: _email_on["pretrade_calc"]
    // send_order(BUY)          tg: _tg_on["order_buy"]          email: force_email=True → Always
    // send_order(SELL)         tg: _tg_on["order_sell"]         email: force_email=True → Always
    // send_order_fail()        tg: _tg_on["order_fail"]         email: force_email=True → Always
    // send_order_modified()    tg: NO GATE → Always             email: force_email=True → Always
    // send_signal()            tg: _tg_on["signal"]             email: force_email=True → Always
    // send_scanner()           tg: per-call send_telegram flag  email: per-call send_email flag
    { group:'trade', tgKey:'strategy_decision', emailKey:null,            icon:'🎯', label:'Strategy Decisions', desc:'PASS / FAIL for every strategy evaluation', emailNever:true },
    { group:'trade', tgKey:'hunter',            emailKey:null,            icon:'🏹', label:'Hunter Loop',        desc:'WAITING / PATTERN_MATCHED / CONFIRMED / EXPIRED', emailNever:true },
    { group:'trade', tgKey:'pretrade_calc',     emailKey:'pretrade_calc', icon:'🧮', label:'Pre-Trade Calc',     desc:'Sizing, stage, strike, delta before order' },
    { group:'trade', tgKey:'order_buy',         emailKey:null,            icon:'📈', label:'Buy Orders',         desc:'Entry order placed', emailAlways:true },
    { group:'trade', tgKey:'order_sell',        emailKey:null,            icon:'📉', label:'Sell Orders',        desc:'Exit order placed', emailAlways:true },
    { group:'trade', tgKey:'order_fail',        emailKey:null,            icon:'❌', label:'Order Failures',     desc:'Rejected / failed orders with error code', emailAlways:true },
    { group:'trade', tgKey:null,                emailKey:null,            icon:'✏️', label:'Order Modified',     desc:'Loss protection price modification', tgAlways:true, emailAlways:true },
    { group:'trade', tgKey:'signal',            emailKey:null,            icon:'⚡', label:'Signals',            desc:'Raw delta signal fired', emailAlways:true },
    { group:'trade', tgKey:'scanner',           emailKey:null,            icon:'🔍', label:'Scanner Alerts',     desc:'Delivery controlled per-scanner, not by this global toggle', perCall:true, emailNever:true },

    // ── Risk & Protection ───────────────────────────────────────────────────────────
    // send_risk()               tg: _tg_on["risk_warning"]          email: skip_email=True → Never
    // send_premium_alert()      tg: _tg_on["risk_warning"] shared   email: _email_on["premium_alert"]
    // send_safety_floor_placed()tg: _tg_on["risk_warning"] shared   email: skip_email=True → Never
    // send_eod()                tg: _tg_on["eod"]                   email: skip_email=True → Never
    { group:'risk', tgKey:'risk_warning', emailKey:null,            icon:'⚠️', label:'Risk Warnings',  desc:'Breakeven / max-hold triggers', emailNever:true },
    { group:'risk', tgKey:'risk_warning', emailKey:'premium_alert', icon:'💸', label:'Premium Alert',  desc:'20% premium drop threshold hit', tgShared:true },
    { group:'risk', tgKey:'risk_warning', emailKey:null,            icon:'🛡️', label:'Safety Floor',   desc:'50% drop → floor sell order placed', tgShared:true, emailNever:true },
    { group:'risk', tgKey:'eod',          emailKey:null,            icon:'📊', label:'EOD Force Close',desc:'15:55 EOD close', emailNever:true },
  ]

  // Only keys that are actually configurable (not hardcoded Always/Never)
  const configurableTgKeys = [...new Set(
    alertTypes.filter(a => a.tgKey !== null && !a.tgAlways).map(a => a.tgKey as string)
  )]
  const configurableEmailKeys = [...new Set(
    alertTypes.filter(a => a.emailKey !== null).map(a => a.emailKey as string)
  )]

  const allTelegramOn = configurableTgKeys.every(k => getBool(`telegram.send_on.${k}`, true))
  const allEmailOn    = configurableEmailKeys.every(k => getBool(`email.send_on.${k}`, false))

  const toggleAllTelegram = (val: boolean) =>
    configurableTgKeys.forEach(k => editor.updateDraft(`telegram.send_on.${k}`, val))
  const toggleAllEmail = (val: boolean) =>
    configurableEmailKeys.forEach(k => editor.updateDraft(`email.send_on.${k}`, val))

  const GROUP_LABELS: Record<string, string> = {
    system: '⚙️ System',
    trade:  '📋 Trade Lifecycle',
    risk:   '🛡️ Risk & Protection',
  }

  return (
    <div className="notif-section">
      {/* Tabs */}
      <div className="notif-tabs">
        <button className={`notif-tab ${activeTab === 'telegram' ? 'active' : ''}`} onClick={() => setActiveTab('telegram')}>📱 Telegram</button>
        <button className={`notif-tab ${activeTab === 'email' ? 'active' : ''}`} onClick={() => setActiveTab('email')}>📧 Email</button>
        <button className={`notif-tab ${activeTab === 'alerts' ? 'active' : ''}`} onClick={() => setActiveTab('alerts')}>🔔 Alert Types</button>
        <button className={`notif-tab ${activeTab === 'sounds' ? 'active' : ''}`} onClick={() => setActiveTab('sounds')}>🔊 Sounds</button>
      </div>

      {activeTab === 'telegram' && (
        <div className="notif-card">
          <div className="notif-card-header">
            <span className="notif-card-title">Telegram Notifications</span>
            <div className="config-inline-actions">
              <label className="toggle">
                <input type="checkbox" checked={telegramEnabled} onChange={e => editor.updateDraft('telegram.enabled', e.target.checked)} />
                <span className="slider" />
              </label>
              <button className="notif-btn-test" onClick={testTelegram} disabled={editor.isDirty || testTelegramMutation.isPending}>
                {testTelegramMutation.isPending ? 'Sending...' : editor.isDirty ? 'Save Before Test' : '📤 Send Test'}
              </button>
            </div>
          </div>
          <div style={!telegramEnabled ? { opacity: 0.45, pointerEvents: 'none' } : undefined}>
            <div className="notif-row">
              <div className="notif-label">Bot Token<span className="notif-sublabel">From @BotFather</span></div>
              <div className="config-inline-control" style={{ flex: 1 }}>
                <input
                  type={showTelegramToken ? 'text' : 'password'}
                  className="notif-input"
                  style={{ flex: 1 }}
                  value={getText('telegram.bot_token')}
                  onChange={e => editor.updateDraft('telegram.bot_token', e.target.value)}
                  placeholder="123456:ABC-DEF..."
                />
                <button type="button" className="config-mini-btn" onClick={() => setShowTelegramToken(current => !current)}>
                  {showTelegramToken ? 'Hide' : 'Show'}
                </button>
              </div>
            </div>
            <div className="notif-row">
              <div className="notif-label">Chat ID<span className="notif-sublabel">Your chat or group ID</span></div>
              <input type="text" className="notif-input" style={{ flex: 1 }} value={getText('telegram.chat_id')}
                onChange={e => editor.updateDraft('telegram.chat_id', e.target.value)} placeholder="-1001234567890" />
            </div>
            <div className="notif-row">
              <div className="notif-label">Scanner Channel<span className="notif-sublabel">Optional per-channel routing</span></div>
              <input type="text" className="notif-input" style={{ flex: 1 }} value={getText('telegram.channels.scanners')}
                onChange={e => editor.updateDraft('telegram.channels.scanners', e.target.value)} placeholder="@scanner_channel" />
            </div>
            <div className="notif-row">
              <div className="notif-label">Strategy Channel</div>
              <input type="text" className="notif-input" style={{ flex: 1 }} value={getText('telegram.channels.strategy')}
                onChange={e => editor.updateDraft('telegram.channels.strategy', e.target.value)} placeholder="@strategy_channel" />
            </div>
            <div className="notif-row">
              <div className="notif-label">Orders Channel</div>
              <input type="text" className="notif-input" style={{ flex: 1 }} value={getText('telegram.channels.orders')}
                onChange={e => editor.updateDraft('telegram.channels.orders', e.target.value)} placeholder="@orders_channel" />
            </div>
          </div>
          <div className="config-help-box" style={{ marginTop: 12 }}>
            Setup guide: create a bot with <strong>@BotFather</strong>, copy the bot token, then use <strong>@userinfobot</strong> to retrieve your chat ID.
          </div>
        </div>
      )}

      {activeTab === 'email' && (
        <div className="notif-card">
          <div className="notif-card-header">
            <span className="notif-card-title">Email Notifications</span>
            <div className="config-inline-actions">
              <label className="toggle">
                <input type="checkbox" checked={emailEnabled} onChange={e => editor.updateDraft('email.enabled', e.target.checked)} />
                <span className="slider" />
              </label>
              <button className="notif-btn-test" onClick={testEmail} disabled={editor.isDirty || testEmailMutation.isPending}>
                {testEmailMutation.isPending ? 'Sending...' : editor.isDirty ? 'Save Before Test' : '📤 Send Test'}
              </button>
            </div>
          </div>
          <div style={!emailEnabled ? { opacity: 0.45, pointerEvents: 'none' } : undefined}>
            <div className="notif-row">
              <div className="notif-label">SMTP Host</div>
              <div className="config-inline-control" style={{ flex: 1 }}>
                <input type="text" className="notif-input" style={{ flex: 1 }} value={getText('email.smtp_host')}
                  onChange={e => editor.updateDraft('email.smtp_host', e.target.value)} placeholder="smtp.gmail.com" />
                <button type="button" className="config-mini-btn" onClick={() => { editor.updateDraft('email.smtp_host', 'smtp.gmail.com'); editor.updateDraft('email.smtp_port', 587) }}>Gmail</button>
                <button type="button" className="config-mini-btn" onClick={() => { editor.updateDraft('email.smtp_host', 'smtp.office365.com'); editor.updateDraft('email.smtp_port', 587) }}>Outlook</button>
              </div>
            </div>
            <div className="notif-row">
              <div className="notif-label">SMTP Port</div>
              <div className="config-inline-control">
                <input type="number" className="notif-input" style={{ width: 100 }} value={getNum('email.smtp_port', 587)}
                  onChange={e => editor.updateDraft('email.smtp_port', Number(e.target.value))} />
                <button type="button" className="config-mini-btn" onClick={() => editor.updateDraft('email.smtp_port', 587)}>TLS 587</button>
                <button type="button" className="config-mini-btn" onClick={() => editor.updateDraft('email.smtp_port', 465)}>SSL 465</button>
              </div>
            </div>
            <div className="notif-row">
              <div className="notif-label">Username</div>
              <input type="email" className="notif-input" style={{ flex: 1 }} value={getText('email.username')}
                onChange={e => editor.updateDraft('email.username', e.target.value)} placeholder="your@email.com" />
            </div>
            <div className="notif-row">
              <div className="notif-label">Password</div>
              <div className="config-inline-control" style={{ flex: 1 }}>
                <input
                  type={showEmailPassword ? 'text' : 'password'}
                  className="notif-input"
                  style={{ flex: 1 }}
                  value={getText('email.password')}
                  onChange={e => editor.updateDraft('email.password', e.target.value)}
                  placeholder="App password"
                />
                <button type="button" className="config-mini-btn" onClick={() => setShowEmailPassword(current => !current)}>
                  {showEmailPassword ? 'Hide' : 'Show'}
                </button>
              </div>
            </div>
            <div className="notif-row">
              <div className="notif-label">To Address(es)<span className="notif-sublabel">Comma-separated</span></div>
              <input type="text" className="notif-input" style={{ flex: 1 }} value={emailRecipients}
                onChange={e => editor.updateDraft('email.to_addrs', e.target.value.split(',').map(item => item.trim()).filter(Boolean))} placeholder="you@email.com" />
            </div>
          </div>
          <div className="config-help-box" style={{ marginTop: 12 }}>
            Gmail tip: enable 2-Step Verification, create an App Password, and use that app password here instead of your normal inbox password.
          </div>
        </div>
      )}

      {activeTab === 'alerts' && (
        <div className="notif-card">
          <div className="notif-card-header">
            <span className="notif-card-title">Alert Routing Matrix</span>
            <span className="notif-sublabel" style={{ marginLeft: 8 }}>Every alert event in the system — control each channel independently</span>
          </div>

          {/* Column header + master toggles */}
          <div className="notif-matrix-header-row">
            <div className="notif-matrix-label-col">
              <span style={{ fontSize: 9, color: '#475569', textTransform: 'uppercase', letterSpacing: '0.5px' }}>Event</span>
            </div>
            <div className="notif-matrix-ch-header">
              <span className="notif-ch-badge notif-ch-tg">📱 Telegram</span>
              <label className="toggle toggle-sm" title="Toggle all configurable Telegram alerts">
                <input type="checkbox" checked={allTelegramOn} onChange={e => toggleAllTelegram(e.target.checked)} />
                <span className="slider" />
              </label>
            </div>
            <div className="notif-matrix-ch-header">
              <span className="notif-ch-badge notif-ch-em">📧 Email</span>
              <label className="toggle toggle-sm" title="Toggle all configurable Email alerts">
                <input type="checkbox" checked={allEmailOn} onChange={e => toggleAllEmail(e.target.checked)} />
                <span className="slider" />
              </label>
            </div>
          </div>

          {/* Rows grouped by category */}
          <div className="notif-matrix-table">
            {(['system', 'trade', 'risk'] as const).map(group => (
              <div key={group} className="notif-matrix-group">
                {/* Group header */}
                <div className="notif-matrix-group-header">
                  <span>{GROUP_LABELS[group]}</span>
                </div>

                {alertTypes.filter(a => a.group === group).map((item, idx) => {
                  // ── Telegram cell ──────────────────────────────────────────
                  const tgOn       = item.tgKey ? getBool(`telegram.send_on.${item.tgKey}`, true) : false
                  const tgIsAlways = !!item.tgAlways
                  const tgIsPerCall= !!item.perCall
                  // tgKey present and not always = configurable toggle
                  const tgIsToggle = !!item.tgKey && !item.tgAlways

                  // ── Email cell ─────────────────────────────────────────────
                  const emOn       = item.emailKey ? getBool(`email.send_on.${item.emailKey}`, false) : false
                  const emIsAlways = !!item.emailAlways && !item.emailKey
                  const emIsNever  = !!item.emailNever
                  const emIsPerCall= !!item.perCall
                  const emIsToggle = !!item.emailKey && !item.emailNever

                  return (
                    <div key={`${group}-${item.tgKey ?? 'always'}-${item.emailKey ?? 'none'}-${idx}`} className="notif-matrix-row">
                      {/* Label */}
                      <div className="notif-matrix-label-col">
                        <span className="notif-alert-icon">{item.icon}</span>
                        <div>
                          <div className="notif-alert-label">{item.label}</div>
                          <div className="notif-alert-desc">{item.desc}</div>
                          {item.tgShared && item.tgKey && (
                            <div className="notif-alert-note">🔗 Telegram key: <code>{item.tgKey}</code></div>
                          )}
                        </div>
                      </div>

                      {/* Telegram cell */}
                      <div className="notif-matrix-cell">
                        {tgIsAlways ? (
                          <span className="notif-cell-always" title="No config gate — always fires in code">Always</span>
                        ) : tgIsPerCall ? (
                          <span className="notif-cell-percall" title="Controlled per-scanner, not by global config">Per-scanner</span>
                        ) : tgIsToggle ? (
                          <>
                            <label className="toggle toggle-sm">
                              <input type="checkbox" checked={tgOn}
                                onChange={e => editor.updateDraft(`telegram.send_on.${item.tgKey}`, e.target.checked)} />
                              <span className="slider" />
                            </label>
                            <span className={`notif-cell-status ${tgOn ? 'on' : 'off'}`}>{tgOn ? 'On' : 'Off'}</span>
                            {item.tgShared && <span className="notif-cell-linked" title="Shared key — affects all linked rows">🔗</span>}
                          </>
                        ) : (
                          <span className="notif-cell-na">—</span>
                        )}
                      </div>

                      {/* Email cell */}
                      <div className="notif-matrix-cell">
                        {emIsAlways ? (
                          <span className="notif-cell-always" title="force_email=True in code — always fires">Always</span>
                        ) : emIsNever ? (
                          <span className="notif-cell-never" title="skip_email=True hardcoded — email never fires">Never</span>
                        ) : emIsPerCall ? (
                          <span className="notif-cell-percall" title="Controlled per-scanner call">Per-scanner</span>
                        ) : emIsToggle ? (
                          <>
                            <label className="toggle toggle-sm">
                              <input type="checkbox" checked={emOn}
                                onChange={e => editor.updateDraft(`email.send_on.${item.emailKey}`, e.target.checked)} />
                              <span className="slider" />
                            </label>
                            <span className={`notif-cell-status ${emOn ? 'on' : 'off'}`}>{emOn ? 'On' : 'Off'}</span>
                          </>
                        ) : (
                          <span className="notif-cell-na">—</span>
                        )}
                      </div>
                    </div>
                  )
                })}
              </div>
            ))}
          </div>

          <div className="config-help-box" style={{ marginTop: 12 }}>
            <strong>Toggle</strong> = configurable via config key. &nbsp;
            <strong>Always</strong> = hardcoded in alert_manager.py — no config key. &nbsp;
            <strong>Never</strong> = skip_email=True hardcoded — email never fires. &nbsp;
            <strong>Per-scanner</strong> = each scanner controls its own delivery flag. &nbsp;
            <strong>🔗</strong> = multiple events share one config key — toggling one affects all linked rows.
          </div>
        </div>
      )}

      {activeTab === 'sounds' && (
        <div className="notif-card">
          <div className="notif-card-header">
            <span className="notif-card-title">Sound Notifications</span>
            <span className="notif-sublabel" style={{ marginLeft: 8 }}>Pick a chime for each event — click a chip to select &amp; preview</span>
          </div>

          <div
            style={{
              margin: '4px 0 14px', padding: '8px 12px', borderRadius: 8,
              background: 'rgba(74,222,128,0.08)', border: '1px solid rgba(74,222,128,0.3)',
              fontSize: 11, color: '#4ade80', fontWeight: 600,
            }}
          >
            ✓ Sound choices save automatically to this browser — the “Save Section” button below is not needed for sounds.
          </div>

          {([
            { key: 'orders' as TradeSoundCategory, icon: '📋', label: 'Order Submitted', desc: 'Plays when an order is accepted by the broker' },
            { key: 'fills' as TradeSoundCategory, icon: '🟢', label: 'Buy Filled', desc: 'Plays when a buy order fills' },
            { key: 'sells' as TradeSoundCategory, icon: '💰', label: 'Sell Filled / Closed', desc: 'Plays when a position is closed' },
            { key: 'rejections' as TradeSoundCategory, icon: '❌', label: 'Order Rejected', desc: 'Plays when an order is rejected or fails' },
          ]).map(item => (
            <div key={item.key} style={{ marginBottom: 14, paddingBottom: 14, borderBottom: '1px solid rgba(148,163,184,0.12)' }}>
              {/* Header row: label + on/off */}
              <div style={{ display: 'flex', alignItems: 'center', gap: 10, marginBottom: 8 }}>
                <span className="notif-alert-icon">{item.icon}</span>
                <div style={{ flex: 1 }}>
                  <div className="notif-alert-label">{item.label}</div>
                  <div className="notif-alert-desc">{item.desc}</div>
                </div>
                <label className="toggle toggle-sm">
                  <input
                    type="checkbox"
                    checked={soundPrefs[item.key]}
                    onChange={e => {
                      const next = { ...soundPrefs, [item.key]: e.target.checked }
                      setSoundPrefsState(next)
                      setSoundPrefs(next)
                      showToast('ok', `${item.label}: sound ${e.target.checked ? 'enabled' : 'muted'}`)
                    }}
                  />
                  <span className="slider" />
                </label>
                <span className={`notif-cell-status ${soundPrefs[item.key] ? 'on' : 'off'}`}>
                  {soundPrefs[item.key] ? 'On' : 'Off'}
                </span>
              </div>

              {/* Preset chips */}
              <div
                style={{
                  display: 'grid',
                  gridTemplateColumns: 'repeat(auto-fill, minmax(150px, 1fr))',
                  gap: 6,
                  opacity: soundPrefs[item.key] ? 1 : 0.4,
                  pointerEvents: soundPrefs[item.key] ? 'auto' : 'none',
                }}
              >
                {SOUND_PRESETS.map(preset => {
                  const selected = soundChoices[item.key] === preset.id
                  return (
                    <button
                      key={preset.id}
                      type="button"
                      title={preset.desc}
                      onClick={() => {
                        const next = { ...soundChoices, [item.key]: preset.id }
                        setSoundChoicesState(next)
                        setSoundChoice(item.key, preset.id)
                        tradeSounds.testPreset(preset.id)
                        showToast('ok', `${item.label}: ${preset.label} saved`)
                      }}
                      style={{
                        textAlign: 'left',
                        padding: '7px 10px',
                        borderRadius: 7,
                        cursor: 'pointer',
                        background: selected ? 'rgba(74,222,128,0.12)' : 'rgba(148,163,184,0.06)',
                        border: `1px solid ${selected ? 'rgba(74,222,128,0.55)' : 'rgba(148,163,184,0.18)'}`,
                        transition: 'all 0.1s ease',
                      }}
                    >
                      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 4 }}>
                        <span style={{ fontWeight: 700, fontSize: 11, color: selected ? '#4ade80' : '#cbd5e1' }}>
                          {preset.label}
                        </span>
                        <span style={{ fontSize: 9, color: selected ? '#4ade80' : '#64748b' }}>
                          {selected ? '●' : '▶'}
                        </span>
                      </div>
                    </button>
                  )
                })}
              </div>
            </div>
          ))}

          <div className="config-help-box" style={{ marginTop: 4 }}>
            Sounds are synthesized in-browser (Web Audio API) — no files needed. Works for all brokers (IBKR, Tradier, Tastytrade).
            Choose <strong>Silent</strong> to mute a specific event. First click on the page may be needed to unlock audio (browser policy).
          </div>
        </div>
      )}

      <LegacySaveArea isDirty={editor.isDirty} onSave={editor.save} disabled={editor.saveMutation.isPending} pending={editor.saveMutation.isPending} />
    </div>
  )
}

// ═══════════════════════════════════════════════════════════════════
// BACKEND OFFLINE OVERLAY
// ═══════════════════════════════════════════════════════════════════

/**
 * BackendOfflineOverlay
 *
 * Shows over the config panel content when the backend stops responding
 * (e.g. TWS logged out, reconnect loop blocking FastAPI).
 * Gives the user one clear action: restart the system.
 */
function BackendOfflineOverlay({ onRestart }: { onRestart: () => void }) {
  const [restarting, setRestarting] = useState(false)

  const handleRestart = async () => {
    if (!confirm('Restart the system?\n\nThe backend will go offline for ~15 seconds.')) return
    setRestarting(true)
    try {
      await fetch('/api/system/restart', { method: 'POST' })
    } catch { /* backend going down causes an error — expected */ }
    // Poll until backend returns, then reload
    let attempts = 0
    const poll = () => setTimeout(async () => {
      attempts++
      if (attempts > 40) { setRestarting(false); return }
      try {
        const resp = await fetch('/api/health')
        if (resp.ok) window.location.reload()
        else poll()
      } catch { poll() }
    }, 3000)
    setTimeout(poll, 5000)
  }

  return (
    <div style={{
      position: 'absolute', inset: 0, zIndex: 200,
      background: 'rgba(7,12,22,0.92)',
      backdropFilter: 'blur(6px)',
      display: 'flex', alignItems: 'center', justifyContent: 'center',
      borderRadius: 10,
    }}>
      <div style={{
        textAlign: 'center',
        display: 'flex', flexDirection: 'column', alignItems: 'center', gap: 14,
        maxWidth: 360, padding: '0 20px',
      }}>
        <div style={{
          width: 56, height: 56, borderRadius: '50%',
          background: 'rgba(239,68,68,0.12)',
          border: '2px solid rgba(239,68,68,0.35)',
          display: 'flex', alignItems: 'center', justifyContent: 'center',
          fontSize: 24,
          animation: 'pulse 2s ease-in-out infinite',
        }}>
          🔌
        </div>
        <div>
          <div style={{ fontSize: 15, fontWeight: 700, color: '#f87171', marginBottom: 6 }}>
            Backend not responding
          </div>
          <div style={{ fontSize: 12, color: '#94a3b8', lineHeight: 1.6 }}>
            The config panel timed out. This usually means the IBKR reconnect
            loop is blocking the server. Restart the system to recover.
          </div>
        </div>
        <button
          onClick={handleRestart}
          disabled={restarting}
          style={{
            padding: '10px 28px', borderRadius: 8,
            background: restarting
              ? 'rgba(59,130,246,0.12)'
              : 'linear-gradient(135deg, rgba(239,68,68,0.15) 0%, rgba(220,38,38,0.25) 100%)',
            border: `1px solid ${restarting ? 'rgba(59,130,246,0.3)' : 'rgba(239,68,68,0.45)'}`,
            color: restarting ? '#60a5fa' : '#f87171',
            fontSize: 13, fontWeight: 700, cursor: restarting ? 'progress' : 'pointer',
            display: 'flex', alignItems: 'center', gap: 8,
          }}
        >
          {restarting ? '⏳ Restarting...' : '↺ Restart System'}
        </button>
        <div style={{ fontSize: 10, color: '#475569' }}>
          Or run: <code style={{ background: '#0f172a', padding: '2px 6px', borderRadius: 4, color: '#94a3b8' }}>
            ./scripts/start_intellect.sh restart
          </code>
        </div>
      </div>
    </div>
  )
}

// ═══════════════════════════════════════════════════════════════════
// ENVIRONMENT SWITCH WIZARD MODAL
// ═══════════════════════════════════════════════════════════════════

type SwitchWizardCheck = {
  name: string
  passed: boolean
  expected: string
  actual: string
  description: string
}

type SwitchWizardProps = {
  fromEnv: string
  toEnv: string
  checks: SwitchWizardCheck[]
  prefightPassed: boolean
  prefightWarning?: string
  onConfirm: (restart: boolean) => void
  onCancel: () => void
  isLoading: boolean
}

/**
 * SwitchWizardModal
 *
 * Replaces the raw window.confirm() for environment switching.
 * Shows two labelled side-by-side tracks:
 *   ① TWS Side  — what you must do in IBKR Trader Workstation first
 *   ② UI Side   — what Kiro will do when you click Confirm
 *
 * For Paper → Live it also runs the live-readiness preflight checks
 * and shows pass/fail badges before the user commits.
 */
function SwitchWizardModal({
  fromEnv,
  toEnv,
  checks,
  prefightPassed,
  prefightWarning,
  onConfirm,
  onCancel,
  isLoading,
}: SwitchWizardProps) {
  const isPaperToLive = fromEnv === 'paper' && toEnv === 'live'
  const toLive = toEnv === 'live'
  const accentColor = toLive ? '#c9a84c' : '#22c55e'
  const accentDim = toLive ? 'rgba(201,168,76,0.12)' : 'rgba(34,197,94,0.10)'
  const accentBorder = toLive ? 'rgba(201,168,76,0.35)' : 'rgba(34,197,94,0.3)'

  // TWS-side steps depend on direction
  const twsSteps = toLive
    ? [
        { icon: '1', text: 'Open IBKR Trader Workstation (TWS) or IB Gateway for your Live account.' },
        { icon: '2', text: 'Confirm TWS is running on port 7496 (Live). Check under File → Global Configuration → API → Settings.' },
        { icon: '3', text: 'Make sure "Enable ActiveX and Socket Clients" is checked in TWS API settings.' },
        { icon: '4', text: 'Verify your Live account is logged in (not paper — paper uses port 7497).' },
      ]
    : [
        { icon: '1', text: 'Open IBKR Trader Workstation (TWS) or IB Gateway for your Paper account.' },
        { icon: '2', text: 'Confirm TWS is running on port 7497 (Paper). Check under File → Global Configuration → API → Settings.' },
        { icon: '3', text: 'Make sure "Enable ActiveX and Socket Clients" is checked in TWS API settings.' },
      ]

  // UI-side steps
  const uiSteps = [
    { icon: 'A', text: `Save any unsaved config changes for ${toEnv.toUpperCase()}.` },
    { icon: 'B', text: `Kiro will restart the trading engine and reconnect to IBKR on port ${toLive ? '7496' : '7497'}.` },
    { icon: 'C', text: 'This page will reload automatically once the backend is back online (~15 seconds).' },
    ...(isPaperToLive ? [{ icon: 'D', text: 'Dry Run will be enabled by default. Click "Go Live" in the top bar only when you are ready to trade with real money.' }] : []),
  ]

  const failedChecks = checks.filter(c => !c.passed)
  const hasBlockers = isPaperToLive && !prefightPassed && failedChecks.length > 0

  return (
    <div
      onClick={onCancel}
      style={{
        position: 'fixed', inset: 0, zIndex: 10100,
        background: 'rgba(0,0,0,0.72)',
        display: 'flex', alignItems: 'center', justifyContent: 'center',
        backdropFilter: 'blur(4px)',
      }}
    >
      <div
        onClick={e => e.stopPropagation()}
        style={{
          width: 'min(820px, 94vw)',
          background: 'linear-gradient(160deg, #0b1120 0%, #0f1a2e 100%)',
          border: `1px solid ${accentBorder}`,
          borderRadius: 14,
          boxShadow: `0 24px 64px rgba(0,0,0,0.6), 0 0 0 1px ${accentBorder}`,
          padding: '28px 32px',
          display: 'flex',
          flexDirection: 'column',
          gap: 20,
        }}
      >
        {/* Header */}
        <div style={{ display: 'flex', alignItems: 'center', gap: 14 }}>
          <div style={{
            width: 44, height: 44, borderRadius: 10,
            background: accentDim, border: `1px solid ${accentBorder}`,
            display: 'flex', alignItems: 'center', justifyContent: 'center',
            fontSize: 22,
          }}>
            {toLive ? '💰' : '📝'}
          </div>
          <div>
            <div style={{ fontSize: 16, fontWeight: 700, color: '#e2e8f0', letterSpacing: 0.2 }}>
              Switch to {toEnv.toUpperCase()}
            </div>
            <div style={{ fontSize: 11, color: '#64748b', marginTop: 2 }}>
              From {fromEnv.toUpperCase()} → {toEnv.toUpperCase()} · Full system restart required
            </div>
          </div>
        </div>

        {/* Preflight checks (Paper→Live only) */}
        {isPaperToLive && checks.length > 0 && (
          <div style={{
            background: hasBlockers ? 'rgba(239,68,68,0.06)' : 'rgba(34,197,94,0.06)',
            border: `1px solid ${hasBlockers ? 'rgba(239,68,68,0.25)' : 'rgba(34,197,94,0.2)'}`,
            borderRadius: 8, padding: '12px 14px',
          }}>
            <div style={{
              fontSize: 10, fontWeight: 700, letterSpacing: 0.8,
              color: hasBlockers ? '#f87171' : '#4ade80',
              marginBottom: 8,
              textTransform: 'uppercase',
            }}>
              {hasBlockers ? `⛔ ${failedChecks.length} preflight check(s) failed` : '✅ All preflight checks passed'}
            </div>
            <div style={{ display: 'flex', flexDirection: 'column', gap: 5 }}>
              {checks.map(c => (
                <div key={c.name} style={{
                  display: 'flex', alignItems: 'flex-start', gap: 8,
                  opacity: c.passed ? 0.7 : 1,
                }}>
                  <span style={{ fontSize: 11, marginTop: 1, flexShrink: 0 }}>
                    {c.passed ? '✓' : '✗'}
                  </span>
                  <div>
                    <span style={{ fontSize: 11, color: c.passed ? '#86efac' : '#fca5a5', fontWeight: 600 }}>
                      {c.name.replace(/_/g, ' ')}
                    </span>
                    {!c.passed && (
                      <span style={{ fontSize: 10, color: '#94a3b8', marginLeft: 6 }}>
                        Expected {c.expected}, got {c.actual}
                      </span>
                    )}
                    <div style={{ fontSize: 10, color: '#64748b', marginTop: 1 }}>{c.description}</div>
                  </div>
                </div>
              ))}
            </div>
          </div>
        )}

        {/* Warning when preflight service not available */}
        {prefightWarning && (
          <div style={{
            background: 'rgba(234,179,8,0.07)',
            border: '1px solid rgba(234,179,8,0.25)',
            borderRadius: 8, padding: '8px 12px',
            fontSize: 11, color: '#fbbf24',
          }}>
            ⚠ {prefightWarning}
          </div>
        )}

        {/* Two-column steps */}
        <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 14 }}>

          {/* TWS Side */}
          <div style={{
            background: 'rgba(15,23,42,0.7)',
            border: '1px solid #1e293b',
            borderRadius: 10, padding: '16px 18px',
          }}>
            <div style={{
              display: 'flex', alignItems: 'center', gap: 8,
              marginBottom: 14,
            }}>
              <div style={{
                padding: '3px 9px', borderRadius: 6,
                background: 'rgba(59,130,246,0.12)',
                border: '1px solid rgba(59,130,246,0.3)',
                fontSize: 9, fontWeight: 700, color: '#60a5fa',
                letterSpacing: 0.8, textTransform: 'uppercase',
              }}>
                ① TWS Side
              </div>
              <span style={{ fontSize: 10, color: '#475569' }}>Do this first, in IBKR</span>
            </div>
            <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
              {twsSteps.map(step => (
                <div key={step.icon} style={{ display: 'flex', gap: 10, alignItems: 'flex-start' }}>
                  <div style={{
                    width: 20, height: 20, borderRadius: 5, flexShrink: 0,
                    background: 'rgba(59,130,246,0.15)',
                    border: '1px solid rgba(59,130,246,0.3)',
                    display: 'flex', alignItems: 'center', justifyContent: 'center',
                    fontSize: 9, fontWeight: 700, color: '#60a5fa',
                  }}>
                    {step.icon}
                  </div>
                  <span style={{ fontSize: 11, color: '#94a3b8', lineHeight: 1.5 }}>{step.text}</span>
                </div>
              ))}
            </div>
          </div>

          {/* UI Side */}
          <div style={{
            background: accentDim,
            border: `1px solid ${accentBorder}`,
            borderRadius: 10, padding: '16px 18px',
          }}>
            <div style={{
              display: 'flex', alignItems: 'center', gap: 8,
              marginBottom: 14,
            }}>
              <div style={{
                padding: '3px 9px', borderRadius: 6,
                background: accentDim,
                border: `1px solid ${accentBorder}`,
                fontSize: 9, fontWeight: 700, color: accentColor,
                letterSpacing: 0.8, textTransform: 'uppercase',
              }}>
                ② UI Side
              </div>
              <span style={{ fontSize: 10, color: '#475569' }}>What Kiro will do</span>
            </div>
            <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
              {uiSteps.map(step => (
                <div key={step.icon} style={{ display: 'flex', gap: 10, alignItems: 'flex-start' }}>
                  <div style={{
                    width: 20, height: 20, borderRadius: 5, flexShrink: 0,
                    background: accentDim,
                    border: `1px solid ${accentBorder}`,
                    display: 'flex', alignItems: 'center', justifyContent: 'center',
                    fontSize: 9, fontWeight: 700, color: accentColor,
                  }}>
                    {step.icon}
                  </div>
                  <span style={{ fontSize: 11, color: '#94a3b8', lineHeight: 1.5 }}>{step.text}</span>
                </div>
              ))}
            </div>
          </div>
        </div>

          {hasBlockers && (
            <div style={{
              padding: '10px 14px', borderRadius: 8,
              background: 'rgba(201,168,76,0.08)',
              border: '1px solid rgba(201,168,76,0.25)',
              fontSize: 11, color: '#fbbf24', lineHeight: 1.6,
              display: 'flex', gap: 10, alignItems: 'flex-start',
            }}>
              <span style={{ flexShrink: 0, marginTop: 1 }}>💡</span>
              <span>
                Click <strong>Edit Config Only</strong> below to load the LIVE config editor, then fix the
                failing checks above (port → 7496, account ID, dry run). Once saved, re-open this wizard
                from the LIVE button to retry the switch.
              </span>
            </div>
          )}

          {/* Action row */}
          <div style={{ display: 'flex', alignItems: 'center', gap: 10, justifyContent: 'flex-end', marginTop: 4 }}>
          <button
            type="button"
            onClick={onCancel}
            disabled={isLoading}
            style={{
              padding: '9px 20px', borderRadius: 8,
              background: 'transparent', border: '1px solid #334155',
              color: '#94a3b8', fontSize: 12, fontWeight: 600, cursor: 'pointer',
            }}
          >
            Cancel
          </button>
          <button
            type="button"
            onClick={() => onConfirm(false)}
            disabled={isLoading}
            title="Open the LIVE config editor — runtime stays on PAPER until you restart"
            style={{
              padding: '9px 20px', borderRadius: 8,
              background: hasBlockers
                ? 'linear-gradient(135deg, rgba(201,168,76,0.12) 0%, rgba(201,168,76,0.2) 100%)'
                : 'rgba(100,116,139,0.12)',
              border: hasBlockers ? '1px solid rgba(201,168,76,0.4)' : '1px solid #334155',
              color: hasBlockers ? '#fbbf24' : '#94a3b8',
              fontSize: 12, fontWeight: hasBlockers ? 700 : 600,
              cursor: isLoading ? 'not-allowed' : 'pointer',
            }}
          >
            {hasBlockers ? '✏️ Fix Config (LIVE editor)' : 'Edit Config Only'}
          </button>
          <button
            type="button"
            onClick={() => onConfirm(true)}
            disabled={isLoading || hasBlockers}
            title={hasBlockers ? 'Fix the failing preflight checks first' : `Switch runtime to ${toEnv.toUpperCase()} and restart`}
            style={{
              padding: '9px 22px', borderRadius: 8,
              background: hasBlockers
                ? 'rgba(100,116,139,0.12)'
                : `linear-gradient(135deg, ${accentColor}22 0%, ${accentColor}33 100%)`,
              border: `1px solid ${hasBlockers ? '#334155' : accentBorder}`,
              color: hasBlockers ? '#64748b' : accentColor,
              fontSize: 12, fontWeight: 700,
              cursor: isLoading || hasBlockers ? 'not-allowed' : 'pointer',
              display: 'flex', alignItems: 'center', gap: 6,
            }}
          >
            {isLoading
              ? '⏳ Switching...'
              : `Switch & Restart → ${toEnv.toUpperCase()}`}
          </button>
        </div>
      </div>
    </div>
  )
}

// ═══════════════════════════════════════════════════════════════════
// MAIN CONFIG PAGE COMPONENT
// ═══════════════════════════════════════════════════════════════════

export default function ConfigPage() {
  // Other pages can deep-link a section (e.g. Manual Orders → Brokers) by setting
  // this key before navigating to #config. Read once, then cleared.
  const [activeSection, setActiveSection] = useState<SectionKey>(() => {
    const wanted = sessionStorage.getItem('intellect_config_open_section')
    if (wanted && SECTION_SPECS.some(s => s.key === wanted)) {
      sessionStorage.removeItem('intellect_config_open_section')
      return wanted as SectionKey
    }
    return 'ib'
  })
  const [selectedEnv, setSelectedEnv] = useState('paper')
  const [search, setSearch] = useState('')
  const [restartRequired, setRestartRequired] = useState(false)
  const [envBootstrapped, setEnvBootstrapped] = useState(false)
  const [exportDialog, setExportDialog] = useState<{ dir: string; summary: Record<string, number> } | null>(null)
  const [notice, setNotice] = useState<{ tone: NoticeTone; message: string } | null>(null)
  const noticeTimerRef = useRef<number | null>(null)

  // ── Switch wizard state ──────────────────────────────────────────
  const [switchWizard, setSwitchWizard] = useState<{
    fromEnv: string
    toEnv: string
    checks: SwitchWizardCheck[]
    prefightPassed: boolean
    prefightWarning?: string
    isLoading: boolean
  } | null>(null)

  // ── Live engines — page-level so ALL sections share the same list ──
  const { data: enginesData } = useHLEngines(selectedEnv)
  const [liveEngines, setLiveEngines] = useState<LiveEngine[]>(
    HUNTERLOOP_ENGINES.map(e => ({ id: e.id, name: e.name, description: (e as any).description ?? (e as any).desc ?? '' }))
  )
  useEffect(() => {
    const apiEngines = enginesData?.data?.engines
    if (apiEngines && apiEngines.length > 0) {
      setLiveEngines(apiEngines.map(e => ({ id: e.id, name: e.name, description: e.description })))
    }
  }, [enginesData])

  // Save registry: sections register their save functions when dirty.
  // "Save & Apply" calls all registered saves before hot-reloading config.
  const pendingSavesRef = useRef<Map<string, () => Promise<void>>>(new Map())
  const registerSave = useCallback((key: string, saveFn: (() => Promise<void>) | null) => {
    if (saveFn) {
      pendingSavesRef.current.set(key, saveFn)
    } else {
      pendingSavesRef.current.delete(key)
    }
  }, [])
  const metaQuery = useConfigMeta(selectedEnv)
  const domainsQuery = useConfigDomains(selectedEnv)
  const exportQuery = useConfigExport(selectedEnv)
  const auditLogQuery = useConfigAuditLog(10, selectedEnv)
  const runtimeStateQuery = useRuntimeState()
  const validateMutation = useValidateConfig(selectedEnv)
  const restartMutation = useRestartConfig(selectedEnv)
  const switchEnvMutation = useSwitchConfigEnvironment()

  useEffect(() => {
    return () => {
      if (noticeTimerRef.current) window.clearTimeout(noticeTimerRef.current)
    }
  }, [])

  const showNotice = (tone: NoticeTone, message: string) => {
    if (noticeTimerRef.current) window.clearTimeout(noticeTimerRef.current)
    setNotice({ tone, message })
    noticeTimerRef.current = window.setTimeout(() => setNotice(null), tone === 'err' ? 15000 : tone === 'warn' ? 5000 : 3200)
  }

  const showToast = (tone: ToastTone, message: string) => {
    if (tone === 'ok') {
      globalToast.success(message)
    } else {
      globalToast.error(message)
    }
  }

  useEffect(() => {
    const activeEnv = metaQuery.data?.data?.active_environment
    if (!envBootstrapped && typeof activeEnv === 'string' && activeEnv) {
      setSelectedEnv(activeEnv)
      setEnvBootstrapped(true)
    }
  }, [envBootstrapped, metaQuery.data?.data?.active_environment])

  // Auto-retry domains when it errors but the runtime is actually online.
  // This handles the case where a stale/errored query persists after the backend
  // has recovered (e.g. after TWS reconnect or after the env-switch wizard).
  // Limited to 5 retries with exponential backoff to prevent infinite loops.
  const domainsRetryCountRef = useRef(0)
  useEffect(() => {
    if (domainsQuery.isError && !domainsQuery.isFetching && !runtimeStateQuery.isError) {
      if (domainsRetryCountRef.current >= 5) return // Stop after 5 attempts
      const delay = Math.min(800 * Math.pow(2, domainsRetryCountRef.current), 10_000)
      const t = setTimeout(() => {
        domainsRetryCountRef.current += 1
        domainsQuery.refetch()
      }, delay)
      return () => clearTimeout(t)
    }
    // Reset retry count on success
    if (!domainsQuery.isError) {
      domainsRetryCountRef.current = 0
    }
  }, [domainsQuery.isError, domainsQuery.isFetching, runtimeStateQuery.isError])

  const activeSpec = SECTION_SPECS.find(s => s.key === activeSection)
  const activeRuntimeEnv = String(runtimeStateQuery.data?.data?.system_summary?.environment || metaQuery.data?.data?.active_environment || selectedEnv).toLowerCase()
  const activeDomainStamp = activeSpec?.domain
    ? domainsQuery.data?.data?.find(domain => domain.name === activeSpec.domain)?.updated_at ?? null
    : null
  const lastAuditStamp = auditLogQuery.data?.data?.[0]?.changed_at ?? null

  const handleConfigChanged = () => {
    setRestartRequired(true)
  }

  const handleEnvSwitch = async (nextEnv: string) => {
    if (nextEnv === selectedEnv || switchEnvMutation.isPending) return

    // If we're already on the right runtime env, just switch editor view silently
    if (nextEnv === activeRuntimeEnv) {
      setSelectedEnv(nextEnv)
      setEnvBootstrapped(true)
      setSearch('')
      try {
        await switchEnvMutation.mutateAsync({ env: nextEnv, restart: false })
      } catch { /* non-critical */ }
      return
    }

    // Otherwise open the wizard modal — fetch live-readiness checks for paper→live
    const isPaperToLive = activeRuntimeEnv === 'paper' && nextEnv === 'live'
    let checks: SwitchWizardCheck[] = []
    let prefightPassed = true
    let prefightWarning: string | undefined

    if (isPaperToLive) {
      try {
        const result = await getLiveReadiness()
        checks = result.data?.checks ?? []
        prefightPassed = result.data?.passed ?? true
        prefightWarning = result.data?.warning
      } catch {
        prefightWarning = 'Could not run preflight checks — proceed with caution.'
      }
    }

    setSwitchWizard({
      fromEnv: activeRuntimeEnv,
      toEnv: nextEnv,
      checks,
      prefightPassed,
      prefightWarning,
      isLoading: false,
    })
  }

  const handleWizardConfirm = async (restart: boolean) => {
    if (!switchWizard) return
    const { toEnv } = switchWizard
    const previousEnv = selectedEnv

    setSwitchWizard(prev => prev ? { ...prev, isLoading: true } : null)
    setSelectedEnv(toEnv)
    setEnvBootstrapped(true)
    setSearch('')

    try {
      const result = await switchEnvMutation.mutateAsync({ env: toEnv, restart })
      setSwitchWizard(null)

      if (restart && result.data?.restarting) {
        showNotice('warn', `Restarting into ${toEnv.toUpperCase()} mode... page will reload in ~15 seconds.`)
        let attempts = 0
        const maxAttempts = 40
        const pollHealth = () => {
          setTimeout(async () => {
            attempts++
            if (attempts > maxAttempts) {
              showToast('err', 'Restart is taking too long. Check logs/main.log for errors.')
              return
            }
            try {
              const resp = await fetch('/api/health')
              if (resp.ok) window.location.reload()
              else pollHealth()
            } catch { pollHealth() }
          }, 3000)
        }
        setTimeout(pollHealth, 5000)
      } else {
        setRestartRequired(true)
        // If there were preflight blockers, navigate to IB Connection so the user
        // can immediately fix port/account/dry-run without hunting through the sidebar.
        const hadBlockers = (switchWizard?.checks ?? []).some(c => !c.passed)
        if (hadBlockers) {
          setActiveSection('ib')
          showNotice('warn', `Editing LIVE config. Fix the preflight issues (IB Connection), then click the LIVE button again to switch & restart.`)
        } else {
          showNotice('ok', `Editing ${toEnv.toUpperCase()} configuration. Apply is required to load it into runtime.`)
        }
      }
    } catch (e: unknown) {
      setSwitchWizard(null)
      const msg = (e as Error).message || ''
      // "Failed to fetch" / network errors after a restart request are expected —
      // the backend process was killed to restart. Treat them as successful restart.
      const isNetworkAbort = msg.toLowerCase().includes('failed to fetch')
        || msg.toLowerCase().includes('network')
        || msg.toLowerCase().includes('aborted')
        || msg.toLowerCase().includes('load failed')
      if (restart && isNetworkAbort) {
        showNotice('warn', `Restarting into ${toEnv.toUpperCase()} mode... page will reload in ~15 seconds.`)
        let attempts = 0
        const maxAttempts = 40
        const pollHealth = () => {
          setTimeout(async () => {
            attempts++
            if (attempts > maxAttempts) {
              showToast('err', 'Restart is taking too long. Check logs/main.log for errors.')
              return
            }
            try {
              const resp = await fetch('/api/health')
              if (resp.ok) window.location.reload()
              else pollHealth()
            } catch { pollHealth() }
          }, 3000)
        }
        setTimeout(pollHealth, 5000)
        return
      }
      setSelectedEnv(previousEnv)
      if (msg.includes('Preflight') || msg.includes('preflight')) {
        showNotice('err', msg)
      } else {
        showToast('err', msg)
      }
    }
  }

  const handleValidate = async () => {
    try {
      const result = await validateMutation.mutateAsync()
      const payload = result.data
      if (payload.valid) {
        showNotice('ok', `Validation passed for ${selectedEnv.toUpperCase()} configuration.`)
        return
      }
      const issues = [...payload.errors, ...payload.warnings].slice(0, 3).map(issue => issue.message).join('; ')
      showToast('err', issues || 'Validation failed')
    } catch (e: unknown) {
      showToast('err', (e as Error).message || 'Validation failed')
    }
  }

  const handleRestart = async () => {
    // ── Save & Apply: auto-save any dirty sections before applying ──
    const pendingSaves = Array.from(pendingSavesRef.current.entries())
    if (pendingSaves.length > 0) {
      showNotice('warn', `Saving ${pendingSaves.length} unsaved section(s)...`)
      try {
        await Promise.all(pendingSaves.map(([, saveFn]) => saveFn()))
      } catch {
        showToast('err', 'Save failed — fix errors before applying')
        return
      }
    }

    // If the selected env differs from the running runtime, a hot reload won't work —
    // we need a full process restart (different IBKR port, connections, state).
    if (selectedEnv !== activeRuntimeEnv) {
      // Validate config for the target environment BEFORE prompting for restart.
      // This prevents triggering a full restart only to fail on bad config.
      try {
        const valResult = await validateMutation.mutateAsync()
        const valPayload = valResult.data
        if (!valPayload.valid) {
          const issues = [...valPayload.errors, ...valPayload.warnings].slice(0, 5).map((issue: any) => issue.message).join('; ')
          showToast('err', `${selectedEnv.toUpperCase()} config has errors: ${issues || 'Validation failed'}`)
          return
        }
      } catch (e: unknown) {
        showToast('err', (e as Error).message || 'Validation failed — fix config before switching')
        return
      }

      // Open the wizard modal to show TWS/UI steps — it will handle the restart
      const isPaperToLive2 = activeRuntimeEnv === 'paper' && selectedEnv === 'live'
      let wizardChecks: SwitchWizardCheck[] = []
      let wizardPrefightPassed = true
      let wizardPrefightWarning: string | undefined

      if (isPaperToLive2) {
        try {
          const result = await getLiveReadiness()
          wizardChecks = result.data?.checks ?? []
          wizardPrefightPassed = result.data?.passed ?? true
          wizardPrefightWarning = result.data?.warning
          if (!wizardPrefightPassed) {
            // Let wizard show what's blocking instead of erroring here
          }
        } catch {
          wizardPrefightWarning = 'Could not run preflight checks — proceed with caution.'
        }
      }

      setSwitchWizard({
        fromEnv: activeRuntimeEnv,
        toEnv: selectedEnv,
        checks: wizardChecks,
        prefightPassed: wizardPrefightPassed,
        prefightWarning: wizardPrefightWarning,
        isLoading: false,
      })
      return
    }

    showNotice('warn', 'Applying configuration...')

    try {
      await restartMutation.mutateAsync()
      setRestartRequired(false)
      globalToast.success(`Config applied to ${selectedEnv.toUpperCase()} runtime ✓`)

      // Poll greeks status — if instrument switched, show progress until ready
      try {
        const { getGreeksStatus } = await import('../../services/api')
        const greeksResp = await getGreeksStatus()
        const greeksData = greeksResp.data
        if (greeksData?.available && !greeksData.ready && greeksData.trade_preference) {
          const instrument = greeksData.trade_preference
          globalToast.success(`Switching to ${instrument}... greeks loading`)
          let attempts = 0
          const maxAttempts = 20 // ~60s max polling
          const pollGreeks = () => {
            setTimeout(async () => {
              attempts++
              if (attempts > maxAttempts) {
                globalToast.error(`${instrument} greeks still loading — check Health page`)
                return
              }
              try {
                const resp = await getGreeksStatus()
                if (resp.data?.ready) {
                  globalToast.success(`${instrument} greeks ready ✓`)
                } else {
                  pollGreeks()
                }
              } catch {
                // Stop polling on error
              }
            }, 3000)
          }
          pollGreeks()
        }
      } catch {
        // Greeks status check failed — non-fatal
      }
    } catch (e: unknown) {
      const applyMsg = (e as Error).message || ''
      // Network errors after a hot-reload apply are unexpected (apply doesn't restart),
      // but treat them the same way as a recoverable transient error.
      const isNetwork = applyMsg.toLowerCase().includes('failed to fetch')
        || applyMsg.toLowerCase().includes('network')
        || applyMsg.toLowerCase().includes('load failed')
      if (isNetwork) {
        showNotice('warn', 'Server briefly unavailable — retrying...')
        setTimeout(() => window.location.reload(), 4000)
      } else {
        globalToast.error(applyMsg || 'Apply failed')
      }
    }
  }

  const handleExport = async () => {
    try {
      const response = exportQuery.data ?? (await exportQuery.refetch()).data
      const exported = response?.data
      if (!exported?.output_dir) {
        showToast('err', 'No config export available')
        return
      }
      setExportDialog({ dir: exported.output_dir, summary: exported.summary || {} })
      showNotice('ok', `Exported ${selectedEnv.toUpperCase()} config bundle.`)
    } catch (e: unknown) {
      showToast('err', (e as Error).message || 'Export failed')
    }
  }

  const searchResults = useMemo(() => {
    const query = search.trim().toLowerCase()
    if (!query) return []

    const byDomain = new Map<string, SectionSpec>()
    SECTION_SPECS.forEach(spec => {
      if (spec.domain) byDomain.set(spec.domain, spec)
    })

    const results: Array<{ key: string; section: SectionKey; sectionLabel: string; label: string; desc: string }> = []
    SECTION_SPECS.forEach(spec => {
      const haystack = `${spec.title} ${spec.group}`.toLowerCase()
      if (haystack.includes(query)) {
        results.push({
          key: `${spec.key}:section`,
          section: spec.key,
          sectionLabel: spec.title,
          label: spec.title,
          desc: spec.group,
        })
      }
    })

    for (const domain of metaQuery.data?.data?.domains || []) {
      const spec = byDomain.get(domain.name)
      if (!spec) continue
      for (const field of domain.fields) {
        const haystack = `${field.key} ${field.label} ${field.description}`.toLowerCase()
        if (!haystack.includes(query)) continue
        results.push({
          key: `${spec.key}:${field.key}`,
          section: spec.key,
          sectionLabel: spec.title,
          label: field.label,
          desc: field.description,
        })
      }
    }

    return results.slice(0, 8)
  }, [metaQuery.data?.data?.domains, search])

  const pendingMessages = [
    ...(restartRequired ? [`Saved changes in ${selectedEnv.toUpperCase()} require apply`] : []),
    ...(selectedEnv !== activeRuntimeEnv ? [`Active runtime is ${activeRuntimeEnv.toUpperCase()}`] : []),
  ]

  const renderContent = () => {
    const sectionProps = { env: selectedEnv, onConfigChanged: handleConfigChanged, showToast, registerSave }
    switch (activeSection) {
      case 'system_mode':
        return <SystemModeSection {...sectionProps} />
      case 'broker_connections':
        return <BrokerConnectionsSection {...sectionProps} onNavigateSection={section => setActiveSection(section as SectionKey)} />
      case 'scanner':
        return <ScannerSection {...sectionProps} />
      case 'veera_strategies':
        return <VeeraStrategiesSection {...sectionProps} onNavigateSection={section => setActiveSection(section as SectionKey)} />
      case 'strategy_lanes':
        return <StrategyLanesSection {...sectionProps} onNavigateSection={section => setActiveSection(section as SectionKey)} />
      // case 'hunter_optimizer' removed — HunterLoop retired
      case 'signal_cooling':
        return <SignalCoolingSection env={selectedEnv} showToast={showToast} />
      case 'signals':
        return <SignalsSection env={selectedEnv} showToast={showToast} />
      case 'notifications':
        return <NotificationsSection {...sectionProps} />
      case 'ui_settings':
        return <UiThemesSection {...sectionProps} />
      case 'ib':
        return <IBConnectionSection {...sectionProps} onEnvSelect={handleEnvSwitch} />
      case 'order':
        return <OrderConfigSection {...sectionProps} />
      case 'options':
        return <OptionsConfigSection {...sectionProps} />
      case 'symbols':
        return <SymbolsConfigSection {...sectionProps} />
      case 'strategy_engine':
        return <StrategyEngineSection {...sectionProps} />
      case 'stoploss':
        return <SystemEodSection {...sectionProps} />
      case 'rapid_shield':
        return <ShieldSection shield="rapid_shield" {...sectionProps} />
      case 'day_shield':
        return <ShieldSection shield="day_shield" {...sectionProps} />
      case 'shield':
        return <ShieldEnginesSection {...sectionProps} />
      case 'spread_shields':
        return <SpreadShieldsSection {...sectionProps} />
      case 'spread_engine':
        return <SpreadEngineConfigSection {...sectionProps} />
      case 'wealth':
        return <WealthConfigSection {...sectionProps} />
      case 'system_tuning':
        return <SystemTuningSection {...sectionProps} />
      case 'rapid_scalper':
        return <RapidScalperSection {...sectionProps} />
      case 'option_strike_scanner':
        return <OptionStrikeScannerSection {...sectionProps} />
      case 'position_watchdog':
        return <PositionWatchdogSection {...sectionProps} />
      case 'db_hygiene':
        return <DBHygieneSection {...sectionProps} />
      case 'broker_reconciler':
        return <BrokerReconcilerSection env={selectedEnv} showToast={showToast} />
      case 'user_management':
        return <UserManagementSection {...sectionProps} />
      case 'release_center':
        return <ReleaseCenterSection {...sectionProps} />
      case 'my_profile':
        return <MyProfileSection {...sectionProps} onNavigateSection={section => setActiveSection(section as SectionKey)} />
      default:
        return <div style={{ color: '#64748b', padding: 20 }}>Select a section from the sidebar</div>
    }
  }

  return (
    <div className="config-console-page">
      <SystemControlBar
        system={{
          environment: activeRuntimeEnv,
          dry_run: runtimeStateQuery.data?.data?.system_summary?.dry_run,
          running: runtimeStateQuery.data?.data?.system_summary?.running,
        }}
        showRestart={true}
        restartRequired={restartRequired || selectedEnv !== activeRuntimeEnv}
      />
      {switchWizard && (
        <SwitchWizardModal
          fromEnv={switchWizard.fromEnv}
          toEnv={switchWizard.toEnv}
          checks={switchWizard.checks}
          prefightPassed={switchWizard.prefightPassed}
          prefightWarning={switchWizard.prefightWarning}
          isLoading={switchWizard.isLoading || switchEnvMutation.isPending}
          onConfirm={handleWizardConfirm}
          onCancel={() => setSwitchWizard(null)}
        />
      )}
      {exportDialog && (
        <div className="config-export-overlay" onClick={() => setExportDialog(null)}>
          <div className="config-export-modal" onClick={e => e.stopPropagation()}>
            <div className="config-export-title">Export Complete</div>
            <div className="config-export-copy">
              Files saved to server folder: <strong>{exportDialog.dir}/</strong>
            </div>
            <div className="config-export-filelist">
              {Object.keys(exportDialog.summary).sort().map(filename => (
                <div key={filename} className="config-export-file">• {filename}</div>
              ))}
            </div>
            <div className="config-export-download">
              <div className="config-export-download-label">Download As ZIP</div>
              <button className="btn btn-green" onClick={() => { window.location.href = buildConfigDownloadExportUrl(exportDialog.dir) }}>
                Download {exportDialog.dir}.zip
              </button>
            </div>
            <div className="config-section-actions" style={{ marginTop: 12 }}>
              <button className="btn btn-gold" onClick={() => setExportDialog(null)}>OK</button>
            </div>
          </div>
        </div>
      )}

      <AppPageHeader
        title="Configuration Console"
        environment={selectedEnv}
        subtitle={`Editing ${selectedEnv.toUpperCase()} config · active runtime ${activeRuntimeEnv.toUpperCase()}`}
      >
        <PageHeaderChip tone="neutral">Manual Save</PageHeaderChip>
        <PageHeaderChip tone={selectedEnv === activeRuntimeEnv ? 'live' : 'warn'}>
          {selectedEnv === activeRuntimeEnv ? 'Runtime Aligned' : 'Runtime Mismatch'}
        </PageHeaderChip>
        <PageHeaderChip tone={pendingMessages.length > 0 ? 'warn' : 'neutral'}>
          {pendingMessages.length > 0 ? `${pendingMessages.length} pending apply items` : 'No pending apply items'}
        </PageHeaderChip>
        <PageHeaderChip tone="neutral">
          Last saved {activeDomainStamp ? formatTimestamp(activeDomainStamp) : lastAuditStamp ? formatTimestamp(lastAuditStamp) : '—'}
        </PageHeaderChip>
      </AppPageHeader>

      <div className="env-bar">
        <div className="config-toolbar-block">
          <div className="config-toolbar-label">Environment</div>
          <div className="config-env-switch" role="tablist" aria-label="Configuration environment">
            {(['paper', 'live'] as const).map(mode => {
              const active = selectedEnv === mode
              return (
                <button
                  key={mode}
                  type="button"
                  className={`config-env-btn ${mode} ${active ? 'active' : ''}`}
                  onClick={() => handleEnvSwitch(mode)}
                  disabled={switchEnvMutation.isPending}
                  aria-pressed={active}
                >
                  <span className="config-env-btn-title">{mode === 'paper' ? 'Paper' : 'Live'}</span>
                  <span className="config-env-btn-meta">{mode === 'paper' ? 'Safe testing' : 'Production'}</span>
                </button>
              )
            })}
          </div>
        </div>
        <div className="config-toolbar-status">
          {domainsQuery.isError && runtimeStateQuery.isError ? (
            <span className="config-toolbar-status-pill" style={{
              background: 'rgba(239,68,68,0.15)',
              border: '1px solid rgba(239,68,68,0.4)',
              color: '#f87171',
              animation: 'pulse 1.5s ease-in-out infinite',
            }}>
              🔌 Backend not responding — restart required
            </span>
          ) : (
            <span className={`config-toolbar-status-pill ${selectedEnv === activeRuntimeEnv ? 'aligned' : 'pending'}`}>
              {switchEnvMutation.isPending
                ? 'Switching editor...'
                : selectedEnv === activeRuntimeEnv
                  ? `Runtime on ${activeRuntimeEnv.toUpperCase()}`
                  : `Runtime on ${activeRuntimeEnv.toUpperCase()} · editor on ${selectedEnv.toUpperCase()}`}
            </span>
          )}
          <span className="config-toolbar-status-copy">Every section uses explicit save. Saved changes load on apply.</span>
        </div>
        <div className="search-box" style={{ marginLeft: 'auto' }}>
          <input
            type="text"
            placeholder="Search settings..."
            value={search}
            onChange={e => setSearch(e.target.value)}
          />
          <div className={`search-results ${searchResults.length > 0 ? 'active' : ''}`}>
            {searchResults.map(result => (
              <button
                key={result.key}
                type="button"
                className="search-result"
                onClick={() => {
                  setActiveSection(result.section)
                  setSearch('')
                }}
                style={{ width: '100%', background: 'transparent', border: 'none', textAlign: 'left' }}
              >
                <div className="search-result-section">{result.sectionLabel}</div>
                <div className="search-result-label">{result.label}</div>
                <div className="search-result-desc">{result.desc}</div>
              </button>
            ))}
          </div>
        </div>
        <button className="btn btn-gold" onClick={handleValidate} disabled={validateMutation.isPending}>
          {validateMutation.isPending ? 'Validating...' : 'Validate'}
        </button>
        <button className="btn btn-red" onClick={handleRestart} disabled={restartMutation.isPending}>
          {restartMutation.isPending ? 'Applying...' : 'Save & Apply'}
        </button>
      </div>

      {notice && <Notice tone={notice.tone} message={notice.message} onClose={() => setNotice(null)} />}

      <div className="pending" style={{ display: pendingMessages.length > 0 ? 'block' : 'none' }}>
        ⚠ Pending changes: <span>{pendingMessages.join(' • ')}</span> — apply required
      </div>

      <LiveEnginesContext.Provider value={liveEngines}>
      <div className="cfg-wrap">
        <div className="sidebar">
          {SECTION_SPECS.filter(spec =>
          (spec.key !== 'user_management' && spec.key !== 'release_center') || _getSessionRole() === 'superuser'
        ).map((spec, index, filteredSpecs) => {
            const previous = filteredSpecs[index - 1]
            const showSeparator = previous && previous.group !== spec.group
            return (
              <div key={spec.key}>
                {showSeparator && <div className="sep"></div>}
                <button
                  type="button"
                  className={`item ${activeSection === spec.key ? 'active' : ''}`}
                  data-domain={spec.key}
                  onClick={() => setActiveSection(spec.key)}
                  style={{ width: '100%', textAlign: 'left', background: 'transparent', border: 'none' }}
                >
                  <span className="config-sidebar-icon">{spec.icon}</span>
                  <span className="config-sidebar-copy">
                    <span className="config-sidebar-title">{spec.title}</span>
                    <span className="config-sidebar-group">{spec.group}</span>
                  </span>
                </button>
              </div>
            )
          })}
        </div>

        <div className="panel" style={{ minHeight: 500 }}>
          <div className="ph">
            <div className="config-panel-hero">
              <div className="config-panel-hero-icon">{activeSpec?.icon || '⚙️'}</div>
              <div className="config-panel-hero-copy">
                <span className="config-panel-hero-eyebrow">{activeSpec?.group || 'Configuration'}</span>
                <span className="config-panel-hero-title">{activeSpec?.title || 'Configuration'}</span>
                <span className="config-panel-hero-subtitle">Editing {selectedEnv.toUpperCase()} profile · manual save mode · runtime loads on apply</span>
              </div>
            </div>
            <div className="config-panel-hero-tags">
              <span className="config-panel-tag">{selectedEnv.toUpperCase()}</span>
              <span className="config-panel-tag subtle">Professional save flow</span>
            </div>
          </div>
          <div className="pb" style={{ padding: 12, position: 'relative' }}>
            {domainsQuery.isError && !domainsQuery.isFetching && runtimeStateQuery.isError && (
              <BackendOfflineOverlay onRestart={() => {}} />
            )}
            {renderContent()}
          </div>
        </div>
      </div>
      </LiveEnginesContext.Provider>

      <div className="footer">
        <span>Last saved: {activeDomainStamp ? formatTimestamp(activeDomainStamp) : lastAuditStamp ? formatTimestamp(lastAuditStamp) : '—'}</span>
        <button className="btn" onClick={handleExport} disabled={exportQuery.isFetching}>📥 Export Config</button>
      </div>
    </div>
  )
}
