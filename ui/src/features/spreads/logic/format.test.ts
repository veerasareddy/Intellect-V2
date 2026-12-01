import { describe, expect, it } from 'vitest'
import { biasText, closeReason, netText, percent, progress, spreadCount } from './format'
describe('spread wording', () => {
  it('shows a missing value as a dash, never zero', () => {
    expect(netText(null, true, 'USD')).toBe('—')
    expect(percent(null)).toBe('—')
  })
  it('says which side a net price is on', () => {
    expect(netText(1.05, true, 'USD')).toBe('$1.05 credit')
    expect(netText(2, false, 'USD')).toBe('$2.00 debit')
  })
  it('signs a gain and keeps zero plain', () => {
    expect(percent(12.34, { sign: true })).toBe('+12.3%')
    expect(percent(0, { sign: true })).toBe('0.0%')
    expect(percent(-5, { sign: true })).toBe('-5.0%')
  })
  it('names the close reasons and falls back to the shared words', () => {
    expect(closeReason('SPREAD_STOP_LOSS')).toBe('Stop loss')
    expect(closeReason('OWNER_CLOSE')).toBe('Closed by owner')
    expect(closeReason('DRY_RUN_AUTO_CLOSE')).toBe('Dry run close')
    expect(closeReason('SOMETHING_NEW')).toBe('Something new')
  })
  it('counts spreads and names bias', () => {
    expect(spreadCount(1)).toBe('1 spread')
    expect(spreadCount(3)).toBe('3 spreads')
    expect(biasText('BULLISH')).toBe('Bullish')
  })
  it('places the net between the stop and the target', () => {
    expect(progress(1, 0.5, 2)).toBeCloseTo(66.67, 1)
    expect(progress(3, 0.5, 2)).toBe(0)
    expect(progress(0, 0.5, 2)).toBe(100)
    expect(progress(1, 0.5, null)).toBeNull()
  })
})
