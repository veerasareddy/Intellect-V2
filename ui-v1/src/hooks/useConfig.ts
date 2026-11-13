import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import {
  getConfigDomain,
  getConfigDomains,
  getConfigExport,
  getConfigMeta,
  getFeatureToggles,
  getUiPreferences,
  getConfigAuditLog,
  getRuntimeState,
  applyConfig,
  restartConfig,
  switchConfigEnvironment,
  validateConfig,
  getLegacyConfigSnapshot,
  importConfigBundle,
  saveConfigDomain,
  saveFeatureToggles,
  saveUiPreferences,
  syncConfigToEnv,
  getRapidScalperGates,
  saveRapidScalperGates,
  type RapidScalperGates,
} from '../services/api'

export function useConfigMeta(env?: string) {
  return useQuery({ queryKey: ['config-meta', env ?? 'default'], queryFn: () => getConfigMeta(env), staleTime: 15_000 })
}

export function useConfigDomains(env?: string) {
  return useQuery({ queryKey: ['config-domains', env ?? 'default'], queryFn: () => getConfigDomains(env), staleTime: 15_000, retry: 1 })
}

export function useConfigDomain(domain: string, env?: string) {
  return useQuery({ queryKey: ['config-domain', env ?? 'default', domain], queryFn: () => getConfigDomain(domain, env), staleTime: 5_000, retry: 1, retryDelay: 2000 })
}

export function useSaveConfigDomain(domain: string, env?: string) {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (values: Record<string, unknown>) => saveConfigDomain(domain, values, env),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ['config-domain', env ?? 'default', domain] })
      qc.invalidateQueries({ queryKey: ['config-domains', env ?? 'default'] })
      qc.invalidateQueries({ queryKey: ['config-export', env ?? 'default'] })
      qc.invalidateQueries({ queryKey: ['config-audit-log', env ?? 'default'] })
      qc.invalidateQueries({ queryKey: ['config-meta', env ?? 'default'] })
    },
  })
}

export function useFeatureToggles(env?: string) {
  return useQuery({ queryKey: ['feature-toggles', env ?? 'default'], queryFn: () => getFeatureToggles(env), staleTime: 5_000 })
}

export function useSaveFeatureToggles(env?: string) {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (values: Record<string, boolean>) => saveFeatureToggles(values, env),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ['feature-toggles', env ?? 'default'] })
      qc.invalidateQueries({ queryKey: ['config-export', env ?? 'default'] })
      qc.invalidateQueries({ queryKey: ['config-audit-log', env ?? 'default'] })
    },
  })
}

export function useUiPreferences(env?: string) {
  return useQuery({ queryKey: ['ui-preferences', env ?? 'default'], queryFn: () => getUiPreferences(env), staleTime: 5_000 })
}

export function useSaveUiPreferences(env?: string) {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (values: Record<string, unknown>) => saveUiPreferences(values, env),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ['ui-preferences', env ?? 'default'] })
      qc.invalidateQueries({ queryKey: ['config-export', env ?? 'default'] })
      qc.invalidateQueries({ queryKey: ['config-audit-log', env ?? 'default'] })
    },
  })
}

export function useConfigExport(env?: string) {
  return useQuery({ queryKey: ['config-export', env ?? 'default'], queryFn: () => getConfigExport(env), staleTime: 15_000 })
}


export function useConfigAuditLog(limit = 25, env?: string) {
  return useQuery({ queryKey: ['config-audit-log', env ?? 'default', limit], queryFn: () => getConfigAuditLog(limit, env), staleTime: 5_000 })
}

export function useRuntimeState() {
  return useQuery({ queryKey: ['config-runtime-state'], queryFn: getRuntimeState, staleTime: 5_000 })
}

export function useApplyConfig(env?: string) {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (source: string) => applyConfig(source, env),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ['config-runtime-state'] })
      qc.invalidateQueries({ queryKey: ['config-export', env ?? 'default'] })
      qc.invalidateQueries({ queryKey: ['config-audit-log', env ?? 'default'] })
    },
  })
}


export function useLegacyConfigSnapshot() {
  return useQuery({ queryKey: ["legacy-config-snapshot"], queryFn: getLegacyConfigSnapshot, staleTime: 10_000 })
}

export function useImportConfigBundle(env?: string) {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (bundle: Record<string, unknown>) => importConfigBundle(bundle, env),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ["config-meta", env ?? 'default'] })
      qc.invalidateQueries({ queryKey: ["config-domains", env ?? 'default'] })
      qc.invalidateQueries({ queryKey: ["feature-toggles", env ?? 'default'] })
      qc.invalidateQueries({ queryKey: ["ui-preferences", env ?? 'default'] })
      qc.invalidateQueries({ queryKey: ["config-export", env ?? 'default'] })
      qc.invalidateQueries({ queryKey: ["config-runtime-state"] })
    },
  })
}

