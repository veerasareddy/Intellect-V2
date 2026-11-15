// Tick grid rounding from the instrument registry (REQ-MD-008, REQ-UI-030).
// Integer arithmetic on micro-dollars; a price already on its tick never changes.
import type { Instrument, TickTier, VenueId } from './instrument'
import type { Px } from './money'

function grid(inst: Instrument, venue?: VenueId): TickTier[] {
  return (venue && inst.venueTickOverrides[venue]) || inst.tickGrid
}

/** Tick that applies to `px`. */
export function tickFor(inst: Instrument, px: Px, venue?: VenueId): Px {
  for (const t of grid(inst, venue)) if (t.belowPx === null || px < t.belowPx) return t.tick
  throw new Error(`tick grid for ${inst.symbol} has no open-ended tier`)
}

export function isOnTick(inst: Instrument, px: Px, venue?: VenueId): boolean {
  return px % tickFor(inst, px, venue) === 0
}

/**
 * Round onto the grid. Entry limits round down, targets round up, ladder rungs round down
 * (11-market-data §2). The tier is re-checked after rounding so a price that crosses a
 * tier boundary lands on the tier that applies to the result.
 */
export function roundToTick(inst: Instrument, px: Px, dir: 'up' | 'down', venue?: VenueId): Px {
  const tick = tickFor(inst, px, venue)
  if (px % tick === 0) return px
  let r = dir === 'down' ? Math.floor(px / tick) * tick : Math.ceil(px / tick) * tick
  const t2 = tickFor(inst, r, venue)
  if (r % t2 !== 0) r = dir === 'down' ? Math.floor(r / t2) * t2 : Math.ceil(r / t2) * t2
  return r
}

/** Move `n` ticks from px (negative = down), staying on the grid. */
export function stepTicks(inst: Instrument, px: Px, n: number, venue?: VenueId): Px {
  let p = roundToTick(inst, px, n < 0 ? 'down' : 'up', venue)
  for (let i = 0; i < Math.abs(n); i++) {
    const t = tickFor(inst, n < 0 ? p - 1 : p, venue)
    p = n < 0 ? p - t : p + t
  }
  return Math.max(p, tickFor(inst, 1, venue))
}
