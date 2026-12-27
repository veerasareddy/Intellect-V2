// The engine's codes of a decision in plain words. Only names are given here; every reason is a text
// of the engine's.
import type { DecisionRow, EndedBy, JudgedNode, MarketContext, OptionContract, StrikeReadings } from '@/contract/types'
import { plainWord, written } from '@/shared/decimal'
import { label } from './names'
import { namedValue } from './values'

type Gate = NonNullable<EndedBy['gate']>

const GATES: Readonly<Record<Gate, string>> = {
  session_window: 'Session and trade window', signal_cooling: 'Signal cooling', strategy_rules: 'Strategy rules',
  strike_selection: 'Strike selection', vog: 'VOG', plan_version: 'Plan version', live_approval: 'Live approval',
  sizing: 'Sizing', bounds: 'Order bounds', risk_rails: 'Risk rails', plan_step: 'Plan step', reservation: 'Reservation',
  mode: 'Mode', quote_qualified: 'Quote check', price_band: 'Price band', venue_ready: 'Broker ready',
  intent_valid: 'Intent still valid', liquidation_window: 'Liquidation window',
}
export const gateLabel = (gate: Gate): string => GATES[gate]

/** Where a decision without a trade ended. No gate: it ended before the first one. */
export const stoppedAt = (ended: EndedBy | null): string => {
  if (ended === null) return '—'
  return ended.gate === null ? 'Before the first gate' : gateLabel(ended.gate)
}

export const OUTCOME: Readonly<Record<DecisionRow['outcome'], string>> = {
  APPROVED: '✓ Approved', NO_TRADE: '✕ No trade', SUPPRESSED: '✕ Suppressed',
}
export const BOOK: Readonly<Record<DecisionRow['book'], string>> = { LIVE: 'Live', PAPER: 'Paper', DRY: 'Dry run' }

type Regime = NonNullable<MarketContext['vix']>['regime']
export const REGIME: Readonly<Record<Regime, { readonly words: string; readonly high: boolean }>> = {
  under_15: { words: 'under 15', high: false }, '15_to_20': { words: '15 to 20', high: false },
  '20_to_25': { words: '20 to 25', high: true }, from_25: { words: '25 or more', high: true },
}

/** "SPX 6015 Call"; "—" while there is no contract. */
export const contractWords = (c: OptionContract | null): string =>
  (c === null ? '—' : `${c.instrument} ${String(Number(c.strike))} ${c.side === 'CALL' ? 'Call' : 'Put'}`)

/** The strike's own averages, Moxy and Heikin-Ashi count at the decision, each "—" while unknown. */
export function readingWords(r: StrikeReadings | null): { readonly ema: string; readonly moxy: string; readonly ha: string } {
  if (r === null) return { ema: '—', moxy: '—', ha: '—' }
  const state = (on: boolean | null, yes: string, no: string): string => (on === null ? '—' : on ? yes : no)
  const moxy = [state(r.moxy_bullish, 'MOM↑', 'MOM↓'), state(r.moxy_up, 'ACCEL↑', 'ACCEL↓'), state(r.moxy_above_zero, 'ZERO+', 'ZERO−')]
  const all = [r.ema_8, r.ema_21, r.ema_50]
  return {
    ema: all.every((v) => v === null) ? '—' : all.map((v) => written(v)).join(' / '),
    moxy: moxy.every((m) => m === '—') ? '—' : moxy.join(' '),
    ha: r.heikin_ashi === null ? '—' : `${String(r.heikin_ashi.green)}/${String(r.heikin_ashi.of)}`,
  }
}

/** The engine's id of a contract means nothing on the page: the contract stands beside the gates in words. */
export const valueRows = (values: Readonly<Record<string, unknown>>, currency: string | null): readonly (readonly [string, string])[] =>
  Object.entries(values).filter(([key]) => key !== 'contract').map(([key, value]) => [label(key), namedValue(key, value, currency)] as const)

/** One condition's name: what was looked at, on what and over which bars. */
export const conditionName = (type: string, on: string, frame: string): string => `${label(type)} · ${plainWord(on)}, ${frame}`

/**
 * The conditions of a tree, without its groups: what was looked at, how it came out and the engine's
 * reason, then what it compared.
 */
export function conditionRows(nodes: readonly JudgedNode[], currency: string | null): readonly (readonly [string, string])[] {
  return nodes.flatMap((node) => {
    if (!('type' in node)) return []
    const result = [plainWord(node.result), node.reason].filter((part) => part !== null).join(': ')
    return [[conditionName(node.type, node.on, node.frame), result] as const, ...valueRows(node.values, currency)]
  })
}
