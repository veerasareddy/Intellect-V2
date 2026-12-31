// Which strike a delta preset or an arrow key loads. The deltas are the engine's.
import type { ChainStrike, OptionChain } from '@/contract/types'
import type { Right } from './ticket'

const optionOf = (row: ChainStrike, right: Right) => (right === 'C' ? row.call : row.put)

/**
 * The strike whose delta is closest to the wanted one, ignoring contracts with no two-sided quote or no
 * delta. A put's delta is negative, so the size is compared. Ties go to the lower strike.
 */
export function pickByDelta(chain: OptionChain | null, right: Right, wanted: number): number | null {
  let best: { strike: number; gap: number } | null = null
  for (const row of chain?.strikes ?? []) {
    const o = optionOf(row, right)
    if (o === null) continue
    if (o.delta === null || o.bid === null || o.ask === null) continue
    const gap = Math.abs(Math.abs(Number(o.delta)) - wanted)
    if (best === null || gap < best.gap - 1e-9) best = { strike: Number(row.strike), gap }
  }
  return best?.strike ?? null
}

/** The strike one row up or down the list, staying inside the chain. With none chosen it starts at the ATM row. */
export function neighbourStrike(chain: OptionChain | null, strike: number | null, step: 1 | -1): number | null {
  const rows = chain?.strikes ?? []
  if (rows.length === 0) return null
  const at = rows.findIndex((r) => Number(r.strike) === strike)
  const from = at >= 0 ? at : Math.max(0, rows.findIndex((r) => r.strike === chain?.atm_strike))
  const row = rows[Math.min(rows.length - 1, Math.max(0, from + (at >= 0 ? step : 0)))]
  return row === undefined ? null : Number(row.strike)
}
