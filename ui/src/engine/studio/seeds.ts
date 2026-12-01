// The definitions the install starts with. They are ordinary definitions marked TEMPLATE (REQ-STU-017): their bodies are what the configuration holds
// for them today, and pausing or resuming one switches the very setting the engine reads (`oss.*.enabled`, `scanner.*.enabled`, `lane.*.enabled`).
import type { ConfigAuthority } from '../config'
import { CONFIRM, gateOf, OFF_GATE } from './presets'
import type { Body, DefKind } from './types'
export interface Seed { readonly id: string; readonly kind: DefKind; readonly name: string; readonly prefix: 'oss' | 'scanner' | 'lane' }
export const SEEDS: readonly Seed[] = [
  { id: 'spx_oss_call_2m', kind: 'SCANNER', name: 'SPX option strike scanner · calls · 2m', prefix: 'oss' },
  { id: 'spx_oss_put_2m', kind: 'SCANNER', name: 'SPX option strike scanner · puts · 2m', prefix: 'oss' },
  { id: 'es_5pt_move_call', kind: 'SCANNER', name: 'ES 5-point move · call', prefix: 'scanner' },
  { id: 'spy_5pt_move_put', kind: 'SCANNER', name: 'SPY 5-point move · put', prefix: 'scanner' },
  { id: 'spx_oss_2m', kind: 'STRATEGY', name: 'SPX strikes · DAY shield', prefix: 'lane' },
  { id: 'es_5pt_scalper', kind: 'STRATEGY', name: 'ES scalper · RAPID shield', prefix: 'lane' },
]
/** The setting that is a seeded definition's pause switch, or nothing for a definition the owner made. */
export const enabledKey = (seed: Seed | undefined): string | null => (seed ? `${seed.prefix}.${seed.id}.enabled` : null)
const frameOf = (seconds: unknown): string => (typeof seconds === 'number' ? `${String(seconds / 60)}m` : '2m')
/** The one-scanner body (ADR-0022) of an option strike scanner the engine already runs: its trigger is a condition that looks at the option strike. */
function strikeScanner(seed: Seed, cfg: ConfigAuthority): Body {
  const v = (k: string): unknown => cfg.get(`${seed.prefix}.${seed.id}.${k}`)
  return {
    trade: v('instrument'), direction: v('direction'), cooldown_seconds: v('cooldown_seconds'),
    strike: { price_min: v('price_min'), price_max: v('price_max'), delta_min: 0.1, delta_max: 0.7 },
    root: { op: 'ALL', items: [{ type: 'ema_cross', on: 'STRIKE', frame: frameOf(v('timeframe_s')), params: { fast: v('ema_fast'), slow: v('ema_slow'), direction: 'above' } }] },
  }
}
/** The V1 "5-point move" scanners: the instrument has moved five points in the direction of the trade on one bar of the configured time frame. */
function pointMove(v: (k: string) => unknown): Body {
  const direction = v('direction')
  const on = typeof v('symbol') === 'string' ? String(v('symbol')) : ''
  const frame = typeof v('timeframe') === 'string' ? String(v('timeframe')) : '5m'
  return { trade: on, direction, cooldown_seconds: 60, root: { op: 'ALL', items: [{ type: 'price_move', on, frame, params: { direction: direction === 'PUT' ? 'down' : 'up', points: 5, bars: 1 } }] } }
}
const listOf = (v: unknown): string[] => (typeof v === 'string' ? v.split(',').map((x) => x.trim()).filter((x) => x !== '' && x !== '[]') : [])
const windowsOf = (v: unknown): { from: string; to: string }[] => listOf(v).flatMap((w) => { const [from, to] = w.split(/[–-]/); return from === undefined || to === undefined ? [] : [{ from: from.trim(), to: to.trim() }] })
/** A strategy lane as the configuration holds it, in the shape of a definition: the gates are the V1 Veera rules and VOG switches, read into the conditions they stand for. */
function laneBody(v: (k: string) => unknown): Body {
  const direction = v('direction')
  const gates = Object.fromEntries((direction === 'BOTH' ? ['CALL', 'PUT'] : [String(direction)]).map((side) => [side, OFF_GATE]))
  const vog = v('vog.enabled') === true
  return {
    scanner_ids: listOf(v('scanner_ids')), direction, windows: windowsOf(v('trade_windows')), time_zone: v('time_zone'), cooldown_minutes: v('cooldown_minutes'), max_concurrent: v('max_concurrent'),
    only_if: gates,
    confirm: { ...(vog ? gateOf('STANDARD', CONFIRM.STANDARD) : OFF_GATE), min_bars: v('vog.min_bars'), max_last_bar_age_min: v('vog.max_last_bar_age_min'), fresh_bars: v('vog.fresh_bars'), no_go_cooldown_s: v('vog.no_go_cooldown_s'), bypass_when_short: v('vog.bypass') },
    buy: { target_delta: v('target_delta'), price_basis: v('entry_price_basis'), discount_pct: v('entry_discount_pct'), timeout_s: v('order_timeout_s') },
    protect: { shield: v('shield'), target_pct: v('target_pct') },
    size: { wealth_plan: v('wealth_plan') },
  }
}
/** A seeded definition's body, read from the configuration it stands for. */
export function bodyOf(seed: Seed, cfg: ConfigAuthority): Body {
  if (seed.prefix === 'oss') return strikeScanner(seed, cfg)
  const v = (k: string): unknown => cfg.get(`${seed.prefix}.${seed.id}.${k}`)
  if (seed.prefix === 'scanner') return pointMove(v)
  return laneBody(v)
}
