import type { ReadyItem } from './readiness'
export type VerdictKind = 'SAFE' | 'NOT_SAFE' | 'CLOSED'
/** One reason entries are blocked: what it is, what state it is in, and what it holds up. */
export interface Blocker { readonly label: string; readonly text: string; readonly scope: string }
/** `attention` is what needs a look without holding up entries, such as an open position with no protective order. */
export interface Verdict { readonly kind: VerdictKind; readonly headline: string; readonly lead: string; readonly blockers: readonly Blocker[]; readonly attention: readonly string[] }
export interface VerdictInput {
  readonly items: readonly ReadyItem[]
  readonly running: boolean
  readonly brokerConnected: boolean
  /** Null when the page has not heard yet: then the verdict cannot call it safe. */
  readonly killSwitch: boolean | null
  /** Open positions that have no protective order, or null before the positions are heard. */
  readonly unprotected: number | null
}
/** A feed that is not needed to enter a trade: the 0DTE flow is context, so it never decides the verdict. */
const ADVISORY = /flow/i
/** What a feed holds up: an instrument's own feed holds up that instrument's entries; the price feed holds up all of them. */
export function scopeOf(label: string): string {
  const symbol = /^([A-Z]{2,5}) /.exec(label)?.[1]
  return symbol === undefined ? 'every entry' : `entries on ${symbol}`
}
const feedBlockers = (items: readonly ReadyItem[]): Blocker[] => items.filter((i) => (i.tone === 'failed' || i.tone === 'error' || i.tone === 'loading') && !ADVISORY.test(i.label)).map((i) => ({ label: i.label, text: i.text, scope: scopeOf(i.label) }))
/** The answer to "is it safe to trade, and if not, why not": safe when nothing blocks entries, closed when the only thing is the market being shut, otherwise not safe, with each reason and what it holds up. */
export function verdictOf({ items, running, brokerConnected, killSwitch, unprotected }: VerdictInput): Verdict {
  const blockers: Blocker[] = []
  const attention = unprotected !== null && unprotected > 0 ? [`${String(unprotected)} open ${unprotected === 1 ? 'position has' : 'positions have'} no protective order`] : []
  if (!running) blockers.push({ label: 'Runtime', text: 'stopped', scope: 'everything' })
  if (!brokerConnected) blockers.push({ label: 'Broker', text: 'not connected', scope: 'every order' })
  if (killSwitch === true) blockers.push({ label: 'Kill switch', text: 'on: exits and cancels still work', scope: 'every new entry' })
  if (killSwitch === null) blockers.push({ label: 'Kill switch', text: 'state not known yet', scope: 'every new entry' })
  blockers.push(...feedBlockers(items))
  if (blockers.length > 0) return { kind: 'NOT_SAFE', headline: 'NOT SAFE TO TRADE', lead: blockers.length === 1 ? 'One thing holds up new entries:' : `${String(blockers.length)} things hold up new entries:`, blockers, attention }
  const closed = items.some((i) => i.tone === 'closed')
  if (closed) return { kind: 'CLOSED', headline: 'MARKET CLOSED', lead: 'Everything is ready. New entries wait for the open.', blockers, attention }
  return { kind: 'SAFE', headline: 'SAFE TO TRADE', lead: 'Every feed, broker and check that entries need is ready.', blockers, attention }
}
