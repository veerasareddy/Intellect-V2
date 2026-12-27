// How long lay between the records of a trade, from the order to the receipt. Each span is the time
// between two records of the journal, nothing more.
import type { JournalEvent } from '@/contract/types'
import { factOf, rolesOf } from './steps'

export interface Span { readonly label: string; readonly ms: number }

type Find = (events: readonly JournalEvent[]) => JournalEvent | undefined

function marks(events: readonly JournalEvent[]) {
  const roles = rolesOf(events)
  const of = (role: string, name: string): Find => (all) =>
    all.find((e) => e.event === name && e.order_id !== null && roles.get(e.order_id) === role)
  const sold: Find = (all) => all.filter((e) => e.event === 'ExecutionConfirmed' && factOf(e, 'side') === 'Sell').at(-1)
  const final: Find = (all) => all.filter((e) => e.event === 'ReceiptIssued').at(-1)
  return { of, sold, final }
}

/** The spans whose two records both stand in the journal, in the order of a trade's life. */
export function spansOf(events: readonly JournalEvent[]): readonly Span[] {
  const { of, sold, final } = marks(events)
  const pairs: readonly (readonly [string, Find, Find])[] = [
    ['Entry order to acknowledged', of('ENTRY', 'OrderCreated'), of('ENTRY', 'OrderAcked')],
    ['Acknowledged to first fill', of('ENTRY', 'OrderAcked'), of('ENTRY', 'ExecutionConfirmed')],
    ['First fill to protection acknowledged', of('ENTRY', 'ExecutionConfirmed'), of('PROTECT', 'OrderAcked')],
    ['First fill to last sell', of('ENTRY', 'ExecutionConfirmed'), sold],
    ['Last sell to latest receipt', sold, final],
  ]
  return pairs.flatMap(([label, from, to]) => {
    const [start, end] = [from(events), to(events)]
    const ms = start === undefined || end === undefined ? Number.NaN : Date.parse(end.at) - Date.parse(start.at)
    return ms >= 0 ? [{ label, ms }] : []
  })
}
