import { describe, expect, it } from 'vitest'
import type { TradeStudy } from '@/data/tradeStudy'
import { howSteps } from './how'
const base = { exit_reason: 'TARGET', how: { by_hand: false, scanner: 'spx_oss_call_2m', trigger: 'ema_cross', vog: 'GO', shield: 'DAY', target_pct: 25 } } as TradeStudy
describe('how a trade was taken', () => {
  it('tells it in order: what started it, what checked it, how it was protected, how it ended', () => {
    expect(howSteps(base).map((s) => s.title)).toEqual(['Started by', 'Checked', 'Protected by', 'Ended'])
    expect(howSteps(base)[0]?.text).toBe('spx_oss_call_2m fired on ema cross.')
    expect(howSteps(base)[2]?.text).toBe('DAY shield, target +25%.')
    expect(howSteps(base)[3]?.text).toBe('Target.')
  })
  it('says a manual trade was placed by hand, and has no scanner check', () => {
    const steps = howSteps({ ...base, how: { by_hand: true, scanner: null, trigger: null, vog: null, shield: null, target_pct: 25 } })
    expect(steps.map((s) => s.title)).toEqual(['Started by', 'Protected by', 'Ended'])
    expect(steps[0]?.text).toContain('by hand')
  })
  it('writes nothing for a fact the engine did not record', () => {
    const steps = howSteps({ ...base, how: { by_hand: false, scanner: null, trigger: null, vog: null, shield: null, target_pct: null } })
    expect(steps.map((s) => s.title)).toEqual(['Started by', 'Ended'])
  })
})
