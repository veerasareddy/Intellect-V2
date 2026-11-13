/**
 * Pattern Miner Zustand Store
 *
 * Manages state for the Discovery tab: mining job lifecycle,
 * ranked results, pattern detail selection, and result filters.
 * Uses fetch() for API calls against /api/labs/pattern-miner endpoints.
 *
 * Requirements: REQ-8
 */

import { create } from 'zustand'
import { apiUrl } from '../config'

// ═══════════════════════════════════════════════════════════════════
// Types
// ═══════════════════════════════════════════════════════════════════

export interface MiningConfig {
  symbols: string[]
  timeframes: string[]
  startDate: string
  endDate: string
  minOccurrences: number
  minWr: number
  minPf: number
  topN: number
}

export interface ConfluenceResult {
  ruleName: string
  baseWr: number
  enhancedWr: number
  liftPp: number
  enhancedOccurrences: number
  enhancedPf: number
}

export interface RankedPattern {
  rank: number
  patternId: string
  patternType: string
  symbol: string
  timeframe: string
  direction: 'bullish' | 'bearish'
  winRate: number
  profitFactor: number
  avgMovePct: number
  sampleSize: number
  testWr: number
  consistencyScore: number
  compositeScore: number
  bestTimeWindow: string
  bestConfluence: string | null
  confluenceLift: number
}

export interface PatternDetail extends RankedPattern {
  forwardReturns: Record<number, number>
  mfe: number
  mae: number
  targetHitRates: Record<number, number>
  timeWindowWr: Record<string, number>
  monthlyWr: Record<string, number>
  confluenceResults: ConfluenceResult[]
  scannerConfig: Record<string, any>
  recommendedTarget: number
  recommendedStop: number
  recommendedHold: number
}

export interface PatternMinerFilters {
  minWr: number
  minPf: number
  minTrades: number
  timeWindow: string | null
  symbol: string | null
  sortBy: string
}

// ═══════════════════════════════════════════════════════════════════
// Store Interface
// ═══════════════════════════════════════════════════════════════════

interface PatternMinerStore {
  // Job state
  jobId: string | null
  jobStatus: 'idle' | 'running' | 'completed' | 'failed'
  progress: number
  currentPhase: string
  error: string | null

  // Results
  results: RankedPattern[]
  selectedPattern: PatternDetail | null

  // Filters
  filters: PatternMinerFilters

  // Actions
  startMining: (config: MiningConfig) => Promise<void>
  pollStatus: () => Promise<void>
  fetchResults: () => Promise<void>
  selectPattern: (id: string) => Promise<void>
  deployPattern: (id: string) => Promise<void>
  setFilter: (key: keyof PatternMinerFilters, value: any) => void
  reset: () => void
}

// ═══════════════════════════════════════════════════════════════════
// API Helpers
// ═══════════════════════════════════════════════════════════════════

const API_PREFIX = '/api/labs/pattern-miner'

async function minerApi<T>(path: string, init?: RequestInit): Promise<T> {
  const url = apiUrl(`${API_PREFIX}${path}`)
  const res = await fetch(url, {
    cache: 'no-store',
    headers: { 'Content-Type': 'application/json' },
    ...init,
  })
  if (!res.ok) {
    let message = `HTTP ${res.status}`
    try {
      const payload = await res.json()
      message = payload?.detail || payload?.error || message
    } catch {
      // ignore parse errors
    }
    throw new Error(message)
  }
  return res.json()
}

// ═══════════════════════════════════════════════════════════════════
// Default State
// ═══════════════════════════════════════════════════════════════════

const DEFAULT_FILTERS: PatternMinerFilters = {
  minWr: 0.60,
  minPf: 1.5,
  minTrades: 50,
  timeWindow: null,
  symbol: null,
  sortBy: 'composite_score',
}

// ═══════════════════════════════════════════════════════════════════
// Store
// ═══════════════════════════════════════════════════════════════════