export function useValidateConfig(env?: string) {
  return useMutation({
    mutationFn: () => validateConfig(env),
  })
}

export function useRestartConfig(env?: string) {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: () => restartConfig(env),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ['config-runtime-state'] })
      qc.invalidateQueries({ queryKey: ['config-meta', env ?? 'default'] })
      qc.invalidateQueries({ queryKey: ['config-domains', env ?? 'default'] })
      qc.invalidateQueries({ queryKey: ['config-domain', env ?? 'default'] })
    },
  })
}

export function useSwitchConfigEnvironment() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: ({ env, restart }: { env: string; restart?: boolean }) => switchConfigEnvironment(env, restart ?? false),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ['config-meta'] })
      qc.invalidateQueries({ queryKey: ['config-domains'] })
      qc.invalidateQueries({ queryKey: ['config-domain'] })
      qc.invalidateQueries({ queryKey: ['config-runtime-state'] })
      qc.invalidateQueries({ queryKey: ['config-export'] })
      qc.invalidateQueries({ queryKey: ['config-audit-log'] })
      qc.invalidateQueries({ queryKey: ['feature-toggles'] })
      qc.invalidateQueries({ queryKey: ['scanners'] })
      qc.invalidateQueries({ queryKey: ['strategy-lanes'] })
      qc.invalidateQueries({ queryKey: ['veera-strategies'] })
      qc.invalidateQueries({ queryKey: ['hunters'] })
      qc.invalidateQueries({ queryKey: ['signal-cooling'] })
    },
  })
}

export function useSyncConfigToEnv() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: ({ source, target }: { source: string; target: string }) => syncConfigToEnv(source, target),
    onSuccess: () => {
      // Invalidate everything — target env config has changed
      qc.invalidateQueries({ queryKey: ['config-meta'] })
      qc.invalidateQueries({ queryKey: ['config-domains'] })
      qc.invalidateQueries({ queryKey: ['config-domain'] })
      qc.invalidateQueries({ queryKey: ['config-export'] })
      qc.invalidateQueries({ queryKey: ['config-audit-log'] })
      qc.invalidateQueries({ queryKey: ['feature-toggles'] })
      qc.invalidateQueries({ queryKey: ['scanners'] })
      qc.invalidateQueries({ queryKey: ['strategy-lanes'] })
      qc.invalidateQueries({ queryKey: ['veera-strategies'] })
      qc.invalidateQueries({ queryKey: ['hunters'] })
    },
  })
}

// ═══════════════════════════════════════════════════════════════════
// SCANNER MANAGEMENT HOOKS (new backend API)
// ═══════════════════════════════════════════════════════════════════

import {
  resetVeeraStrategyState,
  getScanners,
  saveScanner,
  saveScannerGlobal,
  deleteScanner,
  getStrategyLanes,
  saveStrategyLane,
  createStrategyLane,
  deleteStrategyLane,
  getVeeraStrategies,
  saveVeeraStrategy,
  createVeeraStrategy,
  deleteVeeraStrategy,
  getSignalCooling,
  clearExpiredCooling,
  getHunters,
  saveHunters,
  getHunterStats,
  testTelegram,
  testEmail,
  getHLEngines,
  createHLEngine,
  updateHLEngine,
  deleteHLEngine,
  type ScannerItem,
  type ScannerGlobal,
  type StrategyLane,
  type VeeraStrategy,
  type HLEngine,
} from '../services/api'

export function useScanners(env?: string) {
  return useQuery({ queryKey: ['scanners', env ?? 'default'], queryFn: () => getScanners(env), staleTime: 5_000 })
}

export function useSaveScanner(env?: string) {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: ({ name, data }: { name: string; data: Partial<ScannerItem> }) => saveScanner(name, data, env),
    onSuccess: () => {
      // Use refetchQueries (not just invalidate) to force immediate re-fetch
      // regardless of staleTime — ensures new scanner appears right away
      qc.refetchQueries({ queryKey: ['scanners', env ?? 'default'] })
      qc.invalidateQueries({ queryKey: ['config-export', env ?? 'default'] })
      qc.invalidateQueries({ queryKey: ['config-audit-log', env ?? 'default'] })
    },
  })
}

export function useSaveScannerGlobal(env?: string) {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (global: Partial<ScannerGlobal>) => saveScannerGlobal(global, env),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ['scanners', env ?? 'default'] })
      qc.invalidateQueries({ queryKey: ['config-export', env ?? 'default'] })
      qc.invalidateQueries({ queryKey: ['config-audit-log', env ?? 'default'] })
    },
  })
}

