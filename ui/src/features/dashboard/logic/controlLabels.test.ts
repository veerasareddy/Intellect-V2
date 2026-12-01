import { describe, expect, it } from 'vitest'
import { controlLabels } from './controlLabels'

const wording = (simulated: boolean): string => JSON.stringify(controlLabels(simulated))

describe('controlLabels', () => {
  it('never claims real orders while the data is simulated', () => {
    const text = wording(true)
    expect(text).not.toMatch(/REAL ORDERS ACTIVE|real money|REAL order execution|Go Live|Real orders will/)
    expect(text).toContain('SIMULATED')
    expect(text).toContain('NO REAL ORDERS')
  })

  it('uses the real wording when the data is real', () => {
    const labels = controlLabels(false)
    expect(labels.goLive).toBe('Go Live')
    expect(labels.liveBadge).toBe('🔴 LIVE — REAL ORDERS')
    expect(labels.step1.message).toBe('Real orders will be placed with real money.')
    expect(labels.step2.confirm).toBe('Enable real orders')
  })

  it('keeps the same two-step flow in both modes', () => {
    for (const simulated of [true, false]) {
      const { step1, step2 } = controlLabels(simulated)
      expect(step1.title).not.toBe(step2.title)
      expect(step1.confirm).toBe('Continue')
    }
  })
})
