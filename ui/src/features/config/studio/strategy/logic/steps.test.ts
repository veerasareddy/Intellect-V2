import { describe, expect, it } from 'vitest'
import type { Check, DefinitionRow, StrategyBody } from '@/data/studio'
import { stepOfIssue, strategySteps } from './steps'
const off = { preset: 'OFF' as const, root: { op: 'ALL' as const, items: [] } }
const body: StrategyBody = {
  scanner_ids: ['a', 'b'], direction: 'BOTH', windows: [{ from: '09:35', to: '15:30' }], time_zone: 'America/New_York', cooldown_minutes: 15, max_concurrent: 1,
  only_if: { CALL: off, PUT: { preset: 'STANDARD', root: { op: 'ALL', items: [] } } },
  confirm: { preset: 'STANDARD', root: { op: 'ALL', items: [{ type: 'moxy_zero', on: 'STRIKE', frame: '2m', params: {} }] }, min_bars: 200, max_last_bar_age_min: 10, fresh_bars: 8, no_go_cooldown_s: 300, bypass_when_short: false },
  buy: { target_delta: 0.3, price_basis: 'BID', discount_pct: 0.05, timeout_s: 300 }, protect: { shield: 'DAY', target_pct: 0.25 }, size: { wealth_plan: 'WM235K' },
}
const rows = [{ id: 'a', name: 'Calls scanner' }, { id: 'b', name: 'Puts scanner' }] as unknown as DefinitionRow[]
const issue = (section: string | undefined): Check['issues'][number] => ({ code: 'X', path: [], message: 'x', ...(section === undefined ? {} : { section }) })
describe('the five steps of the strategy editor', () => {
  it('come in the order a strategy acts, each saying what it holds in a few words', () => {
    const steps = strategySteps(body, [], rows, 5000)
    expect(steps.map((s) => s.title)).toEqual(['Trigger', 'Timing', 'Checks', 'Order', 'Exit'])
    expect(steps.map((s) => s.summary)).toEqual([
      'calls and puts · 2 scanners', '09:35–15:30 · rest 15 min · 1 open', 'market: calls off, puts standard · strike chart: standard', 'delta 0.30 · bid −5% · plan WM235K', 'Day shield · target 25%',
    ])
  })
  it('say the configured amount when no wealth plan is named', () => {
    expect(strategySteps({ ...body, size: { wealth_plan: null } }, [], rows, 5000)[3]?.summary).toBe('delta 0.30 · bid −5% · $5,000 configured amount')
    expect(strategySteps({ ...body, size: { wealth_plan: null } }, [], rows, 12500)[3]?.summary).toContain('$12,500 configured amount')
  })
  it('name the one scanner it listens to, and what is not chosen yet', () => {
    expect(strategySteps({ ...body, scanner_ids: ['a'] }, [], rows, 5000)[0]?.summary).toBe('calls and puts · Calls scanner')
    const empty = strategySteps({ ...body, scanner_ids: [], direction: undefined, only_if: {} }, [], rows, 5000)
    expect(empty[0]?.summary).toBe('Side not chosen · no scanner yet')
    expect(empty[2]?.summary).toBe('market: choose the sides first · strike chart: standard')
  })
  it('mark a step that is off, and a step with a problem, and nothing else', () => {
    expect(strategySteps({ ...body, only_if: { CALL: off, PUT: off }, confirm: { ...body.confirm, preset: 'OFF' } }, [], rows, 5000).map((s) => s.tone)).toEqual(['ok', 'ok', 'off', 'ok', 'ok'])
    expect(strategySteps({ ...body, only_if: { CALL: off, PUT: off } }, [], rows, 5000)[2]?.tone).toBe('ok')
    expect(strategySteps(body, [issue('buy'), issue('only_if.PUT')], rows, 5000).map((s) => s.tone)).toEqual(['ok', 'ok', 'bad', 'bad', 'ok'])
    expect(strategySteps(body, [issue('size')], rows, 5000)[3]?.tone).toBe('bad')
  })
  it('put a problem in its step: both market checks and the strike check in Checks, buying and sizing in Order', () => {
    expect(['scanners', 'when', 'only_if.CALL', 'only_if.PUT', 'confirm', 'buy', 'size', 'protect'].map((s) => stepOfIssue(issue(s)))).toEqual(['trigger', 'timing', 'checks', 'checks', 'checks', 'order', 'order', 'exit'])
    expect(stepOfIssue(issue(undefined))).toBe('trigger')
  })
})
