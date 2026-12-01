import type { ChainRowView, OptionView } from '@/data/manual'
import type { Right } from './ticket'
const optionOf = (row: ChainRowView, right: Right): OptionView => (right === 'C' ? row.call : row.put)
/** The option at a strike and right, or null when the chain has no such strike. */
export function optionAt(rows: readonly ChainRowView[], strike: number | null, right: Right): OptionView | null {
  const row = rows.find((r) => r.strike === strike)
  return row ? optionOf(row, right) : null
}
const quoted = (o: OptionView): boolean => o.bid > 0 && o.ask > 0
/**
 * The strike whose delta is closest to the wanted one, ignoring contracts with no two-sided quote. A put's delta is
 * negative, so the size of the delta is compared. Ties go to the lower strike, so the pick never flickers.
 */
export function pickByDelta(rows: readonly ChainRowView[], right: Right, wanted: number): number | null {
  let best: { strike: number; gap: number } | null = null
  for (const r of rows) {
    const o = optionOf(r, right)
    if (!quoted(o)) continue
    const gap = Math.abs(Math.abs(o.delta) - wanted)
    if (best === null || gap < best.gap - 1e-12) best = { strike: r.strike, gap }
  }
  return best?.strike ?? null
}
/** The strike one row up or down the list from `strike`, staying inside the chain. With no strike chosen it starts at the ATM row. */
export function neighbourStrike(rows: readonly ChainRowView[], strike: number | null, step: 1 | -1): number | null {
  if (rows.length === 0) return null
  const at = rows.findIndex((r) => r.strike === strike)
  const from = at >= 0 ? at : Math.max(0, rows.findIndex((r) => r.atm))
  return rows[Math.min(rows.length - 1, Math.max(0, from + (at >= 0 ? step : 0)))]?.strike ?? null
}
