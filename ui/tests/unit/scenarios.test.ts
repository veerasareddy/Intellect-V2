import { describe, expect, it } from 'vitest'
import { MockEngine, ET } from '../../src/mock/engine/engine'
import { SCENARIOS, SCENARIO_ORDER } from '../../src/mock/engine/scenarios'

// Every scenario in 26-testing §3 (SPX first, then SPY, ES, NQ, QQQ, IWM) runs to its end
// time and must satisfy its own check() plus the ledger/protection invariants (REQ-MOCK-005).
describe('scenario catalogue', () => {
  it('lists every catalogue scenario', () => {
    for (const id of SCENARIO_ORDER) expect(SCENARIOS[id], id).toBeDefined()
    expect(SCENARIO_ORDER.length).toBe(24 + 20)
  })
  for (const id of SCENARIO_ORDER) {
    it(id, () => {
      const sc = SCENARIOS[id]!
      const e = new MockEngine({ scenario: id, source: 'mock' })
      const end = ET(...sc.endEt)
      while (e.market.now < end) e.stepSim(250)
      expect(sc.check(e)).toEqual([])
    }, 60_000)
  }
})

describe('determinism (REQ-MOCK-003, REQ-A-012)', () => {
  it('same scenario and seed produce an identical journal', () => {
    const a = new MockEngine({ scenario: 'BUY_PARTIAL_FILL_PROTECT', source: 'mock' })
    const b = new MockEngine({ scenario: 'BUY_PARTIAL_FILL_PROTECT', source: 'mock' })
    for (let i = 0; i < 120; i++) { a.stepSim(250); b.stepSim(250) }
    expect(a.journal.digest()).toBe(b.journal.digest())
    expect(a.journal.records.length).toBe(b.journal.records.length)
  })
})
