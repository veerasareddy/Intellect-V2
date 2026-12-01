import { describe, expect, it } from 'vitest'
import type { Portfolio } from '@/data/portfolio'
import { barShares, profitFactorText, winRateText } from './statsText'
const stats = (over: Partial<Portfolio['stats']>): Portfolio['stats'] => ({
  trades: 6, wins: 5, losses: 1, flat: 0, win_rate: 83.33, profit_factor: 2.87, avg_win: 559, avg_loss: -975, total_pnl: 1820, ...over,
})
describe('portfolio statistics text', () => {
  it('shows the profit factor, infinity with no losses, and a dash with no trades', () => {
    expect(profitFactorText(stats({}))).toBe('2.87')
    expect(profitFactorText(stats({ losses: 0, profit_factor: null }))).toBe('∞')
    expect(profitFactorText(stats({ trades: 0, wins: 0, losses: 0, profit_factor: null }))).toBe('—')
    expect(profitFactorText(stats({ wins: 0, profit_factor: null, losses: 0, flat: 6 }))).toBe('—')
  })
  it('shows the win rate with one decimal, or a dash', () => {
    expect([winRateText(stats({})), winRateText(stats({ win_rate: null }))]).toEqual(['83.3%', '—'])
  })
  it('splits the bar into wins, flat trades and losses that add up to 100', () => {
    const b = barShares(stats({ trades: 8, wins: 5, losses: 1, flat: 2 }))
    expect(b.win + b.flat + b.loss).toBeCloseTo(100, 6)
    expect(b.flat).toBeCloseTo(25, 6)
    expect(barShares(stats({ trades: 0, wins: 0, losses: 0 }))).toEqual({ win: 0, flat: 0, loss: 0 })
  })
})
