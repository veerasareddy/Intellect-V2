// Live push channels (WebSocket). Reconnects with backoff and validates every message, so a
// malformed frame is dropped instead of reaching a component. Only the data layer opens sockets.
import type { z } from 'zod'

type ChannelState = 'connecting' | 'open' | 'closed'

interface ChannelHandlers<T> {
  readonly onMessage: (message: T) => void
  readonly onState?: (state: ChannelState) => void
}

const FIRST_RETRY_MS = 1000
const MAX_RETRY_MS = 10_000

const urlFor = (path: string): string => {
  const { protocol, host } = window.location
  return `${protocol === 'https:' ? 'wss:' : 'ws:'}//${host}${path}`
}

/** Opens `path` and keeps it open until the returned function is called. */
export function openChannel<T>(path: string, schema: z.ZodType<T>, handlers: ChannelHandlers<T>): () => void {
  let socket: WebSocket | null = null
  let retryTimer: ReturnType<typeof setTimeout> | undefined
  let retryMs = FIRST_RETRY_MS
  let stopped = false

  const connect = (): void => {
    handlers.onState?.('connecting')
    const ws = new WebSocket(urlFor(path))
    socket = ws
    ws.onopen = () => { retryMs = FIRST_RETRY_MS; handlers.onState?.('open') }
    ws.onmessage = (event: MessageEvent) => {
      const text = typeof event.data === 'string' ? event.data : ''
      let body: unknown
      try { body = JSON.parse(text) } catch { return }
      const parsed = schema.safeParse(body)
      if (parsed.success) handlers.onMessage(parsed.data)
    }
    ws.onclose = () => {
      handlers.onState?.('closed')
      if (stopped) return
      retryTimer = setTimeout(connect, retryMs)
      retryMs = Math.min(retryMs * 2, MAX_RETRY_MS)
    }
  }

  connect()
  return () => {
    stopped = true
    clearTimeout(retryTimer)
    socket?.close()
  }
}
