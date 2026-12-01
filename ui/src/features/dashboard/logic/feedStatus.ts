// Is the price feed alive? This answers about the FEED, not about how old the page's own payload is.
// (V1 labelled a 4-second-old payload "Feed STALE" on a healthy feed, and the badge flapped.)
import type { HealthSnapshot } from '@/data/health'

export type FeedTone = 'live' | 'stale' | 'offline'

export interface FeedStatus {
  readonly tone: FeedTone
  readonly label: string
  readonly text: string
  readonly ageSec: number | null
}

/** The feed counts as flowing if any symbol ticked this recently. Generous on purpose: it asks
 *  "is data arriving", not "may I price an order with it" (that check is much stricter). */
const FEED_ALIVE_SEC = 30
const PAYLOAD_OFFLINE_SEC = 60

const NO_FEED: FeedStatus = { tone: 'offline', label: 'OFFLINE', text: 'No data', ageSec: null }

function fromTicks(snapshot: HealthSnapshot, ageSec: number): FeedStatus | null {
  const meta = snapshot.data.prices_meta
  if (!meta || Object.keys(meta).length === 0) return null
  const ticks = Object.entries(meta)
    .filter(([, m]) => m.source === 'tick' && m.age_sec != null)
    .map(([symbol, m]) => ({ symbol, age: m.age_sec ?? 0 }))
  const freshest = ticks.reduce<{ symbol: string; age: number } | null>((best, t) => (!best || t.age < best.age ? t : best), null)
  if (!freshest) return { tone: 'offline', label: 'NO DATA', text: 'no live ticks from any symbol', ageSec }
  const flowing = ticks.filter((t) => t.age <= FEED_ALIVE_SEC)
  if (flowing.length === 0) {
    return { tone: 'stale', label: 'STALE', text: `last tick ${String(Math.round(freshest.age))}s ago (${freshest.symbol})`, ageSec }
  }
  const age = freshest.age < 1 ? '<1' : String(Math.round(freshest.age))
  return { tone: 'live', label: '', text: `${String(flowing.length)}/${String(ticks.length)} symbols ticking · freshest ${age}s`, ageSec }
}

export function feedStatus(snapshot: HealthSnapshot | null, nowMs: number, clock: (iso: string) => string): FeedStatus {
  if (!snapshot) return NO_FEED
  const ageSec = Math.max(0, (nowMs - new Date(snapshot.timestamp).getTime()) / 1000)
  const { system } = snapshot.data
  if (!system.running || system.shutdown || ageSec > PAYLOAD_OFFLINE_SEC) {
    return { tone: 'offline', label: 'OFFLINE', text: clock(snapshot.timestamp), ageSec }
  }
  const byTick = fromTicks(snapshot, ageSec)
  if (byTick) return byTick
  // Older backends send no per-symbol provenance: fall back to the payload's age.
  if (ageSec > FEED_ALIVE_SEC) return { tone: 'stale', label: 'STALE', text: `${clock(snapshot.timestamp)} (${String(Math.round(ageSec))}s ago)`, ageSec }
  return { tone: 'live', label: '', text: `${clock(snapshot.timestamp)} · seq ${String(snapshot.seq)}`, ageSec }
}
