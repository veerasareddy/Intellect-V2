// The time left until the close, from the engine's clock and its session times, and which books to show.
import type { PerBook, PositionTotals, SystemStatus } from '@/contract/types'

const TRADED = new Set(['SPX', 'SPY', 'QQQ'])

/** "3h 12m", "12m 05s" or "45s". */
function span(seconds: number): string {
  const h = Math.floor(seconds / 3600)
  const m = Math.floor((seconds % 3600) / 60)
  const s = Math.floor(seconds % 60)
  if (h > 0) return `${String(h)}h ${String(m).padStart(2, '0')}m`
  return m > 0 ? `${String(m)}m ${String(s).padStart(2, '0')}s` : `${String(s)}s`
}

/**
 * The time to the earliest close among the traded instruments that are open. "Closed" when none is
 * open, "—" when the engine has not said: an instrument it calls unknown is not taken as closed.
 */
export function timeLeft(sessions: SystemStatus['sessions']): { text: string; open: boolean } {
  const traded = (sessions?.instruments ?? []).filter((one) => TRADED.has(one.id))
  if (sessions === undefined || traded.length === 0 || traded.some((one) => one.state === 'UNKNOWN')) return { text: '—', open: false }
  const closes = traded.flatMap((one) => (one.state === 'OPEN' && one.close !== null ? [Date.parse(one.close)] : []))
  if (closes.length === 0) return { text: traded.every((one) => one.state === 'CLOSED') ? 'Closed' : '—', open: false }
  return { text: span(Math.max(0, (Math.min(...closes) - Date.parse(sessions.now)) / 1000)), open: true }
}

interface Book { readonly label: string | null; readonly totals: PositionTotals }

const holds = (t: PositionTotals): boolean => t.positions > 0 || t.working_orders > 0

/** The books to show. A dry run is never added to what is open at a broker: each has its own row. */
export function books({ real, dry_run }: PerBook<PositionTotals>): readonly Book[] {
  if (holds(real) && holds(dry_run)) return [{ label: 'At the broker', totals: real }, { label: 'Dry run', totals: dry_run }]
  if (holds(dry_run)) return [{ label: 'Dry run', totals: dry_run }]
  return [{ label: null, totals: real }]
}
