/**
 * Centralized WebSocket manager.
 * - One socket per path, shared by every channel that subscribes to it
 * - Reconnect with exponential backoff
 * - Connection state tracking
 * - Dispatches parsed messages to callbacks
 * - Cleans up all connections on page unload
 * - Reconnects all dead channels on tab visibility restore
 * - Detects zombie connections via last-message staleness check
 */

import type { ConnectionState } from '../types/ws'
import { wsUrl } from '../config'

export interface ChannelConfig {
  /** WebSocket path, e.g. '/ws/flow/SPX' */
  path: string
  /** Called on every parsed message */
  onMessage: (data: unknown) => void
  /** Called on connection state change */
  onStateChange?: (state: ConnectionState) => void
}

interface Channel {
  config: ChannelConfig
  state: ConnectionState
  disposed: boolean
}

/**
 * One physical WebSocket per path, shared by every channel subscribed to it.
 *
 * WHY (2026-10-26): pages opened duplicate sockets to the same stream —
 * Manual Orders and Positions each had two /ws/orders sockets (their panel
 * plus the app-wide trade-sound channel), and every socket is a full payload
 * build and push on the server. Channels are a subscription API; the socket
 * is shared, fanned out, and closed when its last subscriber leaves.
 */
interface Socket {
  path: string
  ws: WebSocket | null
  state: ConnectionState
  retries: number
  timer: ReturnType<typeof setTimeout> | null
  /** Timestamp of last received message (used for zombie detection) */
  lastMessageAt: number
  subscribers: Set<Channel>
}

const BASE_DELAY = 500
const MAX_DELAY = 30000
const MAX_RETRIES = Infinity

/** If no message received in 10s, consider the connection zombie/dead (REQ-L4) */
const ZOMBIE_THRESHOLD_MS = 10_000

/**
 * How often to actively verify every channel is still delivering.
 *
 * WHY A CONTINUOUS WATCHDOG IS REQUIRED
 * -------------------------------------
 * All the zombie-detection machinery below (lastMessageAt, ZOMBIE_THRESHOLD_MS,
 * reconnectStaleChannels) already existed, but the ONLY trigger was
 * `visibilitychange`. That covers "tab was backgrounded and came back" and
 * nothing else.
 *
 * A WebSocket can stop delivering with NO `onclose` and NO `onerror`:
 *   - the machine sleeps and resumes (macOS lid close overnight)
 *   - Wi-Fi drops, changes network, or the router re-NATs
 *   - an intermediary silently drops the connection
 *   - the server stalls while the TCP session stays open
 * In every one of those cases `readyState` remains OPEN, so the client believes
 * it is connected forever.
 *
 * Observed 2026-08-20: the Health page sat on a frame generated 34,700s (~9.6h)
 * earlier — ES 7,738.00 and SPY/QQQ/IWM 0.00 — while the SAME backend served
 * ES 7,697.00 live to REST and the Manual Orders page rendered live prices. The
 * tab had been left VISIBLE overnight, so `visibilitychange` never fired and
 * nothing ever re-checked the socket.
 *
 * 4s gives detection within ~14s worst case (4s tick + 10s zombie threshold)
 * against a server that pushes at least every 500ms.
 */
const WATCHDOG_INTERVAL_MS = 4_000

function backoff(retries: number): number {
  return Math.min(BASE_DELAY * Math.pow(2, retries), MAX_DELAY)
}

class WsManager {
  private channels = new Map<string, Channel>()
  private sockets = new Map<string, Socket>()
  private _frozen = false
  private _watchdog: ReturnType<typeof setInterval> | null = null

  constructor() {
    // When the tab becomes visible again, immediately check and reconnect
    // any dead or zombie channels. Browser background throttling can prevent
    // normal reconnect timers from firing for minutes.
    if (typeof document !== 'undefined') {
      document.addEventListener('visibilitychange', () => {
        if (document.visibilityState === 'visible' && !this._frozen) {
          this.reconnectStaleChannels()
        }
      })
    }

    if (typeof window !== 'undefined' && typeof window.addEventListener === 'function') {
      // Network restored — reconnect immediately rather than waiting out backoff.
      window.addEventListener('online', () => {
        if (!this._frozen) this.reconnectStaleChannels()
      })
      // Fires on resume from sleep and on back/forward-cache restore, where the
      // socket is typically dead but no close event was ever delivered.
      window.addEventListener('pageshow', () => {
        if (!this._frozen) this.reconnectStaleChannels()
      })
    }

    this.startWatchdog()
  }

  /**
   * Continuously verify delivery. This is what makes the feed survive an
   * overnight idle: it does not depend on any user or browser event.
   */
  private startWatchdog() {
    if (this._watchdog !== null || typeof setInterval === 'undefined') return
    this._watchdog = setInterval(() => {
      if (this._frozen) return
      this.reconnectStaleChannels()
    }, WATCHDOG_INTERVAL_MS)
  }

  private stopWatchdog() {
    if (this._watchdog !== null) {
      clearInterval(this._watchdog)
      this._watchdog = null
    }
  }

  /** Freeze prevents new connections and reconnects (used on page unload). */
  freeze() {
    this._frozen = true
    this.stopWatchdog()
    this.closeAll()
  }

