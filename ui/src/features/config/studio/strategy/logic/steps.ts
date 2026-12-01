import type { Check, DefinitionRow, StrategyBody } from '@/data/studio'
import { toneOf, type Step } from '@/shared/stepTypes'
import { sidesOf } from './strategy'
export type StrategyStep = 'trigger' | 'timing' | 'checks' | 'order' | 'exit'
const SECTION: Readonly<Record<string, StrategyStep>> = { scanners: 'trigger', when: 'timing', 'only_if.CALL': 'checks', 'only_if.PUT': 'checks', confirm: 'checks', buy: 'order', size: 'order', protect: 'exit' }
/** Which step of the strategy editor a problem belongs to. */
export const stepOfIssue = (issue: Check['issues'][number]): StrategyStep => SECTION[issue.section ?? ''] ?? 'trigger'
const SIDE = { CALL: 'calls', PUT: 'puts', BOTH: 'calls and puts' } as const
const PRESET = { OFF: 'off', STANDARD: 'standard', STRICT: 'strict', CUSTOM: 'custom' } as const
const pct = (v: number): string => `${String(Math.round(v * 1000) / 10)}%`
const dollars = (v: number): string => `$${v.toLocaleString('en-US')}`
function trigger(body: StrategyBody, scanners: readonly DefinitionRow[]): string {
  const names = body.scanner_ids.map((id) => scanners.find((s) => s.id === id)?.name ?? id)
  const what = names.length === 0 ? 'no scanner yet' : names.length === 1 ? (names[0] ?? '') : `${String(names.length)} scanners`
  return `${body.direction === undefined ? 'Side not chosen' : SIDE[body.direction]} · ${what}`
}
const timing = (b: StrategyBody): string => `${b.windows.map((w) => `${w.from}–${w.to}`).join(', ') || 'no window'} · rest ${String(b.cooldown_minutes)} min · ${String(b.max_concurrent)} open`
const marketOff = (b: StrategyBody): boolean => sidesOf(b.direction).every((s) => (b.only_if[s]?.preset ?? 'OFF') === 'OFF')
function checks(b: StrategyBody): string {
  const sides = sidesOf(b.direction)
  const market = sides.length === 0 ? 'market: choose the sides first' : `market: ${sides.map((s) => `${s === 'CALL' ? 'calls' : 'puts'} ${PRESET[b.only_if[s]?.preset ?? 'OFF']}`).join(', ')}`
  return `${market} · strike chart: ${PRESET[b.confirm.preset]}`
}
const sizing = (b: StrategyBody, amount: number): string => (b.size.wealth_plan === null ? `${dollars(amount)} configured amount` : `plan ${b.size.wealth_plan}`)
/** The five steps of the strategy editor in the order a strategy acts, each with what it says now in a few words and whether the engine found something wrong in it. */
export function strategySteps(body: StrategyBody, issues: Check['issues'], scanners: readonly DefinitionRow[], amount: number): Step[] {
  const bad = (s: StrategyStep): number => issues.filter((i) => stepOfIssue(i) === s).length
  const basis = { BID: 'bid', MID: 'mid', ASK: 'ask' } as const
  const make = (key: StrategyStep, title: string, summary: string, off = false): Step => ({ key, title, summary, tone: toneOf(bad(key), off) })
  return [
    make('trigger', 'Trigger', trigger(body, scanners)),
    make('timing', 'Timing', timing(body)),
    make('checks', 'Checks', checks(body), marketOff(body) && body.confirm.preset === 'OFF'),
    make('order', 'Order', `delta ${body.buy.target_delta.toFixed(2)} · ${basis[body.buy.price_basis]}${body.buy.discount_pct > 0 ? ` −${pct(body.buy.discount_pct)}` : ''} · ${sizing(body, amount)}`),
    make('exit', 'Exit', `${body.protect.shield === 'RAPID' ? 'Rapid' : 'Day'} shield · target ${pct(body.protect.target_pct)}`),
  ]
}
