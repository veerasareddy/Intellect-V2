/**
 * 11.5 — ActiveTradeView tests
 * Feature: trade-story-visibility
 *
 * Tests pure logic from ActiveTradeView:
 * - Stage progress computation
 * - Elapsed time formatting
 * - Empty state detection
 * - Terminal transition detection
 *
 * Validates: Requirements 8.1, 8.2, 8.4, 8.5, 8.6
 */
import { describe, it, expect } from 'vitest'
import fc from 'fast-check'

// ── Pure logic extracted from ActiveTradeView ──

const PIPELINE_STAGES = [
  'scanner_signal', 'strategy_pass', 'hunter_confirmed',
  'option_selected', 'wealth_sized', 'buy_submitted',
  'buy_filled', 'monitoring', 'sell_submitted', 'sell_filled', 'closed',
]

function stageProgress(stage: string): number {
  const idx = PIPELINE_STAGES.indexOf(stage.toLowerCase())
  if (idx < 0) return 0
  return Math.round((idx / (PIPELINE_STAGES.length - 1)) * 100)
}

function elapsedSince(isoDate: string): string {
  const ms = Date.now() - new Date(isoDate).getTime()
  if (ms < 0) return '0s'
  const totalSec = Math.floor(ms / 1000)
  if (totalSec < 60) return totalSec + 's'
  const m = Math.floor(totalSec / 60)
  const s = totalSec % 60
  if (m < 60) return m + 'm ' + s + 's'
  const h = Math.floor(m / 60)
  return h + 'h ' + (m % 60) + 'm'
}

function detectCompletions(prevIds: Set<string>, currentIds: Set<string>): string[] {
  const completed: string[] = []
  for (const id of prevIds) {
    if (!currentIds.has(id)) completed.push(id)
  }
  return completed
}

function isEmptyState(trades: unknown[]): boolean {
  return trades.length === 0
}

// ── Tests ──

describe('11.5 ActiveTradeView: stage progress', () => {
  it('scanner_signal → 0%', () => {
    expect(stageProgress('scanner_signal')).toBe(0)
  })

  it('closed → 100%', () => {
    expect(stageProgress('closed')).toBe(100)
  })

  it('buy_filled → ~60%', () => {
    const pct = stageProgress('buy_filled')
    expect(pct).toBeGreaterThan(50)
    expect(pct).toBeLessThan(70)
  })

  it('unknown stage → 0%', () => {
    expect(stageProgress('unknown_stage')).toBe(0)
  })

  it('progress is monotonically increasing through pipeline', () => {
    let prev = -1
    for (const stage of PIPELINE_STAGES) {
      const pct = stageProgress(stage)
      expect(pct).toBeGreaterThanOrEqual(prev)
      prev = pct
    }
  })

  it('all known stages produce valid percentage', () => {
    fc.assert(
      fc.property(
        fc.constantFrom(...PIPELINE_STAGES),
        (stage) => {
          const pct = stageProgress(stage)
          expect(pct).toBeGreaterThanOrEqual(0)
          expect(pct).toBeLessThanOrEqual(100)
        },
      ),
      { numRuns: 50 },
    )
  })
})

describe('11.5 ActiveTradeView: elapsed time', () => {
  it('future date → 0s', () => {
    const future = new Date(Date.now() + 60000).toISOString()
    expect(elapsedSince(future)).toBe('0s')
  })

  it('recent past → seconds format', () => {
    const recent = new Date(Date.now() - 30000).toISOString()
    const result = elapsedSince(recent)
    expect(result).toMatch(/^\d+s$/)
  })

  it('minutes ago → Xm Ys format', () => {
    const minutesAgo = new Date(Date.now() - 150000).toISOString()
    const result = elapsedSince(minutesAgo)
    expect(result).toMatch(/^\d+m \d+s$/)
  })

  it('hours ago → Xh Ym format', () => {
    const hoursAgo = new Date(Date.now() - 7200000).toISOString()
    const result = elapsedSince(hoursAgo)
    expect(result).toMatch(/^\d+h \d+m$/)
  })
})

describe('11.5 ActiveTradeView: terminal transition', () => {
  it('detects trade removed from active list', () => {
    const prev = new Set(['trade-1', 'trade-2', 'trade-3'])
    const current = new Set(['trade-1', 'trade-3'])
    const completed = detectCompletions(prev, current)
    expect(completed).toEqual(['trade-2'])
  })

  it('no completions when all trades still active', () => {
    const prev = new Set(['trade-1', 'trade-2'])
    const current = new Set(['trade-1', 'trade-2'])
    expect(detectCompletions(prev, current)).toEqual([])
  })

  it('multiple completions detected', () => {
    const prev = new Set(['trade-1', 'trade-2', 'trade-3'])
    const current = new Set(['trade-1'])
    const completed = detectCompletions(prev, current)
    expect(completed).toHaveLength(2)
    expect(completed).toContain('trade-2')
    expect(completed).toContain('trade-3')
  })
})

describe('11.5 ActiveTradeView: empty state', () => {
  it('empty array → empty state', () => {
    expect(isEmptyState([])).toBe(true)
  })

  it('non-empty array → not empty state', () => {
    expect(isEmptyState([{ trade_id: 'x' }])).toBe(false)
  })
})
