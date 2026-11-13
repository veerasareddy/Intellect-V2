// UI-only state (Zustand). Trading state lives in the engine and arrives through topics.
import { create } from 'zustand'

export type PageKey = 'dashboard' | 'manual' | 'positions' | 'spreads' | 'portfolio' | 'wealth' | 'tracking' | 'logs' | 'config'
export const PAGES: { key: PageKey; label: string; icon: string }[] = [
  { key: 'dashboard', label: 'Dashboard', icon: '🏠' },
  { key: 'manual', label: 'Manual', icon: '⚡' },
  { key: 'positions', label: 'Positions', icon: '📋' },
  { key: 'spreads', label: 'Spreads', icon: '🧩' },
  { key: 'portfolio', label: 'Portfolio', icon: '💼' },
  { key: 'wealth', label: 'Wealth', icon: '💰' },
  { key: 'tracking', label: 'Tracking', icon: '🎯' },
  { key: 'logs', label: 'Trade Logs', icon: '📒' },
  { key: 'config', label: 'Config', icon: '⚙️' },
]

const hashPage = (): PageKey => {
  const h = (typeof window !== 'undefined' ? window.location.hash.slice(1) : '') as PageKey
  return PAGES.some((p) => p.key === h) ? h : 'dashboard'
}

interface UiState {
  page: PageKey
  visited: Set<PageKey>
  user: string | null
  firstRunDone: boolean
  selectedBroker: string
  quick: boolean
  chartContract: string | null
  timelineTrade: string | null
  receiptKey: string | null
  decisionId: string | null
  /** Config section to open (Options → OSS toggle jumps here). */
  configSection: string | null
  eventsOpen: boolean
  diagnosticsOpen: boolean
  scenarioOpen: boolean
  inboxOpen: boolean
  setPage: (p: PageKey) => void
  login: (u: string) => void
  logout: () => void
  finishFirstRun: () => void
  set: (p: Partial<UiState>) => void
}

export const useUi = create<UiState>((set) => ({
  page: hashPage(),
  visited: new Set([hashPage()]),
  user: typeof sessionStorage !== 'undefined' ? sessionStorage.getItem('iv2_user') : null,
  firstRunDone: typeof localStorage !== 'undefined' ? localStorage.getItem('iv2_first_run') === '1' : false,
  selectedBroker: 'ibkr',
  quick: typeof localStorage !== 'undefined' ? localStorage.getItem('iv2_quick') === '1' : false,
  chartContract: null, timelineTrade: null, receiptKey: null, decisionId: null, configSection: null,
  eventsOpen: false, scenarioOpen: false, inboxOpen: false, diagnosticsOpen: false,
  setPage: (p) => set((s) => { window.history.replaceState(null, '', `${window.location.search}#${p}`); return { page: p, visited: new Set([...s.visited, p]) } }),
  login: (u) => { sessionStorage.setItem('iv2_user', u); set({ user: u }) },
  logout: () => { sessionStorage.removeItem('iv2_user'); set({ user: null }) },
  finishFirstRun: () => { localStorage.setItem('iv2_first_run', '1'); set({ firstRunDone: true }) },
  set: (p) => set(p),
}))
