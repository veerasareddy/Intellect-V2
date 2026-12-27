import type { OpenSpread } from '@/data/spreads'
/** Whether the exit rules of a spread rest on purpose: it closes already, or it is a dry run and sends no order. */
export const isPaused = (s: Pick<OpenSpread, 'state' | 'book'>): boolean => s.state !== 'OPEN' || s.book === 'DRY'
/** How far the market is from the nearest short strike of a spread, in points and in expected moves; negative once that strike is breached. Null when no short leg has a figure. */
export function nearestCushion(legs: OpenSpread['legs']): { pts: number; em: number | null } | null {
  let best: { pts: number; em: number | null } | null = null
  for (const l of legs) {
    if (l.side !== 'SELL' || l.cushion_pts === null) continue
    if (best === null || l.cushion_pts < best.pts) best = { pts: l.cushion_pts, em: l.cushion_em }
  }
  return best
}
