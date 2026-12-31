// Which books of totals are shown.
import type { PerBook, PositionTotals } from '@/contract/types'

interface Book { readonly label: string | null; readonly totals: PositionTotals }

const holds = (t: PositionTotals): boolean => t.positions > 0 || t.working_orders > 0

/** The books to show. A dry run is never added to what is open at a broker: each has its own row. */
export function books({ real, dry_run }: PerBook<PositionTotals>): readonly Book[] {
  if (holds(real) && holds(dry_run)) return [{ label: 'At the broker', totals: real }, { label: 'Dry run', totals: dry_run }]
  if (holds(dry_run)) return [{ label: 'Dry run', totals: dry_run }]
  return [{ label: null, totals: real }]
}
