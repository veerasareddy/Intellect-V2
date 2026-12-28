// UI contract for REST commands and the /v1/live WebSocket (19-api).
// Phase 2 replaces this file with ts-rs generated types (ADR-0005). Money and prices are
// decimal strings; quantities integers; times epoch ms (UI) — the engine sends ts_ns.
import type { ContractId } from './contractId'
import type { VenueId } from './instrument'

export type Book = 'LIVE' | 'PAPER' | 'DRY'
export type Environment = 'paper' | 'live'
export type Dec = string // decimal string
export type Policy = 'SYSTEM_MANAGED' | 'USER_MANAGED' | 'PROTECTION_ONLY' | 'UNRESOLVED'
export type Origin = 'STRATEGY' | 'MANUAL' | 'EXTERNAL'
export type ShieldName = 'RAPID' | 'DAY'
export type FeedQuality = 'WARMING' | 'LIVE' | 'STALE' | 'DOWN' | 'RECOVERING'
export type OrderState = 'CREATED' | 'SUBMITTING' | 'ACKED' | 'PARTIAL' | 'FILLED' | 'CANCEL_PENDING'
  | 'CANCELLED' | 'REPLACE_PENDING' | 'REJECTED' | 'UNKNOWN' | 'EXPIRED' | 'ABANDONED_UNKNOWN'
export type OrderRole = 'ENTRY' | 'PROTECT' | 'EXIT' | 'LEG'
export type TradeState = 'PLANNED' | 'ENTRY_WORKING' | 'OPEN' | 'EXITING' | 'FLAT_PENDING_FINAL' | 'CLOSED_FINAL' | 'ABANDONED'
export type ProtectionState = 'NONE' | 'OBLIGATED' | 'PLACING' | 'COVERED' | 'GAP' | 'OVER' | 'EXIT_MODE'
export type VenueState = 'DISCONNECTED' | 'CONNECTING' | 'AUTHENTICATED' | 'SYNCING' | 'PROTECTION_SWEEP' | 'READY' | 'DEGRADED' | 'DOWN' | 'NOT_LINKED'
export type PlatformMode = 'BOOTING' | 'REPLAYING' | 'RECONCILING' | 'READY' | 'EXIT_ONLY' | 'HALTED' | 'SHUTTING_DOWN'
export type ReceiptStatus = 'PROVISIONAL' | 'FINAL' | 'REVISED'
export type VogOutcome = 'GO' | 'NO_GO' | 'INSUFFICIENT_DATA' | 'BYPASSED'
export type Structure = 'SINGLE' | 'CREDIT_SPREAD' | 'DEBIT_SPREAD' | 'IRON_CONDOR' | 'STRADDLE' | 'STRANGLE'

// ── envelope ────────────────────────────────────────────────────────────────
export interface Envelope<T = unknown> {
  v: 1
  topic: string
  kind: 'snapshot' | 'delta' | 'heartbeat'
  seq: number
  ts_ns: number
  data: T
}
export interface ListDelta<T> { upsert?: T[]; remove?: string[] }

export interface Refusal { reason_code: string; message: string; evidence: Record<string, unknown> }
export type CommandResult =
  | { ok: true; command_id: string; data?: Record<string, unknown> }
  | ({ ok: false; status: number } & Refusal)

// ── topics ──────────────────────────────────────────────────────────────────
export interface ModeView {
  environment: Environment
  dryRun: Record<Environment, boolean>
  killSwitch: boolean
  platform: PlatformMode
  autoDryRunAfterLive: boolean
  source: 'fixture' | 'mock' | 'live'
}

export interface QuoteView { symbol: string; px: Dec; chg: Dec; chgPct: number; ageMs: number; quality: FeedQuality; implied: boolean; spark: number[] }

export interface OptQuote {
  contract: ContractId; bid: Dec; ask: Dec; mid: Dec; delta: number; iv: number; gamma: number; theta: number
  ageMs: number; moxy: 'bull' | 'bear' | 'warming'; width: 'T' | 'M' | 'W'; bars: number
}
export interface ChainRow { strike: Dec; call: OptQuote; put: OptQuote }
export interface ChainView {
  symbol: string; expiry: string; spot: Dec; atmStrike: Dec; health: 'LIVE' | 'DELAYED' | 'STALE' | 'FROZEN'
  maxGreeksAgeMs: number; rows: ChainRow[]; atmIv: { call: number; put: number }
}

export interface BarView { t: number; o: number; h: number; l: number; c: number; origin: 'live' | 'vendor_hist' | 'snapshot' }
export interface BarsView { key: string; tf: string; bars: BarView[] }

