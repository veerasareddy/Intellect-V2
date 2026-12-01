import { describe, expect, it } from 'vitest'
import type { Decision, Gate } from '@/data/decisions'
import { failingGate, gateLabel, gateValues, valueText } from './gates'
const gate = (name: string, result: Gate['result'], values: Record<string, unknown> = {}): Gate => ({ gate: name, result, values })
const decision = (gates: Gate[]): Decision => ({
  decision_id: 'd', ts: '', source: 's', lane: 'l', contract: null, contract_id: null, instrument: null, direction: 'CALL', outcome: 'SUPPRESSED', reason_code: null, reason_text: null,
  vog: null, vog_reasons: [], indicators: {}, gates, book: 'PAPER', trade_id: null, trace_us: {},
})
describe('gates', () => {
  it('names the eight gates and shows an unknown one in words', () => {
    expect(gateLabel('session_window')).toBe('Session and trade window')
    expect(gateLabel('new_gate_x')).toBe('New gate x')
  })
  it('finds the first failing gate, and none when all passed', () => {
    expect(failingGate(decision([gate('a', 'PASS'), gate('b', 'FAIL'), gate('c', 'FAIL')]))?.gate).toBe('b')
    expect(failingGate(decision([gate('a', 'PASS'), gate('b', 'SKIP')]))).toBeNull()
  })
  it('turns values into text without hiding any', () => {
    expect(valueText(null)).toBe('—')
    expect(valueText(['x', 2])).toBe('x, 2')
    expect(valueText([])).toBe('—')
    expect(valueText({ a: 1 })).toBe('{"a":1}')
    expect(gateValues(gate('g', 'PASS', { remaining_s: 0, window: '09:35–15:30' }))).toEqual([['Remaining s', '0'], ['Window', '09:35–15:30']])
  })
})
