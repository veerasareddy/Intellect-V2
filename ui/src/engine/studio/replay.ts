// What a Preview replays (REQ-STU-006, 19-api): the recorded bars of the last five sessions, read-only. This is the one place the Studio touches the market simulator;
// the replay itself (preview.ts) sees only this interface, so the real engine can supply recorded bars from its own store instead.
import type { Bar } from '../indicators'
import type { MarketSim } from '../market'
import { SESSION_MINUTES, SESSION_OPENS } from '../market'
import type { Skipped } from './ruleKit'

export interface Session { readonly open: number; readonly close: number }
/** One option strike's recorded chart, and what it was worth then. */
export interface StrikeChart {
  readonly contract: string
  readonly strike: number
  readonly right: 'C' | 'P'
  bars(frame: string): Bar[] | Skipped
  /** The absolute delta it had at time `t`. */
  deltaAt(t: number): number
}
export interface ReplayView {
  /** The latest moment recorded: nothing after it can be replayed. */
  readonly now: number
  readonly sessions: readonly Session[]
  /** The completed bars of an instrument or the VIX. */
  chart(on: string, frame: string): Bar[] | Skipped
  strikes(symbol: string, right: 'C' | 'P'): readonly StrikeChart[]
}
const NOT_BUILT = (frame: string): Skipped => ({ skip: `FRAME_NOT_BUILT: the simulator builds 1m to 15m bars; ${frame} bars are not built yet, so this condition cannot be judged.` })
/** The replay view over the market simulator's recorded history. */
export function replayOf(market: MarketSim): ReplayView {
  const strikesOf = (symbol: string, right: 'C' | 'P'): StrikeChart[] => [...(market.underlying(symbol)?.opts.values() ?? [])].filter((o) => o.right === right).sort((a, b) => a.strike - b.strike).map((o) => ({
    contract: o.contract, strike: o.strike, right: o.right,
    bars: (frame) => (frame === '2m' || frame === '5m' || frame === '15m' ? o.bars[frame].bars : NOT_BUILT(frame)),
    deltaAt: (t) => market.deltaAt(o, t),
  }))
  return {
    now: market.now,
    sessions: SESSION_OPENS.map((open) => ({ open, close: open + SESSION_MINUTES * 60_000 })),
    chart: (on, frame) => { const b = market.underlying(on)?.ubars[frame]; return b === undefined ? NOT_BUILT(frame) : b.bars },
    strikes: strikesOf,
  }
}
