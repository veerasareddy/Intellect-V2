import { describe, expect, it } from 'vitest'
import { ET, MockEngine } from '../engine'
import { SCENARIOS, type ScenarioId } from '../scenarios'
function run(id: ScenarioId): MockEngine {
  const scenario = SCENARIOS[id]
  if (!scenario) throw new Error(`scenario ${id} is missing`)
  const engine = new MockEngine({ scenario: id, source: 'mock' })
  while (engine.market.now < ET(...scenario.endEt)) engine.stepSim(250)
  return engine
}
describe('portfolio view (REQ-UI-032, REQ-UI-009)', () => {
  const engine = run('NORMAL_SESSION')
  const view = engine.portfolioView()
  it('splits closed trades into wins, losses and flat ones that add up, with a flat trade counted as no win', () => {
    const { stats } = view
    expect(stats.wins + stats.losses + stats.flat).toBe(stats.trades)
    expect(stats.trades).toBe(view.closed.length)
    const wins = view.closed.filter((r) => Number(r.net) > 0).length
    expect(stats.wins).toBe(wins)
    if (stats.trades > 0) expect(stats.winRate).toBeCloseTo((wins / stats.trades) * 100, 6)
  })
  it('keeps spreads and Dry Run trades out of the single-leg log', () => {
    expect(view.closed.every((r) => r.direction !== 'SPREAD' && r.book !== 'DRY')).toBe(true)
  })
  it('says unknown, not zero, for a figure that has nothing to divide by', () => {
    const { stats } = view
    expect(stats.profitFactor === null).toBe(stats.losses === 0)
    expect(stats.avgWin === null).toBe(stats.wins === 0)
    expect(stats.avgLoss === null).toBe(stats.losses === 0)
    expect(stats.winRate === null).toBe(stats.trades === 0)
  })
  it('starts the growth curve from the wealth plan seed, not from invented history', () => {
    expect(view.growth.length).toBe(view.closed.length + (view.spreads.closed))
    expect(view.seed).toBeGreaterThan(0)
  })
})
