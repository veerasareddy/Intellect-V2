import { describe, expect, it } from 'vitest'
import type { Catalogue, Check, ScannerBody } from '@/data/studio'
import { scannerSteps, stepOfIssue } from './steps'
const issue = (code: string, path: number[] = []): Check['issues'][number] => ({ code, path, message: code })
const cond = { type: 'rsi_threshold', on: 'SPY', frame: '5m', params: {} }
const cat = { rules: [{ type: 'rsi_threshold', category: 'RSI' }, { type: 'ha_candles', category: 'Heikin-Ashi and candles' }] } as unknown as Catalogue
const body: ScannerBody = { trade: 'SPX', direction: 'CALL', cooldown_seconds: 60, strike: { price_min: 2.5, price_max: 5, delta_min: 0.1, delta_max: 0.7 }, root: { op: 'ALL', items: [cond, { op: 'ANY', items: [cond] }] } }
describe('the steps of the scanner editor', () => {
  it('puts a problem in the step it belongs to', () => {
    expect(stepOfIssue(issue('UNKNOWN_SYMBOL'))).toBe('signal')
    expect(stepOfIssue(issue('DIRECTION_REQUIRED'))).toBe('signal')
    expect(stepOfIssue(issue('COOLDOWN_INVALID'))).toBe('signal')
    expect(stepOfIssue(issue('STRIKE_DELTA_INVALID'))).toBe('strikes')
    expect(stepOfIssue(issue('NO_CONDITIONS'))).toBe('indicators')
    expect(stepOfIssue(issue('PARAM_INVALID', [0]))).toBe('indicators')
  })
  it('says in a few words what each step holds', () => {
    const steps = scannerSteps(body, [], true, cat)
    expect(steps.map((s) => [s.key, s.summary, s.tone])).toEqual([['signal', 'Buy a call on SPX', 'ok'], ['indicators', 'RSI (2 conditions)', 'ok'], ['strikes', 'premium 2.5–5, delta 0.1–0.7', 'ok']])
  })
  it('shows the strike step only when a condition looks at the option strike', () => {
    expect(scannerSteps(body, [], false, cat).map((s) => s.key)).toEqual(['signal', 'indicators'])
  })
  it('says what is not chosen yet, and marks only the step with a problem', () => {
    const steps = scannerSteps({ cooldown_seconds: 60 }, [issue('UNKNOWN_SYMBOL'), issue('DIRECTION_REQUIRED'), issue('NO_CONDITIONS')], false, cat)
    expect(steps[0]).toMatchObject({ summary: 'Side not chosen on no instrument yet', tone: 'bad' })
    expect(steps[1]).toMatchObject({ summary: 'None yet', tone: 'bad' })
    expect(scannerSteps(body, [issue('COOLDOWN_INVALID')], true, cat).map((s) => s.tone)).toEqual(['bad', 'ok', 'ok'])
  })
  it('says 1 condition for one, and names the indicators in the order they are used', () => {
    expect(scannerSteps({ ...body, root: { op: 'ALL', items: [cond] } }, [], false, cat)[1]?.summary).toBe('RSI (1 condition)')
    expect(scannerSteps({ ...body, root: { op: 'ALL', items: [{ ...cond, type: 'ha_candles' }, cond] } }, [], false, cat)[1]?.summary).toBe('Heikin-Ashi · RSI (2 conditions)')
  })
})
