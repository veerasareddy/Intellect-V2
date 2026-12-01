// Bar construction (REQ-MD-005, REQ-MD-006): each timeframe is built from marks directly,
// never by combining shorter bars. Merge keeps the highest-ranked origin per bar time.
import { ORIGIN_RANK, type Bar, type BarOrigin } from './indicators'
import { hash32 } from './rng'

export const TIMEFRAMES = { '2m': 120, '5m': 300, '15m': 900 } as const
export type Tf = keyof typeof TIMEFRAMES

/** The simulated feed has no real volume, so it makes up a steady, repeatable one: a rate per second that changes each minute. Real volume replaces it when a real feed is connected. */
export const simVolumePerSecond = (tMs: number): number => 4 + (hash32(`v:${String(Math.floor(tMs / 60_000))}`) % 9)
export class BarBuilder {
  private lastMark = Number.NaN
  readonly bars: Bar[] = []
  private cur: Bar | null = null
  constructor(readonly secs: number, private readonly max = 2500) {}

  /** Feed one mark at time t (ms). Returns the completed bar when this mark closed one. */
  mark(px: number, tMs: number, origin: BarOrigin = 'live'): Bar | null {
    const bucket = Math.floor(tMs / 1000 / this.secs) * this.secs * 1000
    const traded = Number.isNaN(this.lastMark) ? 0 : simVolumePerSecond(tMs) * (Math.min(5000, Math.max(0, tMs - this.lastMark)) / 1000)
    this.lastMark = tMs
    if (!this.cur) { this.cur = { t: bucket, o: px, h: px, l: px, c: px, origin, v: 0 }; return null }
    if (bucket > this.cur.t) {
      const done = this.cur
      this.push(done)
      this.cur = { t: bucket, o: px, h: px, l: px, c: px, origin, v: traded }
      return done
    }
    this.cur.h = Math.max(this.cur.h, px); this.cur.l = Math.min(this.cur.l, px); this.cur.c = px
    this.cur.v = (this.cur.v ?? 0) + traded
    return null
  }

  /** Merge history; the higher origin rank wins for the same bar time (ties: incoming). */
  seed(history: Bar[]): void {
    const byT = new Map(this.bars.map((b) => [b.t, b]))
    for (const b of history) {
      const cur = byT.get(b.t)
      if (!cur || ORIGIN_RANK[b.origin] >= ORIGIN_RANK[cur.origin]) byT.set(b.t, b)
    }
    const merged = [...byT.values()].sort((a, b) => a.t - b.t).slice(-this.max)
    this.bars.length = 0
    this.bars.push(...merged)
  }

  current(): Bar | null { return this.cur }
  /** Completed bars plus the forming bar (for charts). */
  withForming(): Bar[] { return this.cur ? [...this.bars, this.cur] : this.bars }

  private push(b: Bar) {
    const lastBar = this.bars[this.bars.length - 1]
    if (lastBar && lastBar.t === b.t) this.bars[this.bars.length - 1] = b
    else this.bars.push(b)
    if (this.bars.length > this.max) this.bars.splice(0, this.bars.length - this.max)
  }
}
