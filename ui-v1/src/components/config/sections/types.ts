/**
 * Shared types for config section components
 */

export type ToastTone = 'ok' | 'err'

export interface ConfigSectionProps {
  env: string
  onConfigChanged: () => void
  showToast: (tone: ToastTone, msg: string) => void
  onNavigateSection?: (section: string) => void
  onEnvSelect?: (env: string) => void
  /** Register a save function for "Save & Apply" — called when section has dirty state */
  registerSave?: (key: string, saveFn: (() => Promise<void>) | null) => void
}

export type SectionKey = 
  | 'ib' | 'order' | 'options' | 'symbols'
  | 'scanner'
  | 'veera_strategies' | 'strategy_lanes'
  | 'signal_cooling' | 'signals'
  // hunter_optimizer and hunters removed — HunterLoop retired
  | 'strategy_engine' | 'stoploss' | 'spread_shields' | 'wealth'
  | 'system_tuning'
  | 'notifications' | 'ui_settings'
  | 'system_mode'

export interface SectionSpec {
  key: SectionKey
  title: string
  icon: string
  group: string
  domain?: string
}

export const SECTION_SPECS: SectionSpec[] = [
  // ── Trading (daily use) ────────────────────────────────────────
  { key: 'options', title: 'Options', icon: '⚡', group: 'Trading', domain: 'options' },
  { key: 'order', title: 'Orders', icon: '📋', group: 'Trading', domain: 'order' },
  { key: 'symbols', title: 'Symbols', icon: '📊', group: 'Trading', domain: 'symbols' },

  // ── Strategies & Scanners ──────────────────────────────────────
  { key: 'scanner', title: 'Scanners', icon: '📡', group: 'Strategies & Scanners' },
  { key: 'veera_strategies', title: 'Veera Strategies', icon: '⭐', group: 'Strategies & Scanners' },
  { key: 'strategy_lanes', title: 'Strategy Lanes', icon: '🛤️', group: 'Strategies & Scanners' },
  // hunter_optimizer (HunterLoop) and hunters (Hunter Profiles) removed — HunterLoop retired
  { key: 'signals', title: 'Signals', icon: '📶', group: 'Strategies & Scanners' },

  // ── Risk & Protection ──────────────────────────────────────────
  { key: 'strategy_engine', title: 'Strategy Engine', icon: '⚙️', group: 'Risk & Protection', domain: 'strategy_engine' },
  { key: 'stoploss', title: 'Loss Protection', icon: '🛡️', group: 'Risk & Protection', domain: 'stoploss' },
  { key: 'wealth', title: 'Wealth Model', icon: '💰', group: 'Risk & Protection', domain: 'wealth' },

  // ── System & Connection ────────────────────────────────────────
  { key: 'system_mode', title: 'System Mode', icon: '🔒', group: 'System & Connection' },
  { key: 'ib', title: 'IB Connection', icon: '🔌', group: 'System & Connection', domain: 'ib' },
  { key: 'notifications', title: 'Notifications', icon: '📬', group: 'System & Connection', domain: 'notifications' },

  // ── Advanced & Maintenance ─────────────────────────────────────
  { key: 'system_tuning', title: 'System Tuning', icon: '🔧', group: 'Advanced', domain: 'system_tuning' },
  { key: 'ui_settings', title: 'UI Themes', icon: '🎨', group: 'Advanced' },
]
