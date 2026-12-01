// UI WebSocket streams fed from the V2 mock engine. The UI opens two (the Dashboard's health and flow); every other page reads by REST, so any other path is reported as missing and kept alive.
import * as A from './adapter'
import { handle } from './routes'

type Send = (data: unknown) => void
const every = (ms: number, send: Send, make: () => unknown) => { send(make()); const t = setInterval(() => send(make()), ms); return () => clearInterval(t) }
const rest = (path: string, q = new URLSearchParams()) => handle('GET', path, q, undefined)?.body

export function openStream(path: string, send: Send, missing: (path: string) => void): () => void {
  switch (true) {
    case path === '/ws/health/full': return every(2000, send, () => rest('/api/health/full'))
    case path.startsWith('/ws/flow/'): return every(3000, send, () => rest(path.replace('/ws/', '/api/')))
    default:
      missing(path)
      return every(5000, send, () => ({ type: 'ping', ts: A.iso() }))
  }
}