export interface OrderView {
  orderId: string; tradeId: string; tradeRef: string; venue: VenueId; account: string; book: Book
  contract: ContractId | null; label: string; legs: { contract: ContractId; side: 'BUY' | 'SELL'; ratio: number }[] | null
  side: 'BUY' | 'SELL'; type: 'LMT' | 'MKT'; role: OrderRole; qty: number; filledQty: number
  limitPx: Dec | null; avgPx: Dec | null; entryPx: Dec | null; bid: Dec | null; ask: Dec | null
  state: OrderState; createdTs: number; reason: string | null
}

export interface ShieldView {
  name: ShieldName; state: string; nextRule: string; etaS: number | null; profitLocked: boolean
  hardStopPx: Dec; ladderRung: string | null
}

export interface PositionView {
  exposureKey: string; tradeId: string; tradeRef: string; venue: VenueId; account: string; book: Book
  contract: ContractId; label: string; qty: number; avgCost: Dec; bid: Dec; ask: Dec; mark: Dec
  pnl: Dec; pnlPct: number; policy: Policy; origin: Origin; strategy: string
  protection: { state: ProtectionState; required: number; working: number; targetPx: Dec | null }
  shield: ShieldView | null; entryWorking: boolean; reconciling: boolean; openedTs: number; quoteAgeMs: number
  structure: Structure; spreadId: string | null
}

export interface SpreadView {
  tradeId: string; tradeRef: string; venue: VenueId; structure: Structure; qty: number; label: string
  legs: { contract: ContractId; side: 'BUY' | 'SELL'; qty: number; fillPx: Dec; bid: Dec; ask: Dec; pnl: Dec }[]
  netEntry: Dec; netNow: Dec; credit: boolean; pnl: Dec; pctOfMax: number; maxLoss: Dec; width: Dec
  state: TradeState; exits: { takeProfitPct: number; stopLossPct: number; eod: string; takeProfitNet: Dec; stopLossNet: Dec }; book: Book
  wealthPlan: string; working: { orderId: string; side: 'BUY' | 'SELL'; net: Dec; state: OrderState; role: OrderRole; marketNet: Dec; naturalNet: Dec; tick: Dec; ageMs: number } | null; openedTs: number
}

export interface LotView { lotId: string; contract: ContractId; qty: number; costPx: Dec; exitVwap: Dec | null; realized: Dec; holdS: number | null }
export interface ReceiptView {
  receiptId: string; revision: number; status: ReceiptStatus; tradeId: string; tradeRef: string; seq: number
  contract: string; strategy: string; direction: 'CALL' | 'PUT' | 'SPREAD'; venue: VenueId; account: string; book: Book
  qty: number; entryVwap: Dec; exitVwap: Dec; gross: Dec; fees: Dec; net: Dec; returnPct: number
  firstEntryTs: number; lastExitTs: number; holdS: number; lots: LotView[]; diff: Record<string, [string, string]> | null
  exitReason: string; wealthPlan: string; configVersion: number
  vixAtEntry: number | null; entryLimit: Dec | null
}

/** One setting the entry decision used: what the configuration said, and what the engine observed (REQ-CFG-009). */
export interface ReceiptRow { setting: string; configured: string; observed: string; within: boolean | null }
/** The ConfigReceipt of a trade and every change made to it after entry (REQ-UI-052). */
export interface ConfigReceiptView {
  tradeRef: string; configVersion: number; decisionId: string | null; origin: Origin
  rows: ReceiptRow[]; adjustments: { ts: number; text: string }[]
}
export interface TimelineEvent { seq: number; ts: number; type: string; text: string; data: Record<string, unknown> }

export interface GateResult { gate: string; result: 'PASS' | 'FAIL' | 'SKIP'; values: Record<string, unknown> }
/** What the market looked like when the decision was made. Journaled with the decision and never recomputed (REQ-CFG-009). */
export interface EntrySnapshot {
  spot: { symbol: string; px: number; atm: number } | null
  vix: number | null
  option: { strike: number; right: 'C' | 'P'; bid: number; ask: number; mid: number; delta: number; gamma: number; theta: number; iv: number } | null
  intel: { atmIv: number; ivRank: number; expectedMove: number; pcr: number; netGex: number; maxPain: number } | null
}
export interface DecisionView {
  decisionId: string; ts: number; source: string; lane: string; contract: ContractId | null; direction: 'CALL' | 'PUT'
  outcome: 'APPROVED' | 'SUPPRESSED'; reasonCode: string | null; vog: VogOutcome | null; vogReasons: string[]
  indicators: Record<string, number | string | boolean | null>; gates: GateResult[]; book: Book; tradeId: string | null
  traceUs: Record<string, number>
  snapshot: EntrySnapshot | null
  /** Every VOG condition with its own result, so the verdict can be read condition by condition. */
  vogChecks: { id: string; label: string; status: 'PASS' | 'FAIL' | 'SKIP'; detail: string }[]
}

