// The events of a trade as steps under the headings of the story. Which heading an event stands under
// is presentation: the one table below says it by the kind of the event, and an order's events stand
// under what the order was for. No figure and no reason is worked out here.
import type { DecisionDetail, Fact, FactValue, JournalEvent, Trade } from '@/contract/types'
import { percentWritten } from '@/shared/decimal'
import { label, spoken } from '../logic/names'
import { amountText, stateOf } from '../logic/tradeWords'
import { namedValue, priceText } from '../logic/values'
import { expiryOf, managementChanges } from './ending'
import type { Line, Phase, Step, Tone } from './view'

export const PHASES: readonly Phase[] = [
  { key: 'signal', title: 'The signal', icon: '📡' }, { key: 'plan', title: 'The plan', icon: '📋' },
  { key: 'entry', title: 'Entry', icon: '🟢' }, { key: 'protection', title: 'Protection', icon: '🛡' },
  { key: 'exit', title: 'Exit', icon: '🏁' }, { key: 'receipt', title: 'Receipt', icon: '🧾' },
  { key: 'records', title: 'The records', icon: '📒' },
]

interface Kind { readonly title: string; readonly phase?: string; readonly tone?: Tone; readonly bookkeeping?: boolean }
const EVENTS: Readonly<Record<string, Kind>> = {
  TradePlanned: { title: 'Trade planned', phase: 'plan' },
  TradeStateChanged: { title: 'Trade state', bookkeeping: true },
  RiskReservationReleased: { title: 'Risk reservation released', bookkeeping: true },
  OrderCreated: { title: 'Order created' }, OrderSubmitted: { title: 'Order sent' }, OrderAcked: { title: 'Broker acknowledged', tone: 'ok' },
  OrderRejected: { title: 'Order rejected', tone: 'bad' }, OrderUnknown: { title: 'Order state unknown', tone: 'warn' },
  OrderNotSent: { title: 'Order not sent', tone: 'bad' }, OrderNotAccepted: { title: 'Order not accepted', tone: 'bad' },
  OrderCancelRequested: { title: 'Cancel requested' }, OrderCancelled: { title: 'Order cancelled' },
  OrderReplaceRequested: { title: 'Change requested' }, OrderReplaced: { title: 'Order changed' }, OrderExpired: { title: 'Order expired' },
  OrderOwnerAcknowledged: { title: 'Acknowledged by the owner', tone: 'warn' },
  OrderResolvedOffPlatform: { title: 'Settled with the broker directly', tone: 'warn' },
  LateFillWatchReleased: { title: 'Watch for a late fill ended', bookkeeping: true },
  ExecutionConfirmed: { title: 'Fill', tone: 'ok' }, ExecutionCorrected: { title: 'Fill corrected', tone: 'warn' },
  CommissionReported: { title: 'Fees reported', bookkeeping: true }, LedgerEntryPosted: { title: 'Ledger entry', bookkeeping: true },
  AllocationChanged: { title: 'Position updated', bookkeeping: true },
  ProtectionChanged: { title: 'Protection', phase: 'protection' }, ShieldStateChanged: { title: 'Shield', phase: 'protection' },
  ReceiptIssued: { title: 'Receipt issued', phase: 'receipt', tone: 'ok' },
}
/** What an order was for, as the event that created it says. */
const ROLE_PHASE: Readonly<Record<string, string>> = { ENTRY: 'entry', PROTECT: 'protection', EXIT: 'exit' }

const capital = (words: string): string => words.replace(/^\w/, (c) => c.toUpperCase())

function factValue(name: string, { kind, value }: FactValue, currency: string | null): string {
  switch (kind) {
    case 'TEXT': return namedValue(name, value, currency)
    case 'COUNT': return String(value)
    case 'QTY': return value
    case 'PRICE': return priceText(value, currency)
    case 'PERCENT': return percentWritten(value)
    case 'MONEY': return amountText(value, false)
    case 'REASON': return value.message
  }
}

