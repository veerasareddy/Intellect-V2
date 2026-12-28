// UI WebSocket streams of the mock. No page opens one any more, so every path is reported as missing and kept alive.
import * as A from './adapter'
type Send = (data: unknown) => void
const every = (ms: number, send: Send, make: () => unknown) => { send(make()); const t = setInterval(() => send(make()), ms); return () => clearInterval(t) }
export function openStream(path: string, send: Send, missing: (path: string) => void): () => void {
  missing(path)
  return every(5000, send, () => ({ type: 'ping', ts: A.iso() }))
}