export const usePatternMinerStore = create<PatternMinerStore>((set, get) => ({
  // Initial state
  jobId: null,
  jobStatus: 'idle',
  progress: 0,
  currentPhase: '',
  error: null,
  results: [],
  selectedPattern: null,
  filters: { ...DEFAULT_FILTERS },

  // ─── Actions ─────────────────────────────────────────────────────

  startMining: async (config: MiningConfig) => {
    set({ jobStatus: 'running', progress: 0, currentPhase: 'starting', error: null, results: [] })
    try {
      const data = await minerApi<{ job_id: string }>('/run', {
        method: 'POST',
        body: JSON.stringify({
          symbols: config.symbols,
          timeframes: config.timeframes,
          start_date: config.startDate,
          end_date: config.endDate,
          min_occurrences: config.minOccurrences,
          min_win_rate: config.minWr,
          min_profit_factor: config.minPf,
          top_n: config.topN,
        }),
      })
      set({ jobId: data.job_id })
    } catch (err: any) {
      set({ jobStatus: 'failed', error: err.message || 'Failed to start mining job' })
    }
  },

  pollStatus: async () => {
    const { jobId } = get()
    if (!jobId) return
    try {
      const data = await minerApi<{
        job_id: string
        status: string
        progress_pct: number
        current_phase: string
        error?: string | null
      }>(`/status/${jobId}`)

      const rawStatus = data.status
      const status: PatternMinerStore['jobStatus'] =
        rawStatus === 'queued' || rawStatus === 'running' ? 'running'
        : rawStatus === 'completed' ? 'completed'
        : rawStatus === 'failed' ? 'failed'
        : 'idle'
      set({
        jobStatus: status,
        progress: data.progress_pct,
        currentPhase: data.current_phase,
        error: data.error || null,
      })

      // Auto-fetch results when completed
      if (status === 'completed') {
        get().fetchResults()
      }
    } catch (err: any) {
      set({ error: err.message || 'Failed to poll job status' })
    }
  },

  fetchResults: async () => {
    const { filters } = get()
    try {
      const params = new URLSearchParams()
      params.set('min_wr', String(filters.minWr))
      params.set('min_pf', String(filters.minPf))
      params.set('min_trades', String(filters.minTrades))
      params.set('sort_by', filters.sortBy)
      if (filters.timeWindow) params.set('time_window', filters.timeWindow)
      if (filters.symbol) params.set('symbol', filters.symbol)

      const data = await minerApi<{ patterns: RankedPattern[] }>(`/results?${params.toString()}`)
      set({ results: data.patterns ?? [] })
    } catch (err: any) {
      set({ error: err.message || 'Failed to fetch results' })
    }
  },

  selectPattern: async (id: string) => {
    try {
      const data = await minerApi<PatternDetail>(`/results/${encodeURIComponent(id)}`)
      set({ selectedPattern: data })
    } catch (err: any) {
      set({ error: err.message || 'Failed to fetch pattern detail' })
    }
  },

  deployPattern: async (id: string) => {
    try {
      await minerApi<{ scanner_id: string; lane_id: string }>(`/deploy/${encodeURIComponent(id)}`, {
        method: 'POST',
      })
    } catch (err: any) {
      set({ error: err.message || 'Failed to deploy pattern' })
    }
  },

  setFilter: (key, value) => {
    set((s) => ({
      filters: { ...s.filters, [key]: value },
    }))
  },

  reset: () => {
    set({
      jobId: null,
      jobStatus: 'idle',
      progress: 0,
      currentPhase: '',
      error: null,
      results: [],
      selectedPattern: null,
      filters: { ...DEFAULT_FILTERS },
    })
  },
}))

// ═══════════════════════════════════════════════════════════════════
// Selectors
// ═══════════════════════════════════════════════════════════════════

export const selectJobStatus = (s: PatternMinerStore) => s.jobStatus
export const selectProgress = (s: PatternMinerStore) => ({ progress: s.progress, phase: s.currentPhase })
export const selectResults = (s: PatternMinerStore) => s.results
export const selectSelectedPattern = (s: PatternMinerStore) => s.selectedPattern
export const selectFilters = (s: PatternMinerStore) => s.filters
export const selectError = (s: PatternMinerStore) => s.error
export const selectIsRunning = (s: PatternMinerStore) => s.jobStatus === 'running'