/** Ids of the engine and of the broker mean nothing on the page. */
const HIDDEN = new Set(['contract', 'execution', 'broker_reference'])
export const factLines = (facts: readonly Fact[], currency: string | null): readonly Line[] =>
  facts.filter((f) => !HIDDEN.has(f.name)).map((f) => ({ label: label(f.name), value: factValue(f.name, f.value, currency) }))

export const factOf = (event: JournalEvent, name: string, currency: string | null = null): string | null => {
  const found = event.facts.find((f) => f.name === name)
  return found === undefined ? null : factValue(found.name, found.value, currency)
}

/** Each order's purpose, by its id. */
export function rolesOf(events: readonly JournalEvent[]): ReadonlyMap<string, string> {
  return new Map(events.flatMap((e) => {
    const role = e.event === 'OrderCreated' ? e.facts.find((f) => f.name === 'role') : undefined
    return e.order_id !== null && role?.value.kind === 'TEXT' ? [[e.order_id, role.value.value] as const] : []
  }))
}

const spaced = (name: string): string => capital(name.replace(/([a-z])([A-Z])/g, '$1 $2').toLowerCase())

const rejected = ({ reject }: JournalEvent): readonly Line[] => {
  if (reject === null) return []
  const venue = reject.venue_text === null ? [] : [{ label: 'The broker said', value: reject.venue_text }]
  return [{ label: 'Why', value: reject.message }, ...venue]
}

/** The state of the trade itself reads as it does in the list. */
function lines(event: JournalEvent, currency: string | null): readonly Line[] {
  const state = event.event === 'TradeStateChanged' ? event.facts.find((f) => f.name === 'state')?.value : undefined
  if (state?.kind !== 'TEXT') return factLines(event.facts, currency)
  const known = stateOf({ state: state.value as Trade['state'] }) as { readonly label: string } | undefined
  return [{ label: 'State', value: known?.label ?? spoken(state.value) }]
}

/** `changes`: the events that change who manages the trade, which are no bookkeeping. */
function stepOf(event: JournalEvent, roles: ReadonlyMap<string, string>, currency: string | null, changes: ReadonlySet<string>): Omit<Step, 'n'> {
  const kind = EVENTS[event.event] ?? { title: spaced(event.event) }
  const role = event.order_id === null ? undefined : roles.get(event.order_id)
  // Never the heading of the event before: what names none of its own stands under the records.
  const phase = (role === undefined ? undefined : ROLE_PHASE[role]) ?? kind.phase ?? 'records'
  const changed = changes.has(event.event_id)
  const title = changed ? 'Management changed' : (expiryOf(event) ?? kind.title)
  const bookkeeping = !changed && (kind.bookkeeping ?? false)
  return { ts: event.at, phase, title, tone: changed ? 'warn' : (kind.tone ?? 'info'), bookkeeping, facts: [...lines(event, currency), ...rejected(event)] }
}

/** The signal first, where the engine decided the trade, then every event in the order of the journal. */
export function stepsOf(events: readonly JournalEvent[], decision: DecisionDetail | null, currency: string | null): readonly Step[] {
  const roles = rolesOf(events)
  const signal: Omit<Step, 'n'>[] = decision === null ? [] : [{
    ts: decision.at, phase: 'signal', title: `Signal from ${decision.scanner?.name ?? 'a scanner'}`, tone: 'ok', bookkeeping: false,
    facts: [{ label: 'Strategy', value: decision.strategy?.name ?? '—' }],
  }]
  const changes = managementChanges(events)
  return [...signal, ...events.map((event) => stepOf(event, roles, currency, changes))].map((step, i) => ({ n: i + 1, ...step }))
}

const CHANGES = new Set(['OrderReplaceRequested', 'OrderReplaced'])

/** Every change of an order after the first fill, each with its time. */
export function changesAfterEntry(events: readonly JournalEvent[], currency: string | null): readonly Step[] {
  const filled = events.findIndex((e) => e.event === 'ExecutionConfirmed')
  const roles = rolesOf(events)
  const after = filled < 0 ? [] : events.slice(filled + 1)
  return after.filter((e) => CHANGES.has(e.event)).map((event, i) => ({ n: i + 1, ...stepOf(event, roles, currency, managementChanges(events)) }))
}
