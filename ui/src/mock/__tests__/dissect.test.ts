import { describe, expect, it } from 'vitest'
import { ET, MockEngine } from '@engine/engine'
import { SCENARIOS } from '@engine/scenarios'
import { buildDissection } from '../dissect'
function approvedTrade() {
  const scenario = SCENARIOS.OSS_SIGNAL_VOG_GO
  if (!scenario) throw new Error('scenario missing')
  const engine = new MockEngine({ scenario: 'OSS_SIGNAL_VOG_GO', source: 'mock' })
  while (engine.market.now < ET(...scenario.endEt)) engine.stepSim(250)
  const trade = engine.allAccounts().flatMap((a) => [...a.trades.values()]).find((t) => t.decisionId !== null)
  const decision = engine.decisions.find((d) => d.decisionId === trade?.decisionId) ?? null
  return { engine, trade, decision }
}
describe('trade dissection (REQ-UI-039)', () => {
  const { engine, trade, decision } = approvedTrade()
  const story = trade ? buildDissection(engine.timeline(trade.id), decision, 'ema_cross') : null
  it('starts with the signal and its eight gates, before anything is planned or sent', () => {
    const titles = story?.steps.map((s) => s.title) ?? []
    expect(titles[0]).toMatch(/^Signal from/)
    const planned = titles.findIndex((t) => t === 'Trade planned')
    const lastGate = titles.map((t, i) => (t.startsWith('Gate ') ? i : -1)).reduce((a, b) => Math.max(a, b), -1)
    expect(titles.filter((t) => t.startsWith('Gate ')).length).toBe(8)
    expect(lastGate).toBeLessThan(planned)
  })
  it('numbers every step 1, 2, 3 … in the order it happened, and never goes back in time', () => {
    const steps = story?.steps ?? []
    expect(steps.map((s) => s.n)).toEqual(steps.map((_, i) => i + 1))
    for (let i = 1; i < steps.length; i++) expect(steps[i]?.ts ?? 0).toBeGreaterThanOrEqual(steps[i - 1]?.ts ?? 0)
  })
  it('turns every journal event of the trade into a step, with the decision shown once', () => {
    const events = trade ? engine.timeline(trade.id) : []
    const decisionEvents = events.filter((e) => e.type === 'DecisionRecorded').length
    const decisionSteps = 1 + 8 + 1
    expect(story?.steps.length).toBe(events.length - decisionEvents + decisionSteps)
  })
  it('leaves out facts that were not recorded, and marks bookkeeping steps', () => {
    const steps = story?.steps ?? []
    expect(steps.every((s) => s.facts.every(([, v]) => v !== '—'))).toBe(true)
    expect(steps.some((s) => s.bookkeeping)).toBe(true)
    expect(steps.filter((s) => s.title.startsWith('Fill:')).every((s) => !s.bookkeeping)).toBe(true)
  })
  it('starts a trade with no decision at its planning, and shows an unknown event under its own name', () => {
    const noDecision = trade ? buildDissection(engine.timeline(trade.id), null, null) : null
    expect(noDecision?.steps[0]?.title).toBe('Trade planned')
    const odd = buildDissection([{ seq: 1, ts: 1, type: 'SomethingNew', text: 'hello', data: {} }], null, null)
    expect(odd.steps[0]).toMatchObject({ title: 'SomethingNew', phase: 'accounting' })
  })
})
