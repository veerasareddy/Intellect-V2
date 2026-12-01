import type { Preflight } from '@/data/manual'
import type { Ticket } from './ticket'
/**
 * What the two target boxes show. The one the owner is typing in shows what they typed; the other shows what the engine worked
 * out from it (the percent that earns the dollars, or the dollars the percent earns), so both always tell the same story.
 */
export function targetShown(t: Ticket, r: Preflight['resolved'] | null): { pct: string; usd: string } {
  const price = r ? Number(r.price) : 0
  const pct = t.targetBy === 'usd' && r?.target_px && price > 0 ? ((Number(r.target_px) / price - 1) * 100).toFixed(1) : t.targetPct
  const usd = t.targetBy === 'pct' && r?.target_gain ? Number(r.target_gain).toFixed(2) : t.targetUsd
  return { pct, usd }
}