  /** Open a named channel. Returns a dispose function. */
  open(name: string, config: ChannelConfig): () => void {
    if (this._frozen) return () => {}
    this.close(name)
    const ch: Channel = { config, state: 'connecting', disposed: false }
    this.channels.set(name, ch)

    let sock = this.sockets.get(config.path)
    if (!sock) {
      sock = {
        path: config.path, ws: null, state: 'connecting', retries: 0,
        timer: null, lastMessageAt: Date.now(), subscribers: new Set(),
      }
      this.sockets.set(config.path, sock)
      sock.subscribers.add(ch)
      this.connect(sock)
    } else {
      sock.subscribers.add(ch)
      // Join the shared socket in its current state.
      ch.state = sock.state
      config.onStateChange?.(sock.state)
    }
    return () => {
      // Dispose only THIS subscription (a later open() of the same name
      // replaces it; an old dispose must not close the new one).
      if (this.channels.get(name) === ch) this.close(name)
    }
  }

  close(name: string) {
    const ch = this.channels.get(name)
    if (!ch) return
    ch.disposed = true
    this.channels.delete(name)
    const sock = this.sockets.get(ch.config.path)
    if (!sock) return
    sock.subscribers.delete(ch)
    if (sock.subscribers.size === 0) this.destroySocket(sock)
  }

  closeAll() {
    for (const name of Array.from(this.channels.keys())) {
      this.close(name)
    }
  }

  getState(name: string): ConnectionState {
    return this.channels.get(name)?.state ?? 'disconnected'
  }

  private destroySocket(sock: Socket) {
    if (sock.timer) clearTimeout(sock.timer)
    sock.timer = null
    this.detach(sock)
    this.sockets.delete(sock.path)
  }

  private detach(sock: Socket) {
    if (sock.ws) {
      sock.ws.onopen = null
      sock.ws.onmessage = null
      sock.ws.onerror = null
      sock.ws.onclose = null
      sock.ws.close()
      sock.ws = null
    }
  }

  private alive(sock: Socket): boolean {
    return !this._frozen && this.sockets.get(sock.path) === sock && sock.subscribers.size > 0
  }

  /**
   * Check all sockets for dead/zombie connections and force-reconnect them.
   * Driven by the watchdog, tab visibility, network and pageshow events.
   */
  private reconnectStaleChannels() {
    const now = Date.now()
    for (const sock of Array.from(this.sockets.values())) {
      if (!this.alive(sock)) continue

      const silentFor = now - sock.lastMessageAt
      const isDisconnected = sock.state === 'disconnected' || sock.state === 'error'
      const isZombie = sock.state === 'connected' && silentFor > ZOMBIE_THRESHOLD_MS
      // A handshake that never completes reports neither error nor close, so a
      // socket can sit in 'connecting' forever. Treat a stalled connect as dead.
      const isStalledConnect =
        sock.state === 'connecting' && silentFor > ZOMBIE_THRESHOLD_MS * 2

      if (isDisconnected || isZombie || isStalledConnect) {
        // Kill the existing socket if it looks alive but isn't delivering.
        if (isZombie || isStalledConnect) this.detach(sock)
        // Cancel any pending reconnect timer — we're reconnecting now
        if (sock.timer) {
          clearTimeout(sock.timer)
          sock.timer = null
        }
        // Reset retries so we reconnect immediately (no long backoff)
        sock.retries = 0
        this.connect(sock)
      }
    }
  }

  private setState(sock: Socket, state: ConnectionState) {
    sock.state = state
    for (const ch of Array.from(sock.subscribers)) {
      if (ch.disposed) continue
      ch.state = state
      ch.config.onStateChange?.(state)
    }
  }

  private connect(sock: Socket) {
    if (!this.alive(sock)) return
    this.setState(sock, 'connecting')
    sock.lastMessageAt = Date.now()

    const ws = new WebSocket(wsUrl(sock.path))
    sock.ws = ws

    ws.onopen = () => {
      if (!this.alive(sock)) { ws.close(); return }
      sock.retries = 0
      sock.lastMessageAt = Date.now()
      this.setState(sock, 'connected')
    }

    ws.onmessage = (ev) => {
      if (!this.alive(sock)) return
      sock.lastMessageAt = Date.now()
      let parsed: unknown
      try {
        parsed = JSON.parse(ev.data)
      } catch { return /* ignore malformed */ }
      for (const ch of Array.from(sock.subscribers)) {
        if (ch.disposed) continue
        // One subscriber's error must not starve the others.
        try { ch.config.onMessage(parsed) } catch (e) { console.error('[wsManager] subscriber error', sock.path, e) }
      }
    }

    ws.onerror = () => {
      if (!this.alive(sock)) return
      this.setState(sock, 'error')
    }

    ws.onclose = () => {
      if (!this.alive(sock)) return
      this.setState(sock, 'disconnected')
      this.scheduleReconnect(sock)
    }
  }

  private scheduleReconnect(sock: Socket) {
    if (!this.alive(sock) || sock.retries >= MAX_RETRIES) return
    const delay = backoff(sock.retries)
    sock.retries++
    sock.timer = setTimeout(() => this.connect(sock), delay)
  }
}

/** Singleton */
export const wsManager = new WsManager()
