// V1 WebSocket streams fed from the V2 mock engine. Each stream pushes the same shape the V1
// backend pushes; streams whose V1 consumers fall back to REST get keepalives only.
import * as A from './adapter'
import { handle } from './routes'

type Send = (data: unknown) => void
const every = (ms: number, send: Send, make: () => unknown) => { send(make()); const t = setInterval(() => send(make()), ms); return () => clearInterval(t) }
const rest = (path: string, q = new URLSearchParams()) => handle('GET', path, q, undefined)?.body

/** `inbox.last` holds the newest JSON message the page sent on this socket (e.g. /ws/bars symbol). */
export function openStream(path: string, q: URLSearchParams, send: Send, missing: (path: string) => void, inbox: { last?: Record<string, unknown> } = {}): () => void {
  switch (true) {
    case path === '/ws/prices': return every(1000, send, () => ({ type: 'prices', data: A.prices() }))
    case path === '/ws/positions': return every(1000, send, () => ({ safety_status: A.safety() }))
    case path === '/ws/orders': return every(1000, send, () => A.ordersStatus())
    case path === '/ws/v2/manual/delta-ladder': return every(1000, send, () => ({ type: 'full', ...A.deltaLadder((q.get('symbol') ?? A.engine.focus).toUpperCase()) }))
    case path === '/ws/health/full': return every(2000, send, () => rest('/api/health/full'))
    case path === '/ws/wealth': return every(3000, send, () => {
      const models = Object.fromEntries(Object.keys(A.engine.wealth.ladders).map((m) => [m, A.wealthFull(m).data.wealth]))
      return { type: 'wealth', timestamp: A.iso(), seq: A.engine.journal.records.length, models }
    })
    case path === '/ws/spreads': return every(2000, send, () => ({ type: 'snapshot', ts: A.iso(), payload: { working_orders: A.spreadWorking().orders, open_positions: A.spreadPositions().positions, history: A.spreadHistory().trades } }))
    case path === '/ws/trade-center': return every(3000, send, () => ({ type: 'trade_center_batch', events: [] }))
    case path.startsWith('/ws/flow/'): return every(3000, send, () => rest(path.replace('/ws/', '/api/')))
    case path === '/ws/bars': return every(1000, send, () => A.barsMessage(String(inbox.last?.symbol ?? q.get('symbol') ?? A.engine.focus).toUpperCase()))
    case path === '/ws/live' || path === '/ws/system/events' || path === '/ws/v2/manual/contract-quote':
      return every(3000, send, () => ({ type: 'ping', ts: A.iso() }))
    default:
      missing(path)
      return every(5000, send, () => ({ type: 'ping', ts: A.iso() }))
  }
}
