import type { Statistics } from '@/contract/types'
import type { DonutTone } from '@/shared/Donut'
import { written } from '@/shared/decimal'

/** Fewer trades than this make a rate noisy; the page marks it rather than hiding it. */
const THIN = 5
export const isThin = (trades: number): boolean => trades < THIN

export function milliseconds(ms: number | null): string {
  if (ms === null) return '—'
  return ms < 1000 ? `${String(Math.round(ms))} ms` : `${(ms / 1000).toFixed(1)} s`
}

/** Entry slippage in ticks: fill minus limit, so a minus sign is a better price than the limit asked for. */
export const ticks = (value: string | null): string => (value === null ? '—' : `${Number(value) > 0 ? '+' : ''}${written(value)} ticks`)

type Exit = Statistics['exits'][number]['of']
const EXIT_TONES: Readonly<Record<NonNullable<Exit>, DonutTone>> = {
  FILL_PROTECTION: 'good', SHIELD_REPRICE: 'good', SOFT_STOP: 'bad', HARD_STOP: 'bad', EXTENSION_LOSS: 'bad', STALE_SELL_RESCUE: 'bad',
  TIME_STOP_PROFIT_LOCK: 'cyan', MAX_HOLD: 'purple', LIQUIDATION_WINDOW: 'purple', OWNER_MODIFY: 'gold', OWNER_FLATTEN: 'gold', OWNER_LIMIT_EXIT: 'gold',
}
/** The colour of an exit reason's slice: targets green, stops red, the rest by kind. */
export const exitTone = (reason: Exit): DonutTone => (reason === null ? 'muted' : EXIT_TONES[reason])

export const RESULTS = { WIN: { label: 'Wins', tone: 'good' }, LOSS: { label: 'Losses', tone: 'bad' }, FLAT: { label: 'Flat', tone: 'muted' } } as const
export const SIDES = { CALL: { label: 'CALL', tone: 'good' }, PUT: { label: 'PUT', tone: 'bad' } } as const

export const VIX_BUCKETS = { under_15: 'Under 15', '15_to_20': '15 to 20', '20_to_25': '20 to 25', from_25: '25 and over' } as const

/** The zone of a table of entry times, as people here say it. */
export const zoneWord = (zone: string): string => (zone === 'America/New_York' ? 'ET' : zone)
