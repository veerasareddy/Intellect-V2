import { describe, expect, it } from 'vitest'
import { howSteps } from './how'
import type { StudyView } from './view'

const base = {
  by: { kind: 'SCANNER', scanner: 'spx_oss_call_2m', trigger: 'ema_cross' }, vog: 'GO', shield: 'DAY', target: '+25%',
  exit: { t: '2026-11-12T15:43:05.000Z', price: 3.1 }, exitReason: 'TARGET',
} as StudyView

describe('how a trade was taken', () => {
  it('tells it in order: what started it, what checked it, how it was protected, how it ended', () => {
    expect(howSteps(base).map((s) => s.title)).toEqual(['Started by', 'Checked', 'Protected by', 'Ended'])
    expect(howSteps(base)[0]?.text).toBe('spx_oss_call_2m fired on ema cross.')
    expect(howSteps(base)[2]?.text).toBe('DAY shield, target +25%.')
    expect(howSteps(base)[3]?.text).toBe('Target.')
  })

  it('writes a trigger that the engine sends in words as it is', () => {
    expect(howSteps({ ...base, by: { kind: 'SCANNER', scanner: 'Calls', trigger: 'EMA crosses EMA' } })[0]?.text).toBe('Calls fired on EMA crosses EMA.')
  })

  it('says a manual trade was placed by hand, and has no scanner check', () => {
    const steps = howSteps({ ...base, by: { kind: 'HAND', scanner: null, trigger: null }, shield: null })
    expect(steps.map((s) => s.title)).toEqual(['Started by', 'Protected by', 'Ended'])
    expect(steps[0]?.text).toContain('by hand')
  })

  it('says an order from outside was from outside', () => {
    expect(howSteps({ ...base, by: { kind: 'OUTSIDE', scanner: null, trigger: null } })[0]?.text).toContain('outside Intellect')
  })

  it('writes nothing for a fact the engine did not record, and no end while it has not ended', () => {
    const steps = howSteps({ ...base, by: { kind: 'SCANNER', scanner: null, trigger: null }, vog: null, shield: null, target: null, exit: null })
    expect(steps).toEqual([{ title: 'Started by', text: 'A scanner.' }])
  })
})
