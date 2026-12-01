// Decisions, scanners and a trade's story (19-api: /v1/scanners, /v1/decisions, trade story). One
// schema per endpoint, validated at this boundary. A missing value is "unknown" on screen.
import { z } from 'zod'
import { getJson } from './http'
const gate = z.object({ gate: z.string(), result: z.enum(['PASS', 'FAIL', 'SKIP']), values: z.record(z.string(), z.unknown()) })
const decision = z.object({
  decision_id: z.string(),
  ts: z.string(),
  source: z.string(),
  lane: z.string(),
  contract: z.string().nullable(),
  /** The full contract identity, for opening its chart; and the instrument it is an option on, read by the engine from that identity. */
  contract_id: z.string().nullable(),
  instrument: z.string().nullable(),
  direction: z.enum(['CALL', 'PUT']),
  outcome: z.enum(['APPROVED', 'SUPPRESSED']),
  reason_code: z.string().nullable(),
  reason_text: z.string().nullable(),
  vog: z.string().nullable(),
  vog_reasons: z.array(z.string()),
  indicators: z.record(z.string(), z.unknown()),
  gates: z.array(gate),
  book: z.string(),
  trade_id: z.string().nullable(),
  trace_us: z.record(z.string(), z.number()),
})
const scanner = z.object({
  id: z.string(),
  kind: z.enum(['OSS', 'UNDERLYING']),
  enabled: z.boolean(),
  instrument: z.string(),
  direction: z.string(),
  trigger: z.string(),
  timeframe: z.string(),
  band: z.string(),
  cooldown_remaining_s: z.number(),
  last_signal: z.string().nullable(),
  signals_today: z.number(),
})
const tapeRow = z.object({
  ts: z.string(), scanner: z.string(), contract: z.string(), contract_id: z.string(), instrument: z.string(), trigger: z.string(), price: z.string(),
  outcome: z.string(), reason_text: z.string().nullable(), decision_id: z.string(),
})
const receiptRow = z.object({ setting: z.string(), configured: z.string(), observed: z.string(), within: z.boolean().nullable() })
const value = z.discriminatedUnion('kind', [
  z.object({ kind: z.literal('text'), text: z.string() }),
  z.object({ kind: z.literal('money'), amount: z.number(), currency: z.string().length(3), sign: z.boolean().optional() }),
  z.object({ kind: z.literal('number'), value: z.number(), digits: z.number() }),
  z.object({ kind: z.literal('percent'), value: z.number(), digits: z.number(), sign: z.boolean().optional() }),
  z.object({ kind: z.literal('duration_us'), us: z.number() }),
  z.object({ kind: z.literal('duration_ms'), ms: z.number() }),
])
const tone = z.enum(['good', 'bad', 'gold', 'cyan', 'warn'])
const chip = z.object({ label: z.string(), value, tone: tone.optional() })
const card = z.object({
  key: z.string(), icon: z.string(), title: z.string(), ts: z.string().nullable(), tone: z.enum(['ok', 'bad', 'warn', 'info']),
  chips: z.array(chip),
  checks: z.array(z.object({ label: z.string(), ok: z.boolean().nullable(), detail: z.string() })),
  math: z.array(z.object({ label: z.string(), value, note: z.string(), tone: tone.optional() })),
  callouts: z.array(z.object({ tone: z.enum(['warn', 'bad', 'info']), text: z.string() })),
})
const header = z.object({
  trade_id: z.string(), contract: z.string().nullable(), direction: z.enum(['CALL', 'PUT']), currency: z.string().length(3), state: z.string(), result: z.string().nullable(),
  qty: z.number(), book: z.string(), net_pnl: z.number().nullable(), return_pct: z.number().nullable(), entry_price: z.number().nullable(), exit_price: z.number().nullable(),
  held_seconds: z.number().nullable(), receipt_status: z.string().nullable(),
})
const story = z.object({
  trade_id: z.string(),
  header,
  cards: z.array(card),
  waterfall: z.object({ stages: z.array(z.object({ key: z.string(), label: z.string(), ms: z.number() })), total_ms: z.number().nullable(), decision_us: z.number().nullable() }),
  market: z.array(chip),
  phases: z.array(z.object({ key: z.string(), title: z.string(), icon: z.string() })),
  steps: z.array(z.object({
    n: z.number(), ts: z.string(), phase: z.string(), title: z.string(), tone: z.enum(['ok', 'bad', 'warn', 'info']), bookkeeping: z.boolean(),
    facts: z.array(z.object({ label: z.string(), value: z.string() })),
  })),
  decision: decision.nullable(),
  receipt: z.object({
    trade_id: z.string(),
    config_version: z.number(),
    decision_id: z.string().nullable(),
    origin: z.string(),
    rows: z.array(receiptRow),
    adjustments: z.array(z.object({ ts: z.string(), text: z.string() })),
  }),
})
export type Decision = z.infer<typeof decision>
export type Gate = z.infer<typeof gate>
export type Scanner = z.infer<typeof scanner>
export type TapeRow = z.infer<typeof tapeRow>
export type TradeStory = z.infer<typeof story>
export type StoryPhase = TradeStory['phases'][number]
export type StoryStep = TradeStory['steps'][number]
export type StoryCard = TradeStory['cards'][number]
export type StoryChip = StoryCard['chips'][number]
export type StoryValue = StoryChip['value']
export type StoryHeader = TradeStory['header']
export type StoryWaterfall = TradeStory['waterfall']
export const fetchScanners = () => getJson('/api/scanners', z.object({ scanners: z.array(scanner) }))
export const fetchTape = (limit = 40) => getJson(`/api/signals/tape?limit=${String(limit)}`, z.object({ tape: z.array(tapeRow) }))
export const fetchDecisions = (limit = 100) => getJson(`/api/decisions?limit=${String(limit)}`, z.object({ decisions: z.array(decision), total: z.number() }))
export const fetchDecision = (id: string) => getJson(`/api/decisions/${encodeURIComponent(id)}`, z.object({ decision }))
export const fetchStory = (tradeId: string) => getJson(`/api/trades/${encodeURIComponent(tradeId)}/story`, story)