export function useDeleteScanner(env?: string) {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (name: string) => deleteScanner(name, env),
    onSuccess: () => {
      qc.refetchQueries({ queryKey: ['scanners', env ?? 'default'] })
      qc.invalidateQueries({ queryKey: ['config-export', env ?? 'default'] })
      qc.invalidateQueries({ queryKey: ['config-audit-log', env ?? 'default'] })
    },
  })
}

// ═══════════════════════════════════════════════════════════════════
// STRATEGY LANES HOOKS
// ═══════════════════════════════════════════════════════════════════

export function useStrategyLanes(env?: string) {
  return useQuery({ queryKey: ['strategy-lanes', env ?? 'default'], queryFn: () => getStrategyLanes(env), staleTime: 5_000 })
}

export function useSaveStrategyLane(env?: string) {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: ({ id, data }: { id: string; data: Partial<StrategyLane> }) => saveStrategyLane(id, data, env),
    // NOTE: invalidation intentionally moved to batch caller (saveAllChanges)
    // to prevent flicker when saving multiple lanes in parallel.
    // Individual saves from single-field edits still work because
    // saveAllChanges calls invalidateQueries after Promise.all resolves.
  })
}

export function useCreateStrategyLane(env?: string) {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (data: { lane_id: string; name: string; priority?: number; edge_description?: string; scanner_patterns_call?: string[]; scanner_patterns_put?: string[]; scanner_confirmation_window_minutes?: number; enabled?: boolean }) =>
      createStrategyLane(data, env),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ['strategy-lanes', env ?? 'default'] })
      qc.invalidateQueries({ queryKey: ['config-export', env ?? 'default'] })
      qc.invalidateQueries({ queryKey: ['config-audit-log', env ?? 'default'] })
    },
  })
}

export function useDeleteStrategyLane(env?: string) {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (laneId: string) => deleteStrategyLane(laneId, env),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ['strategy-lanes', env ?? 'default'] })
      qc.invalidateQueries({ queryKey: ['config-export', env ?? 'default'] })
      qc.invalidateQueries({ queryKey: ['config-audit-log', env ?? 'default'] })
    },
  })
}

// ═══════════════════════════════════════════════════════════════════
// VEERA STRATEGIES HOOKS
// ═══════════════════════════════════════════════════════════════════

export function useVeeraStrategies(env?: string) {
  return useQuery({ queryKey: ['veera-strategies', env ?? 'default'], queryFn: () => getVeeraStrategies(env), staleTime: 5_000 })
}

export function useSaveVeeraStrategy(env?: string) {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: ({ id, data }: { id: string; data: Partial<VeeraStrategy> }) => saveVeeraStrategy(id, data, env),
    // NOTE: invalidation intentionally moved to batch caller (saveAllChanges)
    // to prevent flicker when saving multiple strategies in parallel.
  })
}

export function useResetVeeraStrategyState(env?: string) {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: ({ id, direction }: { id: string; direction: string }) => resetVeeraStrategyState(id, direction, env),
    onSuccess: () => qc.invalidateQueries({ queryKey: ['veera-strategies', env ?? 'default'] }),
  })
}

export function useCreateVeeraStrategy(env?: string) {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (data: { strategy_id: string; name: string; scanner_patterns_call?: string[]; scanner_patterns_put?: string[]; scanner_confirmation_window_minutes?: number; enabled?: boolean }) =>
      createVeeraStrategy(data, env),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ['veera-strategies', env ?? 'default'] })
      qc.invalidateQueries({ queryKey: ['config-export', env ?? 'default'] })
      qc.invalidateQueries({ queryKey: ['config-audit-log', env ?? 'default'] })
    },
  })
}

export function useDeleteVeeraStrategy(env?: string) {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (strategyId: string) => deleteVeeraStrategy(strategyId, env),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ['veera-strategies', env ?? 'default'] })
      qc.invalidateQueries({ queryKey: ['config-export', env ?? 'default'] })
      qc.invalidateQueries({ queryKey: ['config-audit-log', env ?? 'default'] })
    },
  })
}

// ═══════════════════════════════════════════════════════════════════
// HL ENGINES HOOKS
// ═══════════════════════════════════════════════════════════════════

export function useHLEngines(env?: string) {
  return useQuery({
    queryKey: ['hl-engines', env ?? 'default'],
    queryFn: () => getHLEngines(env),
    staleTime: 10_000,
  })
}

