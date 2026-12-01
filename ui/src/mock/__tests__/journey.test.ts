import { describe, expect, it } from 'vitest'
import { ET, MockEngine } from '@engine/engine'
import { SCENARIOS, type ScenarioId } from '@engine/scenarios'
import { buildCards, buildWaterfall, marketContext } from '../journey'
import type { Card, Value } from '../journey/types'
function run(id: ScenarioId): MockEngine {
  const scenario = SCENARIOS[id]
  if (!scenario) throw new Error(`scenario ${id} is missing`)
  const engine = new MockEngine({ scenario: id, source: 'mock' })
  while (engine.market.now < ET(...scenario.endEt)) engine.stepSim(250)
  return engine
}
const engine = run('OSS_SIGNAL_VOG_GO')
const trade = engine.allAccounts().flatMap((a) => [...a.trades.values()]).find((t) => t.decisionId !== null)
const decision = engine.decisions.find((d) => d.decisionId === trade?.decisionId) ?? null
const events = trade ? engine.timeline(trade.id) : []
const receipt = trade ? (engine.receiptsView().find((r) => r.tradeId === trade.id) ?? null) : null
const cards: Card[] = trade ? buildCards({ trade, decision, events, receipt, trigger: 'ema_cross' }) : []
const card = (key: string): Card | undefined => cards.find((c) => c.key === key)
const amount = (v: Value | undefined): number => (v?.kind === 'money' || v?.kind === 'number' ? (v.kind === 'money' ? v.amount : v.value) : Number.NaN)
describe('trade journey (REQ-UI-039)', () => {
  it('runs from the signal to the settled receipt, in order', () => {
    const keys = cards.map((c) => c.key)
    expect(keys.slice(0, 5)).toEqual(['signal', 'strategy', 'vog', 'option', 'sizing'])
    expect(keys).toEqual(expect.arrayContaining(['plan', 'entry', 'protection']))
    expect(keys.indexOf('plan')).toBeGreaterThan(keys.indexOf('sizing'))
  })
  it('lists every VOG condition with its own result, and the verdict agrees with them', () => {
    const vog = card('vog')
    const fails = vog?.checks.filter((c) => c.ok === false).length ?? 0
    expect(vog?.checks.length ?? 0).toBeGreaterThan(3)
    expect(decision?.vog === 'GO').toBe(fails === 0)
    expect(vog?.checks.every((c) => c.label !== '' && c.detail !== '')).toBe(true)
  })
  it('shows the pre-trade calculation as eight steps whose numbers agree with each other', () => {
    const rows = card('sizing')?.math ?? []
    expect(rows.map((r) => r.label.slice(0, 1))).toEqual(['1', '2', '3', '4', '5', '6', '7', '8'])
    const step = (n: number): number => amount(rows[n - 1]?.value)
    expect(step(6)).toBe(trade?.qtyOrdered)
    expect(step(4)).toBeCloseTo(step(2) * step(3), 4)
    expect(step(5)).toBeCloseTo(step(1) / step(4), 2)
    expect(step(7)).toBeCloseTo(step(6) * step(4), 4)
    expect(Math.abs(step(1) - step(7))).toBeCloseTo(step(8), 4)
  })
  it('says so when rounding bought more than the budget, and only then, and offers the DOWN alternative', () => {
    const sizing = card('sizing')
    const rows = sizing?.math ?? []
    const over = rows[7]?.label.includes('Over the budget') === true
    expect(sizing?.callouts.length ?? 0).toBe(over ? 1 : 0)
    if (over) expect(sizing?.callouts[0]?.text).toContain('Rounding DOWN would have ordered')
  })
  it('reads the option and the market from what was journaled with the decision', () => {
    expect(decision?.snapshot?.option).not.toBeNull()
    const labels = card('option')?.chips.map((c) => c.label) ?? []
    expect(labels).toEqual(expect.arrayContaining(['Delta', 'Bid', 'Ask', 'Strike']))
    expect(marketContext(decision).map((c) => c.label)).toContain('VIX')
  })
  it('lists each partial fill and the average, and never reports a better price than the book allows', () => {
    const entry = card('entry')
    const fills = entry?.math.length ?? 0
    expect(fills).toBeGreaterThan(0)
    const better = entry?.chips.find((c) => c.label === 'Better than limit by')?.value
    const bt = better?.kind === 'money' ? better.amount : 0
    expect(bt).toBeGreaterThanOrEqual(0)
  })
  it('times each stage from the journal, and every stage is zero or more', () => {
    const w = buildWaterfall(decision, events)
    expect(w.stages.length).toBeGreaterThan(2)
    expect(w.stages.every((s) => s.ms >= 0)).toBe(true)
    expect(w.decision_us).not.toBeNull()
  })
  it('leaves out a card with nothing recorded instead of inventing it', () => {
    const noDecision = trade ? buildCards({ trade, decision: null, events, receipt, trigger: null }) : []
    expect(noDecision.map((c) => c.key)).not.toContain('vog')
    expect(noDecision[0]?.key).toBe('plan')
    expect(marketContext(null)).toEqual([])
  })
})
