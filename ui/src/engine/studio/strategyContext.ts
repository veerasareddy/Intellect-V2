// What a strategy is checked against that is not in the strategy itself: the time zones a window may be written in, and what each shield does as Config → Shields sets it.
// A strategy picks a shield; the numbers stay in one place (13 §4).
import type { ConfigAuthority } from '../config'
import { CONFIRM, gateOf, ONLY_IF } from './presets'
import type { ShieldWords } from './strategyCheck'
import type { Body } from './types'
export const ZONES: readonly { readonly value: string; readonly label: string }[] = [{ value: 'America/New_York', label: 'New York' }, { value: 'America/Chicago', label: 'Chicago' }]
export interface ShieldFacts { readonly hard_stop_pct: number; readonly soft_stop_pct: number | null; readonly time_stop_minutes: number; readonly max_hold_minutes: number }
export function shieldFacts(cfg: ConfigAuthority, shield: 'rapid' | 'day'): ShieldFacts {
  const k = (name: string): string => `shield.${shield}.${name}`
  return { hard_stop_pct: cfg.num(k('hard_stop_pct')), soft_stop_pct: cfg.bool(k('soft_stop_enabled')) ? cfg.num(k('soft_stop_pct')) : null, time_stop_minutes: cfg.num(k('time_stop_minutes')), max_hold_minutes: cfg.num(k('max_hold_minutes')) }
}
const pct = (v: number): string => `${String(Math.round(v * 1000) / 10)}%`
const wordsOf = (f: ShieldFacts): string => [`hard stop ${pct(f.hard_stop_pct)}`, f.soft_stop_pct === null ? 'no soft stop' : `soft stop ${pct(f.soft_stop_pct)}`, `time stop ${String(f.time_stop_minutes)} min`, `longest hold ${String(f.max_hold_minutes)} min`].join(', ')
export const shieldWords = (cfg: ConfigAuthority): ShieldWords => ({ RAPID: wordsOf(shieldFacts(cfg, 'rapid')), DAY: wordsOf(shieldFacts(cfg, 'day')) })
/** What a new strategy starts with: the V1 defaults of 12 §4, Standard on the strike's chart, no market gate, and no wealth plan (a trade is then sized by the configured amount), so every setting has a value to change. Calls, puts or both is the owner's to choose. */
export const strategyStarting = (): Body => ({
  scanner_ids: [], windows: [{ from: '09:35', to: '15:30' }], time_zone: ZONES[0]?.value ?? '', cooldown_minutes: 15, max_concurrent: 1, only_if: {},
  confirm: { ...gateOf('STANDARD', CONFIRM.STANDARD), min_bars: 200, max_last_bar_age_min: 10, fresh_bars: 8, no_go_cooldown_s: 300, bypass_when_short: false },
  buy: { target_delta: 0.3, price_basis: 'BID', discount_pct: 0, timeout_s: 300 }, protect: { shield: 'DAY', target_pct: 0.25 }, size: { wealth_plan: null },
})
/** What the strategy editor offers: the starting body, the presets of both gates, the ways to price an entry, the time zones, the wealth plans and what each shield does. */
export function strategyPart(cfg: ConfigAuthority, plans: readonly string[]) {
  return {
    starting: strategyStarting(), default_amount: cfg.num('manual.default_capital'),
    presets: { only_if: ONLY_IF, confirm: CONFIRM },
    price_bases: [{ value: 'BID', label: 'The bid' }, { value: 'MID', label: 'The middle of bid and ask' }, { value: 'ASK', label: 'The ask' }],
    zones: ZONES, plans, shields: { RAPID: shieldFacts(cfg, 'rapid'), DAY: shieldFacts(cfg, 'day') },
  }
}
