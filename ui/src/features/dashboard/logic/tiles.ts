import type { HealthSnapshot } from '@/data/health'
import type { Positions } from '@/data/positions'
import type { FeedStatus } from './feedStatus'
import type { ReadyItem } from './readiness'
export type TileTone = 'ok' | 'warn' | 'bad' | 'muted'
/** One health tile: a name, one value, a note under it, and where a press goes (a page, with an address section when it is a Config section), or nowhere. */
export interface Tile { readonly key: string; readonly label: string; readonly value: string; readonly note: string; readonly tone: TileTone; readonly to: { readonly page: string; readonly section?: string } | null }
type System = HealthSnapshot['data']['system']
const BROKERS: readonly (readonly [keyof System, string])[] = [['broker_connected', 'IBKR'], ['tastytrade_connected', 'Tastytrade'], ['tradier_connected', 'Tradier'], ['schwab_connected', 'Schwab']]
/** The brokers that are connected, by name. The data feed is named apart: a data feed is not a broker. */
export const connectedBrokers = (system: System): string[] => BROKERS.filter(([k]) => system[k] === true).map(([, name]) => name)
const TONE: Readonly<Record<ReadyItem['tone'], TileTone>> = { ready: 'ok', loading: 'warn', failed: 'bad', error: 'bad', closed: 'muted' }
function engine(system: System, feed: FeedStatus): Tile {
  const running = system.running && !system.shutdown
  return { key: 'engine', label: 'Engine', value: running ? 'Running' : 'Stopped', note: feed.ageSec === null ? 'last word: age not known' : `last word ${String(Math.round(feed.ageSec))}s ago`, tone: running ? 'ok' : 'bad', to: null }
}
function market(feed: FeedStatus): Tile {
  const word = feed.tone === 'live' ? 'Live' : feed.tone === 'stale' ? 'Stale' : 'Offline'
  return { key: 'market', label: 'Market data', value: word, note: feed.ageSec === null ? 'age not known' : `updated ${String(Math.round(feed.ageSec))}s ago`, tone: feed.tone === 'live' ? 'ok' : feed.tone === 'stale' ? 'warn' : 'bad', to: null }
}
function brokers(system: System): Tile {
  const on = connectedBrokers(system)
  return { key: 'brokers', label: 'Brokers', value: on.length === 0 ? 'None connected' : `${String(on.length)} connected`, note: `${on.length === 0 ? 'orders cannot be sent' : on.join(', ')}${system.dxfeed_connected === true ? ' · data: DXFeed' : ''}`, tone: on.length === 0 ? 'bad' : 'ok', to: { page: 'config', section: 'connections' } }
}
/** The readiness line of the history tile: how many strikes are ready, and how many were left out (listed late or unavailable), without the long sentence the feeds strip keeps for its tooltip. */
function historyNote(item: ReadyItem): string {
  const first = item.title?.split(';')[0] ?? item.label
  const left = /; (\d+) listed late or unavailable/.exec(item.title ?? '')?.[1]
  return left === undefined ? first : `${first} · ${left} left out`
}
function history(items: readonly ReadyItem[]): Tile {
  const bars = items.find((i) => i.label.endsWith(' Bars'))
  const to = { page: 'options-intelligence' }
  if (bars === undefined) return { key: 'history', label: 'Option history', value: 'Not read yet', note: 'readiness not heard yet', tone: 'muted', to }
  return { key: 'history', label: 'Option history', value: bars.text, note: historyNote(bars), tone: TONE[bars.tone], to }
}
function protection(positions: Positions | null): Tile {
  const s = positions?.summary
  if (s === undefined) return { key: 'protection', label: 'Protection', value: '—', note: 'not heard yet', tone: 'muted', to: { page: 'positions' } }
  if (s.positions === 0) return { key: 'protection', label: 'Protection', value: 'Nothing open', note: 'no position needs it', tone: 'muted', to: { page: 'positions' } }
  const all = s.covered === s.positions
  return { key: 'protection', label: 'Protection', value: `${String(s.covered)} of ${String(s.positions)}`, note: all ? 'every open position is protected' : 'a position has no protective order', tone: all ? 'ok' : 'bad', to: { page: 'positions' } }
}
/** The five health tiles in the order the verdict is built from: engine, market data, brokers, option history, protection. */
export function healthTiles(snapshot: Pick<HealthSnapshot, 'data'>, feed: FeedStatus, items: readonly ReadyItem[], positions: Positions | null): Tile[] {
  return [engine(snapshot.data.system, feed), market(feed), brokers(snapshot.data.system), history(items), protection(positions)]
}
