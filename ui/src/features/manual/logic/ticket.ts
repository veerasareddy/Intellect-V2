// The order ticket's own state: what the owner has chosen so far. Nothing here is a trading decision. The engine
// sizes the order, snaps the price, works out the target and checks every rule; this only remembers the choices.
export type Right = 'C' | 'P'
export type EntryKey = 'ASK' | 'MID' | 'BID' | 'D5' | 'D10' | 'D15' | 'CUSTOM'
export const DELTA_PRESETS: readonly number[] = [0.1, 0.2, 0.3, 0.4, 0.5]
export const TARGET_PRESETS: readonly number[] = [5, 10, 15, 25, 40, 50]
export const CAPITAL_PRESETS: readonly number[] = [1000, 2500, 5000, 10000, 25000]
export const QTY_PRESETS: readonly number[] = [1, 2, 5, 10, 25]
export interface Ticket {
  readonly right: Right
  /** The strike loaded into the ticket, or null until one is chosen. */
  readonly strike: number | null
  readonly delta: number
  readonly entry: EntryKey
  readonly customPrice: string
  readonly type: 'LMT' | 'MKT'
  readonly qtyMode: 'AUTO' | 'MAN'
  readonly qty: string
  readonly capital: string
  readonly targetOn: boolean
  readonly targetPct: string
  /** The target is set as a percent above the entry, or as dollars to make. */
  readonly targetBy: 'pct' | 'usd'
  readonly targetUsd: string
  readonly quick: boolean
}
export interface TicketDefaults { readonly delta: number; readonly capital: number; readonly target_pct: number; readonly quick_mode: boolean }
export type TicketAction =
  | { readonly kind: 'right'; readonly right: Right }
  | { readonly kind: 'load'; readonly right: Right; readonly strike: number; readonly entry?: EntryKey }
  | { readonly kind: 'strike'; readonly strike: number }
  | { readonly kind: 'delta'; readonly delta: number; readonly strike: number | null }
  | { readonly kind: 'entry'; readonly entry: EntryKey }
  | { readonly kind: 'custom'; readonly text: string }
  | { readonly kind: 'type'; readonly type: 'LMT' | 'MKT' }
  | { readonly kind: 'qtyMode'; readonly mode: 'AUTO' | 'MAN' }
  | { readonly kind: 'qty'; readonly text: string }
  | { readonly kind: 'capital'; readonly text: string }
  | { readonly kind: 'target'; readonly on: boolean }
  | { readonly kind: 'targetPct'; readonly text: string }
  | { readonly kind: 'targetUsd'; readonly text: string }
  | { readonly kind: 'quick'; readonly on: boolean }
  | { readonly kind: 'reset'; readonly defaults: TicketDefaults }
/** The delta preset closest to the configured default. */
const nearestPreset = (delta: number): number => DELTA_PRESETS.reduce((best, p) => (Math.abs(p - delta) < Math.abs(best - delta) ? p : best), DELTA_PRESETS[0] ?? 0.3)
export const initialTicket = (d: TicketDefaults): Ticket => ({
  right: 'C', strike: null, delta: nearestPreset(d.delta), entry: 'ASK', customPrice: '', type: 'LMT', qtyMode: 'AUTO', qty: '1', capital: String(d.capital), targetOn: true, targetPct: String(d.target_pct), targetBy: 'pct', targetUsd: '', quick: d.quick_mode,
})
/** The actions that choose what to buy: the side, the strike and the price. */
function choose(t: Ticket, a: TicketAction): Ticket | null {
  switch (a.kind) {
    case 'right': return { ...t, right: a.right }
    case 'load': return { ...t, right: a.right, strike: a.strike, ...(a.entry === undefined ? {} : { entry: a.entry, type: 'LMT' as const }) }
    case 'strike': return { ...t, strike: a.strike }
    case 'delta': return { ...t, delta: a.delta, strike: a.strike ?? t.strike }
    case 'entry': return { ...t, entry: a.entry, type: 'LMT' }
    case 'custom': return { ...t, customPrice: a.text, entry: 'CUSTOM', type: 'LMT' }
    default: return null
  }
}
/** The actions that set how much to buy and what to do after: order type, size, target. */
function size(t: Ticket, a: TicketAction): Ticket {
  switch (a.kind) {
    case 'type': return { ...t, type: a.type }
    case 'qtyMode': return { ...t, qtyMode: a.mode }
    case 'qty': return { ...t, qty: a.text, qtyMode: 'MAN' }
    case 'capital': return { ...t, capital: a.text }
    case 'target': return { ...t, targetOn: a.on }
    case 'targetPct': return { ...t, targetPct: a.text, targetBy: 'pct' }
    case 'targetUsd': return { ...t, targetUsd: a.text, targetBy: 'usd' }
    case 'quick': return { ...t, quick: a.on }
    case 'reset': return initialTicket(a.defaults)
    default: return t
  }
}
export const ticketReducer = (t: Ticket, a: TicketAction): Ticket => choose(t, a) ?? size(t, a)
