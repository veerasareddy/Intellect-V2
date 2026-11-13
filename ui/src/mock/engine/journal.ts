// Append-only journal (REQ-A-007). In the mock it lives in memory; every authority writes
// through it, and projections and alerts read committed records only.
export interface JournalRecord {
  seq: number
  stream: string
  streamSeq: number
  type: string
  ts: number
  correlation: string | null
  payload: Record<string, unknown>
}

export class Journal {
  readonly records: JournalRecord[] = []
  private streamSeqs = new Map<string, number>()
  private listeners: ((r: JournalRecord) => void)[] = []

  append(stream: string, type: string, ts: number, payload: Record<string, unknown>, correlation: string | null = null): JournalRecord {
    const streamSeq = (this.streamSeqs.get(stream) ?? 0) + 1
    this.streamSeqs.set(stream, streamSeq)
    const r: JournalRecord = { seq: this.records.length + 1, stream, streamSeq, type, ts, correlation, payload }
    this.records.push(r)
    for (const l of this.listeners) l(r)
    return r
  }

  onCommit(l: (r: JournalRecord) => void) { this.listeners.push(l) }
  forCorrelation(id: string) { return this.records.filter((r) => r.correlation === id) }
  /** Stable digest for determinism tests (REQ-A-012). */
  digest(): string {
    let h = 2166136261
    for (const r of this.records) {
      const s = `${r.seq}|${r.stream}|${r.type}|${r.ts}|${JSON.stringify(r.payload)}`
      for (let i = 0; i < s.length; i++) { h ^= s.charCodeAt(i); h = Math.imul(h, 16777619) }
    }
    return (h >>> 0).toString(16)
  }
}
