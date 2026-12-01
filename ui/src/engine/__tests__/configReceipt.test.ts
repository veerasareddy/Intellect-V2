import { describe, expect, it } from 'vitest'
import { ET, MockEngine } from '../engine'
import { SCENARIOS } from '../scenarios'
function run(): MockEngine {
  const scenario = SCENARIOS.OSS_SIGNAL_VOG_GO
  if (!scenario) throw new Error('scenario OSS_SIGNAL_VOG_GO is missing')
  const engine = new MockEngine({ scenario: 'OSS_SIGNAL_VOG_GO', source: 'mock' })
  while (engine.market.now < ET(...scenario.endEt)) engine.stepSim(250)
  return engine
}
describe('config receipt (REQ-CFG-009, REQ-UI-052)', () => {
  const engine = run()
  const trade = engine.allAccounts().flatMap((a) => [...a.trades.values()]).find((t) => t.decisionId !== null)
  it('finds a strategy trade that came from a decision', () => {
    expect(trade).toBeDefined()
  })
  it('lists what the entry decision used, what was observed, and the version in force', () => {
    const receipt = trade ? engine.configReceipt(trade.ref) : null
    expect(receipt?.configVersion).toBe(trade?.configVersion)
    expect(receipt?.decisionId).toBe(trade?.decisionId)
    const settings = receipt?.rows.map((r) => r.setting) ?? []
    expect(settings).toEqual(expect.arrayContaining(['Allocation per trade', 'Contract cap', 'Entry price', 'Target', 'Shield']))
    for (const row of receipt?.rows ?? []) {
      expect(row.configured, row.setting).not.toBe('')
      expect(row.observed, row.setting).not.toBe('')
    }
  })
  it('reads a cap of zero as no cap, and the allocation as a percentage', () => {
    const rows = trade ? engine.configReceipt(trade.ref)?.rows ?? [] : []
    const cap = rows.find((r) => r.setting === 'Contract cap')
    if (trade?.cfg['wealth.max_contracts_cap'] === 0) expect([cap?.configured, cap?.within]).toEqual(['no cap', null])
    expect(rows.find((r) => r.setting === 'Allocation per trade')?.configured).toMatch(/^\d+% of the wealth level$/)
  })
  it('flags a setting as outside its limit only when the numbers say so', () => {
    const rows = trade ? engine.configReceipt(trade.ref)?.rows ?? [] : []
    expect(rows.find((r) => r.setting === 'Maximum quantity per contract')?.within).toBe(true)
  })
  it('knows nothing of a trade that does not exist', () => {
    expect(engine.configReceipt('T-NOSUCH')).toBeNull()
  })
})
