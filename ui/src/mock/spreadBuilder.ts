// Building the legs of a spread from what the owner chose: the structure, the right, the short-strike delta and the width
// (REQ-UI-028). The strikes come from the live chain, so every leg is a real contract with a real quote. Stand-in for the Rust
// projector; the screen only shows the legs it is given.
import { parsePx } from '@engine/contract/money'
import type { ChainRow, ChainView, OptQuote } from '@engine/contract/live'
import type { SpreadStructure } from '@engine/spreadPreflight'
import { instrument } from '@engine/fixtures/instruments'
export interface BuiltLeg { readonly contract: string; readonly side: 'BUY' | 'SELL'; readonly ratio: number; readonly delta: number; readonly bid: string; readonly ask: string; readonly right: 'C' | 'P'; readonly strike: number }
/** `shift` moves the short strikes that many rows further from the money (negative: closer), after the delta has chosen them. */
export interface BuildRequest { readonly structure: SpreadStructure; readonly right: 'C' | 'P'; readonly delta: number; readonly width: number; readonly shift: number }
type Built = { ok: true; legs: BuiltLeg[]; width: number } | { ok: false; code: string; message: string }
const side = (r: ChainRow, right: 'C' | 'P'): OptQuote => (right === 'C' ? r.call : r.put)
const strikeOf = (r: ChainRow): number => Number(r.strike)
const quoted = (o: OptQuote): boolean => parsePx(o.bid) > 0 && parsePx(o.ask) > 0
/** The strike whose delta is nearest the wanted one, among contracts with a two-sided quote, then moved `shift` rows away from the money. The lower strike wins a tie. */
function byDelta(chain: ChainView, right: 'C' | 'P', wanted: number, shift: number): ChainRow | null {
  let best = -1, bestGap = Infinity
  for (let i = 0; i < chain.rows.length; i++) {
    const row = chain.rows[i]
    const o = row ? side(row, right) : null
    if (!o || !quoted(o)) continue
    const gap = Math.abs(Math.abs(o.delta) - wanted)
    if (gap < bestGap - 1e-12) { best = i; bestGap = gap }
  }
  const moved = best < 0 ? undefined : chain.rows[best + (right === 'C' ? shift : -shift)]
  return moved && quoted(side(moved, right)) ? moved : null
}
const legOf = (row: ChainRow, right: 'C' | 'P', action: 'BUY' | 'SELL'): BuiltLeg => {
  const o = side(row, right)
  return { contract: o.contract, side: action, ratio: 1, delta: o.delta, bid: o.bid, ask: o.ask, right, strike: strikeOf(row) }
}
const missing = (strike: number): Built => ({ ok: false, code: 'STRIKE_NOT_IN_CHAIN', message: `The chain has no strike at ${String(strike)}. Choose a width the chain reaches.` })
/** The far leg of a vertical: `width` points away from the near strike, in the direction away from the money. */
function farRow(chain: ChainView, near: ChainRow, right: 'C' | 'P', width: number, away: 'up' | 'down'): ChainRow | null {
  const target = strikeOf(near) + (away === 'up' ? width : -width)
  const row = chain.rows.find((r) => strikeOf(r) === target)
  return row && quoted(side(row, right)) ? row : null
}
function vertical(chain: ChainView, q: BuildRequest, credit: boolean): Built {
  const near = byDelta(chain, q.right, q.delta, q.shift)
  if (!near) return { ok: false, code: 'NO_QUOTED_STRIKE', message: 'No strike there has a two-sided quote. Choose a closer delta or move the strikes back.' }
  const away = q.right === 'C' ? 'up' : 'down'
  const far = farRow(chain, near, q.right, q.width, away)
  if (!far) return missing(strikeOf(near) + (away === 'up' ? q.width : -q.width))
  return { ok: true, width: q.width, legs: [legOf(near, q.right, credit ? 'SELL' : 'BUY'), legOf(far, q.right, credit ? 'BUY' : 'SELL')] }
}
function condor(chain: ChainView, q: BuildRequest): Built {
  const put = vertical(chain, { ...q, right: 'P' }, true)
  const call = vertical(chain, { ...q, right: 'C' }, true)
  return put.ok && call.ok ? { ok: true, width: q.width, legs: [...put.legs, ...call.legs] } : (put.ok ? call : put)
}
function straddle(chain: ChainView): Built {
  const atm = chain.rows.find((r) => r.strike === chain.atmStrike)
  return atm && quoted(atm.call) && quoted(atm.put) ? { ok: true, width: 0, legs: [legOf(atm, 'C', 'BUY'), legOf(atm, 'P', 'BUY')] } : { ok: false, code: 'NO_QUOTED_STRIKE', message: 'The at-the-money strike has no two-sided quote' }
}
function strangle(chain: ChainView, q: BuildRequest): Built {
  const call = byDelta(chain, 'C', q.delta, q.shift), put = byDelta(chain, 'P', q.delta, q.shift)
  return call && put ? { ok: true, width: Math.abs(strikeOf(call) - strikeOf(put)), legs: [legOf(call, 'C', 'BUY'), legOf(put, 'P', 'BUY')] } : { ok: false, code: 'NO_QUOTED_STRIKE', message: 'No strike there has a two-sided quote. Choose a closer delta or move the strikes back.' }
}
/** The legs of the chosen structure, or the plain reason they cannot be built from this chain. */
export function buildLegs(chain: ChainView, q: BuildRequest): Built {
  switch (q.structure) {
    case 'CREDIT_SPREAD': return vertical(chain, q, true)
    case 'DEBIT_SPREAD': return vertical(chain, q, false)
    case 'IRON_CONDOR': return condor(chain, q)
    case 'STRADDLE': return straddle(chain)
    case 'STRANGLE': return strangle(chain, q)
  }
}
/** The widths worth offering for an instrument: whole multiples of its strike step. */
export const widthPresets = (symbol: string): number[] => {
  const step = instrument(symbol).strikeStep / 1e6
  return [1, 2, 3, 4].map((m) => m * step)
}