export function useCreateHLEngine(env?: string) {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (data: Parameters<typeof createHLEngine>[0]) => createHLEngine(data, env),
    onSuccess: () => { qc.invalidateQueries({ queryKey: ['hl-engines', env ?? 'default'] }) },
  })
}

export function useUpdateHLEngine(env?: string) {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: ({ id, data }: { id: string; data: Parameters<typeof updateHLEngine>[1] }) => updateHLEngine(id, data, env),
    onSuccess: () => { qc.invalidateQueries({ queryKey: ['hl-engines', env ?? 'default'] }) },
  })
}

export function useDeleteHLEngine(env?: string) {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (engineId: string) => deleteHLEngine(engineId, env),
    onSuccess: () => { qc.invalidateQueries({ queryKey: ['hl-engines', env ?? 'default'] }) },
  })
}

// ═══════════════════════════════════════════════════════════════════
// SIGNAL COOLING HOOKS
// ═══════════════════════════════════════════════════════════════════

export function useSignalCooling(env?: string) {
  return useQuery({ queryKey: ['signal-cooling', env ?? 'default'], queryFn: () => getSignalCooling(env), staleTime: 5_000 })
}

export function useClearExpiredCooling(env?: string) {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: () => clearExpiredCooling(env),
    onSuccess: () => qc.invalidateQueries({ queryKey: ['signal-cooling', env ?? 'default'] }),
  })
}

// ═══════════════════════════════════════════════════════════════════
// SIGNAL POOL HOOKS
// ═══════════════════════════════════════════════════════════════════

export function useSignalPool() {
  return useQuery({
    queryKey: ['signal-pool'],
    queryFn: () => import('../services/api').then(m => m.getSignalPool()),
    staleTime: 3_000,
    refetchInterval: 5_000,   // poll every 5s — pool is volatile in-memory state
  })
}

// ═══════════════════════════════════════════════════════════════════
// HUNTER PROFILES HOOKS
// ═══════════════════════════════════════════════════════════════════

export function useHunters(env?: string) {
  return useQuery({ queryKey: ['hunters', env ?? 'default'], queryFn: () => getHunters(env), staleTime: 5_000 })
}

export function useHunterStats(days = 30) {
  return useQuery({ queryKey: ['hunter-stats', days], queryFn: () => getHunterStats(days), staleTime: 60_000 })
}

export function useSaveHunters(env?: string) {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (payload: { yaml_text?: string; full_profiles?: Record<string, Record<string, any>> }) => saveHunters(payload, env),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ['hunters', env ?? 'default'] })
      qc.invalidateQueries({ queryKey: ['config-export', env ?? 'default'] })
      qc.invalidateQueries({ queryKey: ['config-audit-log', env ?? 'default'] })
    },
  })
}

// ═══════════════════════════════════════════════════════════════════
// NOTIFICATIONS HOOKS
// ═══════════════════════════════════════════════════════════════════

export function useTestTelegram(env?: string) {
  return useMutation({ mutationFn: () => testTelegram(env) })
}

export function useTestEmail(env?: string) {
  return useMutation({ mutationFn: () => testEmail(env) })
}

// ── DB Hygiene Hooks ─────────────────────────────────────────────

import {
  getDBHygieneStatus,
  purgeTradeRecords,
  compactLifecycleEvents,
  vacuumLifecycleDB,
  purgeLogFiles,
  deleteTrades,
  adjustLosses,
  getAllWorkersStatus,
  getBrokerReconcilerStatus,
  runBrokerReconciler,
  getSystemHealth,
  cleanupOldLogs,
  vacuumMarketData,
  setupLogRotation,
  cleanArtifacts,
  vacuumRuntimeDbs,
  gcCollect,
  getSystemHygieneStatus,
  runSystemHygieneFullCycle,
  runSystemHygieneWalCheckpoint,
} from '../services/api'

export function useDBHygieneStatus() {
  return useQuery({ queryKey: ['db-hygiene-status'], queryFn: getDBHygieneStatus, staleTime: 5_000, refetchInterval: 10_000 })
}

export function usePurgeTradeRecords() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: purgeTradeRecords,
    onSuccess: () => qc.invalidateQueries({ queryKey: ['db-hygiene-status'] }),
  })
}

export function useCompactLifecycleEvents() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: compactLifecycleEvents,
    onSuccess: () => qc.invalidateQueries({ queryKey: ['db-hygiene-status'] }),
  })
}

export function useVacuumLifecycleDB() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: vacuumLifecycleDB,
    onSuccess: () => qc.invalidateQueries({ queryKey: ['db-hygiene-status'] }),
  })
}

// ── System Hygiene Hooks ─────────────────────────────────────────

