// The order ticket's own state: what the owner has chosen so far. Nothing here is a trading decision, and
// nothing is chosen for the owner: there is no stored default yet, so the ticket starts without a strike and
// without a target.
export type Right = 'C' | 'P'
export type EntryKey = 'ASK' | 'MID' | 'BID' | 'CUSTOM'
export const DELTA_PRESETS: readonly number[] = [0.1, 0.2, 0.3, 0.4, 0.5]
/** Percent above the entry price. */
export const TARGET_PRESETS: readonly number[] = [5, 10, 15, 25, 40, 50]
export const QTY_PRESETS: readonly number[] = [1, 2, 5, 10, 25]

export interface Ticket {
  readonly right: Right
  /** The strike loaded into the ticket, or null until one is chosen. */
  readonly strike: number | null
  /** The delta preset the owner tapped, or null. */
  readonly delta: number | null
  readonly entry: EntryKey
  readonly customPrice: string
  readonly qty: string
  readonly targetOn: boolean
  /** Percent above the entry, as typed; empty until the owner chooses one. */
  readonly targetPct: string
  readonly quick: boolean
}

export type TicketAction =
  | { readonly kind: 'right'; readonly right: Right }
  | { readonly kind: 'load'; readonly right: Right; readonly strike: number; readonly entry?: EntryKey }
  | { readonly kind: 'strike'; readonly strike: number }
  | { readonly kind: 'delta'; readonly delta: number; readonly strike: number | null }
  | { readonly kind: 'entry'; readonly entry: EntryKey }
  | { readonly kind: 'custom'; readonly text: string }
  | { readonly kind: 'qty'; readonly text: string }
  | { readonly kind: 'target'; readonly on: boolean }
  | { readonly kind: 'targetPct'; readonly text: string }
  | { readonly kind: 'quick'; readonly on: boolean }

export const INITIAL_TICKET: Ticket = {
  right: 'C', strike: null, delta: null, entry: 'ASK', customPrice: '', qty: '1', targetOn: true, targetPct: '', quick: false,
}

type Choice = Extract<TicketAction, { readonly kind: 'right' | 'load' | 'strike' | 'delta' }>

/** The actions that choose the contract. */
function chose(t: Ticket, a: Choice): Ticket {
  switch (a.kind) {
    case 'right': return { ...t, right: a.right }
    case 'load': return { ...t, right: a.right, strike: a.strike, ...(a.entry === undefined ? {} : { entry: a.entry }) }
    case 'strike': return { ...t, strike: a.strike }
    case 'delta': return { ...t, delta: a.delta, strike: a.strike ?? t.strike }
  }
}

export function ticketReducer(t: Ticket, a: TicketAction): Ticket {
  switch (a.kind) {
    case 'right': case 'load': case 'strike': case 'delta': return chose(t, a)
    case 'entry': return { ...t, entry: a.entry }
    case 'custom': return { ...t, customPrice: a.text, entry: 'CUSTOM' }
    case 'qty': return { ...t, qty: a.text }
    case 'target': return { ...t, targetOn: a.on }
    case 'targetPct': return { ...t, targetPct: a.text }
    case 'quick': return { ...t, quick: a.on }
  }
}