export interface ScannerView {
  id: string; kind: 'OSS' | 'UNDERLYING'; enabled: boolean; instrument: string; direction: string; trigger: string
  timeframe: string; band: string; cooldownRemainingS: number; lastSignal: string | null; signalsToday: number
}

export interface WealthLadderRow { week: number; start: number; tradeStart: number; t1: number; t2: number; t3: number; heldPct: string; heldAmt: number; profit: number; endWeek: number; withdraw: number; roll: number; cumWithdraw: number; total: number; phase: string; notes: string }
export interface WealthPosting { postingId: string; ts: number; kind: string; amount: Dec; ref: string | null; note: string; /** The ladder stage the plan was on when this was posted. */ week: number; structure?: 'SINGLE' | 'SPREAD' | undefined; lane?: string | undefined }
export interface WealthPlanView {
  plan: string; seed: number; week: number; level: 'trade_start' | 'T1' | 'T2' | 'T3'; grade: string
  book: Dec; sizing: Dec; credit: Dec; ladder: WealthLadderRow[]; journal: WealthPosting[]; active: boolean
}

export interface VenueAccount { account: string; netLiq: Dec; buyingPower: Dec; todayPnl: Dec; positions: number; cash: Dec; dayTrades: number; allTime: Dec }
export interface VenueView {
  venue: VenueId; state: VenueState; roles: ('DATA' | 'EXEC' | 'SIM')[]; accounts: VenueAccount[]
  lastHeartbeatMs: number; combo: boolean; latency: { ackP50: number; ackP99: number; fillP50: number; class: 'A' | 'B' | 'C' }
}

export interface InvariantView { name: string; value: string; target: string; tier: 'HALT' | 'SCOPE' | 'REPORT' | 'HEAL'; status: 'ok' | 'warn' | 'critical' }
export interface LatencyStage { stage: string; p50: number; p99: number; p999: number; unit: 'µs' | 'ms' }
export interface HealthView {
  uptimeS: number; journalSeq: number; fsyncLagMs: number; version: string
  feeds: { symbol: string; quality: FeedQuality; ageMs: number; px: Dec; spark: number[] }[]
  invariants: InvariantView[]; latency: LatencyStage[]; mockNote: string
  chain: { subscribed: number; vogReady: number; moxyWarm: number; fullHistory: number; total: number }
  alerts: { lane: string; backlog: number; sent: number; failed: number; suppressed: number }[]
  storage: { diskFreeGb: number; journalMb: number; stateDbMb: number; lastBackup: string }
  doctor: { check: string; result: 'PASS' | 'WARN' | 'FAIL'; detail: string }[]
  engineLatencyUs: { p50: number; p99: number; samples: number }
}

export interface AlertView { alertId: string; ts: number; key: string; severity: 'INFO' | 'WARNING' | 'CRITICAL'; lane: string; text: string; acked: boolean; dry: boolean; deliveries: { channel: string; status: string; attempts: number }[] }

export interface OptionsIntelView {
  symbol: string; atmIv: number; ivRank: number; hv20: number; expectedMove: number; emLow: number; emHigh: number
  pcr: number; pcrSignal: string; netGex: number; gexWallCall: number; gexWallPut: number; gexProfile: { strike: number; gex: number }[]
  resistance: number[]; support: number[]; maxPain: number; master: string; dataPct: number
  moxyAgg: { call: { mom: number[]; signal: number[]; state: string }; put: { mom: number[]; signal: number[]; state: string } }
  readiness: { vogReady: number; moxyWarm: number; fullHistory: number; total: number; minBars: number }
}

export interface ConfigSectionView {
  section: string; sectionKey: string; effectiveVersion: number; draftVersion: number | null
  values: Record<string, string | number | boolean>; draft: Record<string, string | number | boolean> | null
  errors: Record<string, string>; versions: { version: number; ts: number; changes: number; note: string }[]
}

export interface Snapshots {
  mode: ModeView
  quotes: QuoteView[]
  [topic: string]: unknown
}