export function useSystemHygieneStatus() {
  return useQuery({ queryKey: ['system-hygiene-status'], queryFn: getSystemHygieneStatus, staleTime: 5_000, refetchInterval: 10_000 })
}

export function useRunSystemHygieneFullCycle() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: runSystemHygieneFullCycle,
    onSuccess: () => qc.invalidateQueries({ queryKey: ['system-hygiene-status'] }),
  })
}

export function useRunSystemHygieneWalCheckpoint() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: runSystemHygieneWalCheckpoint,
    onSuccess: () => qc.invalidateQueries({ queryKey: ['system-hygiene-status'] }),
  })
}

// ── House Keeping Hooks ──────────────────────────────────────────

export function usePurgeLogFiles() {
  return useMutation({ mutationFn: purgeLogFiles })
}

export function useDeleteTrades() {
  return useMutation({
    mutationFn: ({ trade_ids, environment }: { trade_ids: string; environment: string }) =>
      deleteTrades(trade_ids, environment),
  })
}

export function useAdjustLosses() {
  return useMutation({
    mutationFn: ({ environment, loss_pct }: { environment: string; loss_pct: number }) =>
      adjustLosses(environment, loss_pct),
  })
}

// ── System Health & Maintenance Hooks ────────────────────────────

export function useSystemHealth() {
  return useQuery({
    queryKey: ['system-health'],
    queryFn: getSystemHealth,
    staleTime: 10_000,
    refetchInterval: 15_000,
  })
}

export function useCleanupOldLogs() {
  return useMutation({
    mutationFn: ({ max_age_days }: { max_age_days: number }) => cleanupOldLogs(max_age_days),
  })
}

export function useVacuumMarketData() {
  return useMutation({ mutationFn: vacuumMarketData })
}

export function useSetupLogRotation() {
  return useMutation({ mutationFn: setupLogRotation })
}

export function useCleanArtifacts() {
  return useMutation({ mutationFn: cleanArtifacts })
}

export function useVacuumRuntimeDbs() {
  return useMutation({ mutationFn: vacuumRuntimeDbs })
}

export function useGcCollect() {
  return useMutation({ mutationFn: gcCollect })
}

export function useAllWorkersStatus() {
  return useQuery({ queryKey: ['all-workers-status'], queryFn: getAllWorkersStatus, staleTime: 5_000, refetchInterval: 10_000 })
}

export function useBrokerReconcilerStatus() {
  return useQuery({
    queryKey: ['broker-reconciler-status'],
    queryFn: getBrokerReconcilerStatus,
    staleTime: 5_000,
    refetchInterval: 10_000,
  })
}

export function useRunBrokerReconciler() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: runBrokerReconciler,
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ['broker-reconciler-status'] })
      qc.invalidateQueries({ queryKey: ['all-workers-status'] })
    },
  })
}

// ── RAPID_SCALPER DirectionEngine Elite Gates ────────────────────
export function useRapidScalperGates() {
  return useQuery({
    queryKey: ['rapid-scalper-gates'],
    queryFn: getRapidScalperGates,
    staleTime: 5_000,
  })
}

export function useSaveRapidScalperGates() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (gates: RapidScalperGates) => saveRapidScalperGates(gates),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ['rapid-scalper-gates'] })
    },
  })
}

// ═══════════════════════════════════════════════════════════════════
// OPTION STRIKE SCANNER HOOKS
// ═══════════════════════════════════════════════════════════════════

import {
  getOptionStrikeScanners,
  createOptionStrikeScanner,
  updateOptionStrikeScanner,
  deleteOptionStrikeScanner,
  type OSSConfig,
} from '../services/api'

export function useOptionStrikeScanners() {
  return useQuery({
    queryKey: ['option-strike-scanners'],
    queryFn: getOptionStrikeScanners,
    staleTime: 5_000,
  })
}

export function useCreateOptionStrikeScanner() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (data: Omit<OSSConfig, 'created_at' | 'updated_at'>) => createOptionStrikeScanner(data),
    onSuccess: () => { qc.invalidateQueries({ queryKey: ['option-strike-scanners'] }) },
  })
}

export function useUpdateOptionStrikeScanner() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: ({ id, data }: { id: string; data: Partial<OSSConfig> }) => updateOptionStrikeScanner(id, data),
    onSuccess: () => { qc.invalidateQueries({ queryKey: ['option-strike-scanners'] }) },
  })
}

export function useDeleteOptionStrikeScanner() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (id: string) => deleteOptionStrikeScanner(id),
    onSuccess: () => { qc.invalidateQueries({ queryKey: ['option-strike-scanners'] }) },
  })
}
