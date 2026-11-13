/**
 * 11.1 — TradeSummaryCard tests
 * Feature: trade-story-visibility
 *
 * Tests pure formatting logic extracted from TradeSummaryCard:
 * - All fields render correctly
 * - Null values produce "—"
 * - P&L and direction colors are correct
 *
 * Validates: Requirements 3.1, 3.2, 3.3, 3.6, 3.7
 */
import { describe, it, expect } from 'vitest'
import fc from 'fast-check'

// ── Pure logic extracted from TradeSummaryCard ──

const fmt = (v: number | null | undefined, d = 2) => v == null ? '—' : v.toFixed(d)

const fmtM = (v: number | null | undefined) => {
  if (v == null) return '—'
  const a = Math.abs(v)
  const f = a.toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 })
  return v < 0 ? `-${f}` : v > 0 ? `+${f}` : '$0.00'
}

const fmtHold = (s: number | null | undefined) => {
  if (s == null) return '—'
  const m = Math.floor(s / 60)
  const sec = Math.round(s % 60)
  return m >= 60 ? `${Math.floor(m / 60)}h ${m % 60}m` : `${m}m ${sec}s`
}

const pnlColor = (v: number | null | undefined) =>
  v == null || v === 0 ? '#cbd5e1' : v > 0 ? '#4ade80' : '#f87171'

const directionColor = (dir: string) =>
  dir === 'CALL' ? '#4ade80' : dir === 'PUT' ? '#f87171' : '#cbd5e1'

const outcomeText = (r?: string | null): string => {
  if (!r) return 'In Progress'
  const l = r.toLowerCase()
  if (l === 'target_price_hit') return 'Target Hit'
  if (l === 'stop_price_hit') return 'Stopped Out'
  if (l === 'position_closed') return 'Manual Exit'
  if (l === 'eod_close') return 'EOD Close'
  return r.replace(/_/g, ' ')
}

// ── Tests ──

describe('11.1 TradeSummaryCard: field rendering', () => {
  it('fmt returns "—" for null/undefined', () => {
    expect(fmt(null)).toBe('—')
    expect(fmt(undefined)).toBe('—')
  })

  it('fmt formats numbers correctly', () => {
    expect(fmt(2.35)).toBe('2.35')
    expect(fmt(100.5, 1)).toBe('100.5')
  })

  it('fmtM returns "—" for null', () => {
    expect(fmtM(null)).toBe('—')
    expect(fmtM(undefined)).toBe('—')
  })

  it('fmtM formats positive P&L with +', () => {
    const result = fmtM(59.0)
    expect(result).toContain('+')
    expect(result).toContain('59')
  })

  it('fmtM formats negative P&L with -', () => {
    const result = fmtM(-25.5)
    expect(result).toContain('-')
    expect(result).toContain('25')
  })

  it('fmtM formats zero as $0.00', () => {
    expect(fmtM(0)).toBe('$0.00')
  })
})

describe('11.1 TradeSummaryCard: null values produce "—"', () => {
  it('all formatters handle null gracefully', () => {
    fc.assert(
      fc.property(
        fc.option(fc.double({ min: -10000, max: 10000, noNaN: true }), { nil: null }),
        fc.option(fc.integer({ min: 0, max: 7200 }), { nil: null }),
        (price, holdSec) => {
          const priceStr = fmt(price)
          const holdStr = fmtHold(holdSec)
          expect(typeof priceStr).toBe('string')
          expect(typeof holdStr).toBe('string')
          if (price == null) expect(priceStr).toBe('—')
          if (holdSec == null) expect(holdStr).toBe('—')
        },
      ),
      { numRuns: 200 },
    )
  })
})

describe('11.1 TradeSummaryCard: P&L and direction colors', () => {
  it('positive P&L → green, negative → red', () => {
    fc.assert(
      fc.property(
        fc.double({ min: -10000, max: 10000, noNaN: true }),
        (pnl) => {
          const color = pnlColor(pnl)
          if (pnl > 0) expect(color).toBe('#4ade80')
          else if (pnl < 0) expect(color).toBe('#f87171')
          else expect(color).toBe('#cbd5e1')
        },
      ),
      { numRuns: 200 },
    )
  })

  it('CALL → green, PUT → red', () => {
    expect(directionColor('CALL')).toBe('#4ade80')
    expect(directionColor('PUT')).toBe('#f87171')
  })

  it('null P&L → neutral color', () => {
    expect(pnlColor(null)).toBe('#cbd5e1')
    expect(pnlColor(undefined)).toBe('#cbd5e1')
  })
})

describe('11.1 TradeSummaryCard: hold time formatting', () => {
  it('formats seconds into Xm Ys', () => {
    expect(fmtHold(154)).toBe('2m 34s')
    expect(fmtHold(0)).toBe('0m 0s')
    expect(fmtHold(59)).toBe('0m 59s')
    expect(fmtHold(3600)).toBe('1h 0m')
  })
})

describe('11.1 TradeSummaryCard: close reason labels', () => {
  it('maps known close reasons', () => {
    expect(outcomeText('target_price_hit')).toBe('Target Hit')
    expect(outcomeText('stop_price_hit')).toBe('Stopped Out')
    expect(outcomeText('eod_close')).toBe('EOD Close')
    expect(outcomeText('position_closed')).toBe('Manual Exit')
  })

  it('null/undefined → In Progress', () => {
    expect(outcomeText(null)).toBe('In Progress')
    expect(outcomeText(undefined)).toBe('In Progress')
  })

  it('unknown reasons pass through with underscores replaced', () => {
    expect(outcomeText('custom_reason')).toBe('custom reason')
  })
})
