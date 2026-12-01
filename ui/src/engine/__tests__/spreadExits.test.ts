import { describe, expect, it } from 'vitest'
import { toPx } from '../contract/money'
import { exitReached, spreadExitLevels, type ExitPlan } from '../spreadExits'
const credit: ExitPlan = { credit: true, netEntry: toPx(1.2), width: toPx(5) }
const debit: ExitPlan = { credit: false, netEntry: toPx(2), width: toPx(5) }
describe('spread exit levels (REQ-SPR-004)', () => {
  it('works out a credit spread: take profit when the net falls by the share, stop when it rises by the share', () => {
    const l = spreadExitLevels(credit, 0.5, 1, 13, 100)
    expect(l.takeProfitNet).toBe(toPx(0.6))
    expect(l.stopLossNet).toBe(toPx(2.4))
    expect(l.takeProfitPnl).toBe(toPx(0.6 * 13 * 100))
    expect(l.stopLossPnl).toBe(toPx(-1.2 * 13 * 100))
    expect(l.problems).toEqual([])
    expect(l.warnings).toEqual([])
  })
  it('works out a debit spread: take profit when the net rises, stop when it falls', () => {
    const l = spreadExitLevels(debit, 0.5, 0.5, 2, 100)
    expect(l.takeProfitNet).toBe(toPx(3))
    expect(l.stopLossNet).toBe(toPx(1))
    expect(l.takeProfitPnl).toBe(toPx(200))
    expect(l.stopLossPnl).toBe(toPx(-200))
  })
  it('refuses a share that makes no sense, naming the field', () => {
    expect(spreadExitLevels(credit, 0, 1, 1, 100).problems[0]).toMatchObject({ field: 'take_profit', code: 'INVALID_TAKE_PROFIT' })
    expect(spreadExitLevels(credit, 1.5, 1, 1, 100).problems[0]?.code).toBe('INVALID_TAKE_PROFIT')
    expect(spreadExitLevels(credit, 0.5, 0, 1, 100).problems[0]).toMatchObject({ field: 'stop_loss', code: 'INVALID_STOP_LOSS' })
    expect(spreadExitLevels(debit, 0.5, 1.5, 1, 100).problems[0]?.code).toBe('INVALID_STOP_LOSS')
  })
  it('allows but warns about a rule that could never trigger', () => {
    const wide = spreadExitLevels({ credit: true, netEntry: toPx(3), width: toPx(5) }, 0.5, 1, 1, 100)
    expect(wide.problems).toEqual([])
    expect(wide.warnings.map((w) => w.code)).toEqual(['STOP_LOSS_UNREACHABLE'])
    expect(spreadExitLevels(debit, 2, 0.5, 1, 100).warnings.map((w) => w.code)).toEqual(['TAKE_PROFIT_UNREACHABLE'])
  })
  it('reports which rule has been reached, for credit and debit', () => {
    expect(exitReached(credit, 0.5, 1, toPx(0.6))).toBe('SPREAD_TAKE_PROFIT')
    expect(exitReached(credit, 0.5, 1, toPx(2.4))).toBe('SPREAD_STOP_LOSS')
    expect(exitReached(credit, 0.5, 1, toPx(1.2))).toBeNull()
    expect(exitReached(debit, 0.5, 0.5, toPx(3))).toBe('SPREAD_TAKE_PROFIT')
    expect(exitReached(debit, 0.5, 0.5, toPx(1))).toBe('SPREAD_STOP_LOSS')
    expect(exitReached(debit, 0.5, 0.5, toPx(2))).toBeNull()
  })
})
