// The only data-access surface for pages (REQ-MOCK-002). Implementations: fixture and mock
// (this file, backed by the MockEngine in a Web Worker) and live (Phase 2, Rust engine).
import type { CommandResult, Envelope, ListDelta } from '../contract/live'

export type LinkStatus = 'connecting' | 'live' | 'stale'
export type DataSource = 'fixture' | 'mock' | 'live'

export interface IntellectClient {
  readonly source: DataSource
  subscribe<T>(topic: string, cb: (data: T) => void): () => void
  get<T>(topic: string): T | undefined
  command(name: string, body?: Record<string, unknown>, idempotencyKey?: string): Promise<CommandResult>
  status(): LinkStatus
  onStatus(cb: (s: LinkStatus) => void): () => void
}

/** Messages between the client and an engine host (worker or inline). */
export type HostIn =
  | { op: 'init'; scenario: string; source: 'fixture' | 'mock' }
  | { op: 'subscribe'; topic: string }
  | { op: 'unsubscribe'; topic: string }
  | { op: 'resync'; topic: string }
  | { op: 'command'; id: number; name: string; body: Record<string, unknown>; key?: string }
export type HostOut =
  | { op: 'envelope'; env: Envelope }
  | { op: 'result'; id: number; result: CommandResult }
  | { op: 'ready' }

export interface EngineHost { post(m: HostIn): void; onMessage(cb: (m: HostOut) => void): void; terminate(): void }

interface TopicSlot { seq: number; data: unknown; keyed: Map<string, unknown> | null; order: string[] | null; listeners: Set<(d: unknown) => void> }

/** Applies snapshot + sequenced deltas per topic; a sequence gap triggers a resync (REQ-API-004). */
export class EnvelopeClient implements IntellectClient {
  private topics = new Map<string, TopicSlot>()
  private pending = new Map<number, (r: CommandResult) => void>()
  private n = 0
  private st: LinkStatus = 'connecting'
  private statusL = new Set<(s: LinkStatus) => void>()
  private lastMsg = Date.now()

  constructor(readonly source: DataSource, private host: EngineHost, scenario: string) {
    host.onMessage((m) => this.onHost(m))
    host.post({ op: 'init', scenario, source: source === 'live' ? 'mock' : source })
    if (typeof window !== 'undefined') window.setInterval(() => { if (this.st === 'live' && Date.now() - this.lastMsg > 5000 && source !== 'fixture') this.setStatus('stale') }, 1000)
  }

  private setStatus(s: LinkStatus) { if (s !== this.st) { this.st = s; for (const l of this.statusL) l(s) } }
  status() { return this.st }
  onStatus(cb: (s: LinkStatus) => void) { this.statusL.add(cb); return () => { this.statusL.delete(cb) } }

  private onHost(m: HostOut) {
    this.lastMsg = Date.now()
    if (m.op === 'ready') { this.setStatus('live'); for (const t of this.topics.keys()) this.host.post({ op: 'subscribe', topic: t }); return }
    if (m.op === 'result') { this.pending.get(m.id)?.(m.result); this.pending.delete(m.id); return }
    this.setStatus('live')
    const env = m.env
    const slot = this.topics.get(env.topic)
    if (!slot) return
    if (env.kind === 'snapshot') {
      slot.seq = env.seq
      if (Array.isArray(env.data)) {
        slot.keyed = new Map((env.data as Record<string, unknown>[]).map((x, i) => [keyOf(x, i), x]))
        slot.order = [...slot.keyed.keys()]
        slot.data = env.data
      } else { slot.keyed = null; slot.order = null; slot.data = env.data }
    } else if (env.kind === 'delta') {
      if (env.seq !== slot.seq + 1) { this.host.post({ op: 'resync', topic: env.topic }); return } // gap → resync
      slot.seq = env.seq
      const d = env.data as ListDelta<Record<string, unknown>> & { replace?: unknown; order?: string[] }
      if ('replace' in d) slot.data = d.replace
      else if (slot.keyed) {
        for (const x of d.upsert ?? []) slot.keyed.set(keyOf(x, 0), x)
        for (const k of d.remove ?? []) slot.keyed.delete(k)
        slot.order = d.order ?? [...slot.keyed.keys()]
        slot.data = slot.order.map((k) => slot.keyed!.get(k)).filter(Boolean)
      }
    }
    for (const l of slot.listeners) l(slot.data)
  }

  subscribe<T>(topic: string, cb: (data: T) => void) {
    let slot = this.topics.get(topic)
    if (!slot) {
      slot = { seq: 0, data: undefined, keyed: null, order: null, listeners: new Set() }
      this.topics.set(topic, slot)
      this.host.post({ op: 'subscribe', topic })
    }
    const l = cb as (d: unknown) => void
    slot.listeners.add(l)
    if (slot.data !== undefined) l(slot.data)
    return () => {
      slot!.listeners.delete(l)
      if (slot!.listeners.size === 0) { this.topics.delete(topic); this.host.post({ op: 'unsubscribe', topic }) }
    }
  }

  get<T>(topic: string) { return this.topics.get(topic)?.data as T | undefined }

  command(name: string, body: Record<string, unknown> = {}, idempotencyKey?: string): Promise<CommandResult> {
    const id = ++this.n
    return new Promise((resolve) => {
      this.pending.set(id, resolve)
      this.host.post({ op: 'command', id, name, body, key: idempotencyKey ?? `${name}:${id}:${Date.now()}` })
    })
  }
}

/** Keys used by the engine for list topics (must match engine.compute). */
function keyOf(x: Record<string, unknown>, i: number): string {
  if ('exposureKey' in x && 'tradeId' in x) return `${String(x.exposureKey)}|${String(x.tradeId)}`
  if ('receiptId' in x && 'revision' in x) return `${String(x.receiptId)}:${String(x.revision)}`
  for (const k of ['orderId', 'decisionId', 'alertId', 'sectionKey', 'plan', 'tradeId', 'venue', 'symbol', 'id', 'seq']) if (k in x) return String(x[k])
  return String(i)
}
