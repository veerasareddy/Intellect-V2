// What the journal says of who manages a trade and of how it ended at expiry. The page reads the
// facts the engine recorded and names them; it decides neither.
import type { JournalEvent } from '@/contract/types'

const text = (event: JournalEvent, name: string): string | null => {
  const found = event.facts.find((f) => f.name === name)?.value
  return found?.kind === 'TEXT' ? found.value : null
}

/** The events that change who manages the trade. */
export function managementChanges(events: readonly JournalEvent[]): ReadonlySet<string> {
  let before = 'SYSTEM_MANAGED'
  return new Set(events.flatMap((e) => {
    const policy = e.event === 'AllocationChanged' ? text(e, 'policy') : null
    if (policy === null || policy === before) return []
    before = policy
    return [e.event_id]
  }))
}

/** Whether the owner manages the trade now, as the last record of its position says. */
export const ownerManages = (events: readonly JournalEvent[]): boolean =>
  events.flatMap((e) => (e.event === 'AllocationChanged' ? [text(e, 'policy')] : [])).at(-1) === 'USER_MANAGED'

const EXPIRED: Readonly<Record<string, string>> = {
  WORTHLESS: 'Expired worthless', CASH_SETTLED: 'Settled in cash', EXERCISED: 'Exercised', ASSIGNED: 'Assigned',
}

/** "Expired worthless" for the report of an expiry, which the journal holds like a fill; null for another event. */
export function expiryOf(event: JournalEvent): string | null {
  const outcome = text(event, 'outcome')
  return outcome === null ? null : (EXPIRED[outcome] ?? null)
}

/** How the trade ended at expiry, or null where it did not. */
export const expiredAs = (events: readonly JournalEvent[]): string | null => events.map(expiryOf).find((words) => words !== null) ?? null
