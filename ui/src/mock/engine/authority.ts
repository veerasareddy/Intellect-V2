// Mock AccountAuthority (REQ-A-001, REQ-MOCK-006): the only mutator of financial state for
// one (venue, account, book). Same rules as the spec: double-entry FIFO ledger (09),
// protection desired-state with the single-sell invariant (13), Rapid/Day shields and the
// stop ladder (13 §4–5), broker-zero closure and revisable receipts (09 §4–5), Dry Run (16).
// The SimBroker fill model is inside so the mock is deterministic end to end.
import { contractShort, exposureKey, parseContractId, type ContractId } from '../../contract/contractId'
import type { VenueId } from '../../contract/instrument'
import type { Book, OrderRole, OrderState, Policy, Origin, ProtectionState, ReceiptStatus, ShieldName, Structure, TradeState } from '../../contract/live'
import { mul, pctOf, type Money, type Px } from '../../contract/money'
import { roundToTick, stepTicks, tickFor } from '../../contract/tick'
import { instrument } from '../fixtures/instruments'
import type { ConfigAuthority } from './config'
import type { Journal } from './journal'
import type { MarketSim } from './market'
import { Rng, hash32 } from './rng'

export const LIVE_STATES: OrderState[] = ['ACKED', 'PARTIAL', 'REPLACE_PENDING', 'CANCEL_PENDING']
const COMMISSION = 650_000 // $0.65 per contract (fee fixture, 09 §7)
const EXCHANGE_FEE = 300_000 // $0.30 per contract
const FEE_DELAY_MS = 20_000

export interface Leg { contract: ContractId; side: 'BUY' | 'SELL'; ratio: number }

export interface Order {
  id: string; tradeId: string; role: OrderRole; side: 'BUY' | 'SELL'; type: 'LMT' | 'MKT'
  contract: ContractId | null; legs: Leg[] | null; qty: number; filled: number; limit: Px | null
  state: OrderState; createdTs: number; updatedTs: number; reason: string | null; fillValue: number; venueOrderId: string
}
export interface Exec { id: string; orderId: string; tradeId: string; contract: ContractId; side: 'BUY' | 'SELL'; qty: number; px: Px; ts: number; feesReported: boolean; fees: Money }
export interface Lot { id: string; tradeId: string; contract: ContractId; qty: number; remaining: number; cost: Px; openedTs: number; closes: { qty: number; px: Px; ts: number }[] }
export interface LedgerLine { code: string; dr: Money; cr: Money }
export interface LedgerEntry { id: string; ts: number; kind: string; tradeId: string | null; lines: LedgerLine[] }
export interface Receipt {
  receiptId: string; revision: number; status: ReceiptStatus; ts: number
  gross: Money; fees: Money; net: Money; premium: Money; diff: Record<string, [string, string]> | null
}
export interface ShieldMem { timeStopDone?: number; branch?: 'GREEN' | 'RED'; profitLocked?: number; softStopDone?: number; extensionDone?: number; excMax: number; excMin: number }
export interface Ladder { rung: number; nextTs: number; orderId: string | null; reason: string; lastPx: Px | null }
export interface SpreadPlan { legs: Leg[]; width: Px; credit: boolean; netEntry: Px; tpPct: number; slPct: number; eod: string }

export interface Trade {
  id: string; ref: string; seq: number; book: Book; venue: VenueId; account: string; origin: Origin; policy: Policy
  strategy: string; decisionId: string | null; contract: ContractId | null; structure: Structure; state: TradeState
  shield: ShieldName | null; targetPct: number; trg: boolean; configVersion: number; cfg: Record<string, string | number | boolean>
  createdTs: number; openedTs: number | null; flatTs: number | null; closedTs: number | null; entryOrderId: string
  desiredPx: Px | null; desiredReason: string; protection: ProtectionState; sh: ShieldMem; ladder: Ladder | null
  exitReason: string | null; spread: SpreadPlan | null; wealthPlan: string; receipts: Receipt[]; reconciling: boolean
  /** VIX when the trade was planned (Tracking: results by VIX regime). */
  vixAtEntry?: number
  qtyOrdered: number
}

export interface EntryParams {
  contract: ContractId; qty: number; limit: Px | null; type: 'LMT' | 'MKT'; origin: Origin; strategy: string
  decisionId?: string | null; shield?: ShieldName | null; targetPct?: number | null; trg?: boolean; wealthPlan?: string
}
export interface SpreadParams { legs: Leg[]; qty: number; netLimit: Px; credit: boolean; structure: Structure; width: Px; strategy: string; origin: Origin; wealthPlan?: string }
export type Result = { ok: true; tradeId?: string; orderId?: string } | { ok: false; status: number; reason_code: string; message: string; evidence: Record<string, unknown> }

const refuse = (status: number, reason_code: string, message: string, evidence: Record<string, unknown> = {}): Result =>
  ({ ok: false, status, reason_code, message, evidence })

export interface AuthorityDeps {
  market: MarketSim; journal: Journal; config: ConfigAuthority
  entriesAllowed: () => string | null // null = allowed, else reason code
  onWealth: (plan: string, kind: string, amount: Money, tradeId: string, ts: number, note: string) => void
  nextTradeSeq: () => number
}

export class AccountAuthority {
  readonly orders = new Map<string, Order>()
  readonly trades = new Map<string, Trade>()
  readonly lots: Lot[] = []
  readonly execs = new Map<string, Exec>()
  readonly ledger: LedgerEntry[] = []
  /** Contracts where the SimBroker has no passive buyers (forces the ladder to MKT in scenarios). */
  readonly illiquid = new Set<ContractId>()
  /** SimBroker venue capabilities (mock). */
  combo = true
  state: 'READY' | 'DOWN' | 'SYNCING' = 'READY'
  private rng: Rng
  private n = 0
  readonly stream: string

  constructor(readonly venue: VenueId, readonly account: string, readonly book: Book, private readonly d: AuthorityDeps) {
    this.rng = new Rng(hash32(`${venue}:${account}:${book}`))
    this.stream = `acct:${venue}:${account}:${book}`
  }

  private id(prefix: string) { this.n++; return `${prefix}${this.venue.slice(0, 2)}${String(this.n).padStart(5, '0')}` }
  private now() { return this.d.market.now }
  private j(type: string, payload: Record<string, unknown>, tradeId: string | null) { this.d.journal.append(this.stream, type, this.now(), payload, tradeId) }
  key(contract: ContractId) { return exposureKey(this.venue, this.account, contract) }

  // ── entries ──────────────────────────────────────────────────────────────
  /** Trades that count against risk.max_open_positions. Preflight and placeEntry both read this. */
  openTradeCount(): number { return [...this.trades.values()].filter((t) => ['ENTRY_WORKING', 'OPEN', 'EXITING'].includes(t.state)).length }

  placeEntry(p: EntryParams): Result {
    const inst = instrument(parseContractId(p.contract).symbol)
    const q = this.d.market.quote(p.contract)
    if (!q) return refuse(404, 'UNKNOWN_CONTRACT', `No quote for ${p.contract}`, { contract: p.contract })
    if (this.state !== 'READY' && this.book !== 'DRY') return refuse(503, 'VENUE_NOT_READY', `${this.venue} is ${this.state}`, { venue: this.venue })
    const blocked = this.d.entriesAllowed()
    if (blocked && p.origin === 'STRATEGY') return refuse(423, blocked, 'New automated entries are blocked', {})
    if (blocked === 'KILL_SWITCH') return refuse(423, blocked, 'Kill switch engaged: entries blocked', {})
    if (!Number.isInteger(p.qty) || p.qty < 1) return refuse(400, 'INVALID_QTY', 'Quantity must be a positive integer', { qty: p.qty })
    const maxQty = this.d.config.num('risk.max_qty_per_contract')
    if (p.qty > maxQty) return refuse(422, 'RISK_MAX_QTY', `Quantity ${p.qty} exceeds ${maxQty}`, { qty: p.qty, max: maxQty })
    const open = this.openTradeCount()
    const maxPos = this.d.config.num('risk.max_open_positions')
    if (this.book !== 'DRY' && open >= maxPos) return refuse(422, 'RISK_MAX_POSITIONS', `${open} open positions, max ${maxPos}`, { open, max: maxPos })
    let limit = p.limit
    if (p.type === 'LMT') {
      if (limit === null || limit <= 0) return refuse(400, 'INVALID_PRICE', 'Limit price required', {})
      limit = roundToTick(inst, limit, 'down')
      const band = this.d.config.num('risk.fat_finger_pct')
      if (Math.abs(limit - q.mid) > q.mid * band) return refuse(422, 'RISK_FAT_FINGER', `Limit ${limit / 1e6} is more than ${band * 100}% from mid ${q.mid / 1e6}`, { limit: limit / 1e6, mid: q.mid / 1e6 })
    }
    const cfg = this.d.config.snapshot()
    const isManual = p.origin === 'MANUAL'
    const shield = isManual ? null : (p.shield ?? 'DAY')
    const t: Trade = {
      id: this.id('t'), ref: '', seq: this.d.nextTradeSeq(), book: this.book, venue: this.venue, account: this.account, origin: p.origin,
      policy: isManual ? 'USER_MANAGED' : 'SYSTEM_MANAGED', strategy: p.strategy, decisionId: p.decisionId ?? null,
      contract: p.contract, structure: 'SINGLE', state: 'PLANNED', shield, targetPct: p.targetPct ?? 0.25, trg: isManual ? Boolean(p.trg) : true,
      configVersion: this.d.config.version, cfg, createdTs: this.now(), openedTs: null, flatTs: null, closedTs: null,
      entryOrderId: '', desiredPx: null, desiredReason: 'FILL_PROTECTION', protection: 'NONE', sh: { excMax: 0, excMin: 0 },
      ladder: null, exitReason: null, spread: null, wealthPlan: p.wealthPlan ?? String(this.d.config.get('wealth.active_plan')),
      receipts: [], reconciling: false, qtyOrdered: p.qty, vixAtEntry: this.d.market.underlying('VIX')?.px,
    }
    t.ref = `T-${(hash32(t.id + this.stream) >>> 0).toString(32).toUpperCase().padStart(6, '0').slice(0, 6)}`
    this.trades.set(t.id, t)
    this.j('TradePlanned', { trade: t.id, contract: p.contract, qty: p.qty, origin: p.origin, policy: t.policy, shield, target_pct: t.targetPct, config_version: t.configVersion }, t.id)
    const o = this.newOrder(t, 'ENTRY', 'BUY', p.type, p.contract, null, p.qty, limit)
    t.entryOrderId = o.id
    this.setTrade(t, 'ENTRY_WORKING', 'entry_sent')
    if (this.book === 'DRY') this.dryRunFill(t, o)
    return { ok: true, tradeId: t.id, orderId: o.id }
  }

  placeSpread(p: SpreadParams): Result {
    if (!this.combo) return refuse(422, 'COMBO_UNSUPPORTED', `${this.venue} cannot send this structure as one native combo; Intellect does not leg in`, { venue: this.venue, structure: p.structure })
    if (this.state !== 'READY' && this.book !== 'DRY') return refuse(503, 'VENUE_NOT_READY', `${this.venue} is ${this.state}`, {})
    for (const l of p.legs) if (!this.d.market.quote(l.contract)) return refuse(404, 'UNKNOWN_CONTRACT', l.contract, {})
    const t: Trade = {
      id: this.id('t'), ref: '', seq: this.d.nextTradeSeq(), book: this.book, venue: this.venue, account: this.account, origin: p.origin,
      policy: 'SYSTEM_MANAGED', strategy: p.strategy, decisionId: null, contract: null, structure: p.structure, state: 'PLANNED',
      shield: null, targetPct: 0, trg: false, configVersion: this.d.config.version, cfg: this.d.config.snapshot(), createdTs: this.now(),
      openedTs: null, flatTs: null, closedTs: null, entryOrderId: '', desiredPx: null, desiredReason: '', protection: 'NONE',
      sh: { excMax: 0, excMin: 0 }, ladder: null, exitReason: null,
      spread: { legs: p.legs, width: p.width, credit: p.credit, netEntry: p.netLimit, tpPct: this.d.config.num('spread.take_profit_pct'), slPct: this.d.config.num('spread.stop_loss_pct'), eod: String(this.d.config.get('spread.eod_close_et')) },
      wealthPlan: p.wealthPlan ?? String(this.d.config.get('wealth.active_plan')), receipts: [], reconciling: false, qtyOrdered: p.qty,
    }
    t.ref = `T-${(hash32(t.id + this.stream) >>> 0).toString(32).toUpperCase().padStart(6, '0').slice(0, 6)}`
    this.trades.set(t.id, t)
    this.j('TradePlanned', { trade: t.id, structure: p.structure, legs: p.legs, qty: p.qty, net: p.netLimit }, t.id)
    const o = this.newOrder(t, 'LEG', p.credit ? 'SELL' : 'BUY', 'LMT', null, p.legs, p.qty, p.netLimit)
    t.entryOrderId = o.id
    this.setTrade(t, 'ENTRY_WORKING', 'combo_sent')
    if (this.book === 'DRY') this.fillCombo(t, o, true)
    return { ok: true, tradeId: t.id, orderId: o.id }
  }

  // ── owner commands ───────────────────────────────────────────────────────
  modify(orderId: string, limit: Px | null, qty: number | null): Result {
    const o = this.orders.get(orderId)
    if (!o || !LIVE_STATES.includes(o.state)) return refuse(404, 'ORDER_NOT_WORKING', 'Order is not working', { orderId })
    const t = this.trades.get(o.tradeId)!
    const inst = instrument(parseContractId(o.contract ?? o.legs![0]!.contract).symbol)
    const px = limit === null ? o.limit : roundToTick(inst, limit, o.side === 'SELL' ? 'up' : 'down')
    if (o.role === 'PROTECT') { t.desiredPx = px; t.desiredReason = 'OWNER_MODIFY'; this.j('ProtectionChanged', { trade: t.id, px, reason: 'OWNER_MODIFY' }, t.id) }
    this.amend(o, px, qty === null ? o.qty : Math.max(qty, o.filled + 1))
    return { ok: true, orderId }
  }

  cancel(orderId: string, reason = 'OWNER_CANCEL'): Result {
    const o = this.orders.get(orderId)
    if (!o || !LIVE_STATES.includes(o.state)) return refuse(404, 'ORDER_NOT_WORKING', 'Order is not working', { orderId })
    const t = this.trades.get(o.tradeId)!
    if (o.role === 'PROTECT' && t.policy !== 'USER_MANAGED') {
      // Owner cancel of protection on a system-managed trade → USER_MANAGED, so the engine does not re-place it.
      t.policy = 'USER_MANAGED'; t.trg = false
      this.j('PolicyChanged', { trade: t.id, policy: 'USER_MANAGED', reason: 'owner cancelled protection' }, t.id)
    }
    if (o.role === 'PROTECT') t.trg = false
    this.cancelOrder(o, reason)
    return { ok: true, orderId }
  }

  /** Single-leg scope only: spread combos belong to the Spread Desk (REQ-SPR-008). */
  cancelAll(): Result {
    for (const o of this.orders.values()) if (LIVE_STATES.includes(o.state) && !this.trades.get(o.tradeId)?.spread) this.cancel(o.id, 'OWNER_CANCEL_ALL')
    return { ok: true }
  }

  limitExit(contract: ContractId, px: Px): Result {
    const t = this.openTradeFor(contract)
    if (!t) return refuse(404, 'POSITION_NOT_FOUND', 'No open position for this contract', { contract })
    const inst = instrument(parseContractId(contract).symbol)
    t.desiredPx = roundToTick(inst, px, 'up'); t.desiredReason = 'OWNER_LIMIT_EXIT'; t.trg = true
    if (t.policy === 'USER_MANAGED') t.trg = true
    this.j('ProtectionChanged', { trade: t.id, px: t.desiredPx, reason: 'OWNER_LIMIT_EXIT' }, t.id)
    this.convergeProtection(t)
    return { ok: true, tradeId: t.id }
  }

  flatten(contract: ContractId, reason = 'OWNER_FLATTEN'): Result {
    const t = this.openTradeFor(contract)
    if (!t) return refuse(404, 'POSITION_NOT_FOUND', 'No open position for this contract', { contract })
    this.startLadder(t, reason, true)
    return { ok: true, tradeId: t.id }
  }

  flattenAll(): Result {
    for (const t of this.trades.values()) {
      if (!t.spread && t.contract && this.openQty(t) > 0) this.startLadder(t, 'OWNER_FLATTEN_ALL', true)
    }
    return { ok: true }
  }

  setPolicy(contract: ContractId, policy: Policy): Result {
    const t = this.openTradeFor(contract)
    if (!t) return refuse(404, 'POSITION_NOT_FOUND', 'No open position', { contract })
    t.policy = policy
    if (policy !== 'USER_MANAGED' && !t.shield) t.shield = 'DAY'
    if (policy !== 'USER_MANAGED') t.trg = true
    this.j('PolicyChanged', { trade: t.id, policy }, t.id)
    return { ok: true, tradeId: t.id }
  }

  closeSpread(tradeId: string, reason = 'OWNER_CLOSE'): Result {
    const t = this.trades.get(tradeId)
    if (!t?.spread || t.state !== 'OPEN') return refuse(404, 'SPREAD_NOT_OPEN', 'Spread is not open', { tradeId })
    const net = this.spreadNet(t)
    const sp = t.spread
    if (net < 0 || net > sp.width + 2 * tickFor(instrument(parseContractId(sp.legs[0]!.contract).symbol), net)) {
      this.j('SpreadCloseRejected', { trade: t.id, net, reason: 'INVALID_SPREAD_CLOSE_PRICE' }, t.id)
      return refuse(422, 'INVALID_SPREAD_CLOSE_PRICE', 'Close price outside 0…width', { net: net / 1e6, width: sp.width / 1e6 })
    }
    t.exitReason = reason
    this.setTrade(t, 'EXITING', reason)
    const closeLegs = sp.legs.map((l) => ({ ...l, side: (l.side === 'BUY' ? 'SELL' : 'BUY') as 'BUY' | 'SELL' }))
    const o = this.newOrder(t, 'EXIT', sp.credit ? 'BUY' : 'SELL', 'LMT', null, closeLegs, this.legQty(t), net)
    this.fillCombo(t, o, false)
    return { ok: true, tradeId: t.id }
  }

  /** Late fee correction → ledger entry, receipt REVISED, wealth correction (REQ-ACC-005). */
  correctFee(tradeId: string, delta: Money, note: string): Result {
    const t = this.trades.get(tradeId)
    if (!t || t.state !== 'CLOSED_FINAL') return refuse(409, 'TRADE_NOT_FINAL', 'Only final trades can be corrected', { tradeId })
    this.post('FEE_CORRECTION', t.id, delta >= 0 ? [{ code: 'FEES:EXCHANGE', dr: delta, cr: 0 }, { code: 'CASH', dr: 0, cr: delta }] : [{ code: 'CASH', dr: -delta, cr: 0 }, { code: 'FEES:EXCHANGE', dr: 0, cr: -delta }])
    this.issueReceipt(t, 'REVISED')
    if (this.book !== 'DRY') this.d.onWealth(t.wealthPlan, 'TRADE_PNL', -delta, t.id, this.now(), `fee correction ${note}`)
    return { ok: true, tradeId }
  }

  // ── event loop: market tick + timers (single thread, strict order) ────────
  onTick() {
    if (this.state === 'DOWN') return
    for (const o of [...this.orders.values()]) if (LIVE_STATES.includes(o.state) || o.state === 'SUBMITTING') this.simBroker(o)
    for (const t of this.trades.values()) {
      if (t.state === 'CLOSED_FINAL' || t.state === 'ABANDONED') continue
      this.entryTimeout(t)
      if (t.spread) this.spreadRules(t)
      else {
        this.shieldRules(t)
        this.ladderStep(t)
        this.convergeProtection(t)
      }
      this.closureCheck(t)
    }
    this.feeReports()
  }

  // ── SimBroker ────────────────────────────────────────────────────────────
  private simBroker(o: Order) {
    const t = this.trades.get(o.tradeId)!
    if (o.legs) { if (o.role === 'LEG') this.fillCombo(t, o, false); return }
    const q = this.d.market.quote(o.contract!)!
    const remaining = o.qty - o.filled
    if (remaining <= 0) return
    if (o.type === 'MKT') { this.fill(o, remaining, o.side === 'BUY' ? q.ask : q.bid); return }
    if (this.illiquid.has(o.contract!)) return // scenario control: only scripted fills and MKT
    const lim = o.limit!
    if (o.side === 'BUY') {
      if (q.ask <= lim) this.fill(o, this.chunk(o, remaining), Math.min(lim, q.ask))
      else if (lim >= q.bid && this.rng.next() < 0.06) this.fill(o, this.chunk(o, remaining), lim)
    } else {
      if (q.bid >= lim) this.fill(o, remaining, Math.max(lim, q.bid))
      else if (lim <= q.ask && this.rng.next() < 0.05) this.fill(o, remaining, lim)
    }
  }

  private chunk(o: Order, remaining: number) {
    if (o.role !== 'ENTRY' || remaining <= 3) return remaining
    return Math.min(remaining, Math.max(1, Math.ceil(remaining * (0.2 + this.rng.next() * 0.3))))
  }

  /** Apply one venue execution. Idempotent by ExecId (REQ-ACC-001). */
  applyExecution(e: Omit<Exec, 'feesReported' | 'fees'>): boolean {
    if (this.execs.has(e.id)) return false
    const o = this.orders.get(e.orderId)
    if (!o) return false
    const t = this.trades.get(o.tradeId)!
    const exec: Exec = { ...e, feesReported: false, fees: 0 }
    this.execs.set(e.id, exec)
    o.filled += e.qty; o.fillValue += e.qty * e.px; o.updatedTs = e.ts
    this.setOrder(o, o.filled >= o.qty ? 'FILLED' : (o.state === 'CANCEL_PENDING' ? 'CANCEL_PENDING' : 'PARTIAL'), null)
    this.j('ExecutionConfirmed', { exec: e.id, order: o.id, contract: e.contract, side: e.side, qty: e.qty, px: e.px }, t.id)
    this.postFill(t, exec)
    if (o.role === 'ENTRY' || (o.role === 'LEG' && t.state === 'ENTRY_WORKING')) {
      if (t.state === 'ENTRY_WORKING') { t.openedTs = e.ts; this.setTrade(t, 'OPEN', 'first_fill') }
      if (o.role === 'ENTRY') {
        // Protection grows with every fill (REQ-PRT-001); target recomputed from entry VWAP.
        if (t.desiredReason === 'FILL_PROTECTION') t.desiredPx = this.targetPx(t)
        if (t.protection === 'NONE' || t.protection === 'COVERED') t.protection = 'OBLIGATED'
        this.convergeProtection(t)
      }
    } else if (o.role === 'PROTECT' || o.role === 'EXIT') {
      if (t.state === 'OPEN') this.setTrade(t, 'EXITING', o.role === 'PROTECT' ? 'protective_sell_filling' : (t.exitReason ?? 'exit'))
      if (!t.exitReason) t.exitReason = o.role === 'PROTECT' ? (t.desiredReason === 'FILL_PROTECTION' ? 'TARGET' : t.desiredReason) : 'EXIT'
    }
    return true
  }

  private fill(o: Order, qty: number, px: Px) {
    this.applyExecution({ id: this.id('E'), orderId: o.id, tradeId: o.tradeId, contract: o.contract!, side: o.side, qty, px, ts: this.now() })
  }

  private fillCombo(t: Trade, o: Order, force: boolean) {
    const legs = o.legs!
    const sideMult = (l: Leg) => (l.side === 'SELL' ? 1 : -1)
    let net = 0
    const pxs = legs.map((l) => { const q = this.d.market.quote(l.contract)!; net += sideMult(l) * q.mid * l.ratio; return q.mid })
    const netAbs = Math.abs(net)
    const marketable = o.side === 'SELL' ? netAbs >= o.limit! - tickFor(instrument(parseContractId(legs[0]!.contract).symbol), netAbs) : netAbs <= o.limit! + 50_000
    if (!force && !marketable && this.rng.next() > 0.08) return
    if (t.book === 'DRY' && force) {
      // DRY: legs fill at mid so the net equals the intent limit approximately (REQ-DRY-007)
    }
    const qty = o.qty - o.filled
    legs.forEach((l, i) => this.applyExecution({ id: this.id('E'), orderId: o.id, tradeId: t.id, contract: l.contract, side: l.side, qty: qty * l.ratio, px: pxs[i]!, ts: this.now() }))
    o.filled = o.qty
    this.setOrder(o, 'FILLED', null)
    if (t.state === 'ENTRY_WORKING') { t.openedTs = this.now(); this.setTrade(t, 'OPEN', 'combo_filled') }
    if (t.book === 'DRY' && o.role === 'LEG') this.closeSpread(t.id, 'DRY_RUN_AUTO_CLOSE')
  }

  // ── ledger ───────────────────────────────────────────────────────────────
  private post(kind: string, tradeId: string | null, lines: LedgerLine[]) {
    const dr = lines.reduce((s, l) => s + l.dr, 0), cr = lines.reduce((s, l) => s + l.cr, 0)
    if (dr !== cr) throw new Error(`LEDGER_UNBALANCED ${kind} dr=${dr} cr=${cr}`) // HALT invariant (REQ-ACC-002)
    const e: LedgerEntry = { id: this.id('J'), ts: this.now(), kind, tradeId, lines: lines.filter((l) => l.dr || l.cr) }
    this.ledger.push(e)
    this.j('LedgerEntryPosted', { entry: e.id, kind, lines: e.lines }, tradeId)
  }

  private postFill(t: Trade, e: Exec) {
    const mult = instrument(parseContractId(e.contract).symbol).multiplier
    const value = mul(e.px, e.qty * mult)
    const pos = `POS:${e.contract}`
    const tradeLots = this.lots.filter((l) => l.tradeId === t.id && l.contract === e.contract && l.remaining !== 0)
    const closing = tradeLots.length > 0 && Math.sign(tradeLots[0]!.remaining) !== (e.side === 'BUY' ? 1 : -1)
    if (!closing) {
      this.lots.push({ id: this.id('L'), tradeId: t.id, contract: e.contract, qty: e.side === 'BUY' ? e.qty : -e.qty, remaining: e.side === 'BUY' ? e.qty : -e.qty, cost: e.px, openedTs: e.ts, closes: [] })
      this.post(e.side === 'BUY' ? 'BUY' : 'SELL_OPEN', t.id, e.side === 'BUY'
        ? [{ code: pos, dr: value, cr: 0 }, { code: 'CASH', dr: 0, cr: value }]
        : [{ code: 'CASH', dr: value, cr: 0 }, { code: pos, dr: 0, cr: value }])
      return
    }
    // FIFO close (REQ-ACC-003)
    let left = e.qty, basis = 0, pnl = 0
    for (const l of tradeLots) {
      if (left === 0) break
      const take = Math.min(left, Math.abs(l.remaining))
      l.remaining += l.remaining > 0 ? -take : take
      l.closes.push({ qty: take, px: e.px, ts: e.ts })
      const b = mul(l.cost, take * mult)
      basis += b
      pnl += l.qty > 0 ? mul(e.px - l.cost, take * mult) : mul(l.cost - e.px, take * mult)
      left -= take
    }
    if (left > 0) throw new Error('OVERSELL: exit exceeds open lots') // SCOPE invariant oversell_events
    const lines: LedgerLine[] = e.side === 'SELL'
      ? [{ code: 'CASH', dr: value, cr: 0 }, { code: pos, dr: 0, cr: basis }]
      : [{ code: pos, dr: basis, cr: 0 }, { code: 'CASH', dr: 0, cr: value }]
    lines.push(pnl >= 0 ? { code: 'PNL:REALIZED', dr: 0, cr: pnl } : { code: 'PNL:REALIZED', dr: -pnl, cr: 0 })
    this.post(e.side === 'SELL' ? 'SELL' : 'BUY_CLOSE', t.id, lines)
  }

  private feeReports() {
    for (const e of this.execs.values()) {
      if (e.feesReported) continue
      const t = this.trades.get(e.tradeId)!
      if (t.book === 'DRY') { e.feesReported = true; e.fees = 0; continue } // SimBroker DRY book has no fees
      if (this.now() - e.ts < FEE_DELAY_MS) continue
      e.feesReported = true
      const contracts = Math.abs(e.qty)
      const com = mul(COMMISSION, contracts), ex = mul(EXCHANGE_FEE, contracts)
      e.fees = com + ex
      this.j('CommissionReported', { exec: e.id, commission: com, exchange: ex }, t.id)
      this.post('FEES', t.id, [{ code: 'FEES:COMMISSION', dr: com, cr: 0 }, { code: 'FEES:EXCHANGE', dr: ex, cr: 0 }, { code: 'CASH', dr: 0, cr: com + ex }])
    }
  }

  // ── protection (13 §1–3) ─────────────────────────────────────────────────
  openQty(t: Trade) { return this.lots.filter((l) => l.tradeId === t.id).reduce((s, l) => s + l.remaining, 0) }
  /** Gross open quantity across legs (a spread's signed legs net to zero while it is open). */
  openAbs(t: Trade) { return this.lots.filter((l) => l.tradeId === t.id).reduce((s, l) => s + Math.abs(l.remaining), 0) }
  liveProtect(t: Trade) { return [...this.orders.values()].filter((o) => o.tradeId === t.id && (o.role === 'PROTECT') && LIVE_STATES.includes(o.state)) }

  private targetPx(t: Trade): Px {
    const lots = this.lots.filter((l) => l.tradeId === t.id && l.qty > 0)
    const qty = lots.reduce((s, l) => s + l.qty, 0)
    if (!qty) return 0
    const vwap = Math.round(lots.reduce((s, l) => s + l.cost * l.qty, 0) / qty)
    return roundToTick(instrument(parseContractId(t.contract!).symbol), vwap + pctOf(vwap, t.targetPct), 'up')
  }

  convergeProtection(t: Trade) {
    if (!t.contract || t.spread || t.ladder) return
    const allowed = t.policy !== 'UNRESOLVED' && (t.policy !== 'USER_MANAGED' || t.trg)
    const required = this.openQty(t)
    const live = this.liveProtect(t)
    if (required <= 0 || !allowed) {
      for (const o of live) this.cancelOrder(o, required <= 0 ? 'NOTHING_TO_PROTECT' : 'POLICY')
      if (required <= 0) t.protection = 'NONE'
      else t.protection = live.length || !allowed ? (allowed ? 'GAP' : 'NONE') : 'GAP'
      return
    }
    if (t.desiredPx === null || t.desiredPx <= 0) { t.protection = 'OBLIGATED'; this.j('ProtectionStateUnknown', { trade: t.id, missing: 'no_target' }, t.id); return } // REQ-PRT-005
    if (live.length > 1) {
      // OVER: keep the newest, cancel the rest (REQ-PRT-003)
      t.protection = 'OVER'
      for (const o of live.slice(0, -1)) this.cancelOrder(o, 'PROTECTION_OVER')
    }
    const p = this.liveProtect(t)[0]
    if (!p) {
      t.protection = 'PLACING'
      this.newOrder(t, 'PROTECT', 'SELL', 'LMT', t.contract, null, required, t.desiredPx)
      t.protection = 'COVERED'
      return
    }
    const working = p.qty - p.filled
    const inst = instrument(parseContractId(t.contract).symbol)
    const tick = tickFor(inst, t.desiredPx)
    const qtyChange = working !== required
    const pxChange = Math.abs((p.limit ?? 0) - t.desiredPx) >= tick // no amend within one tick (REQ-PRT-004)
    if (!qtyChange && !pxChange) { t.protection = 'COVERED'; return }
    t.protection = working < required ? 'GAP' : working > required ? 'OVER' : 'COVERED'
    if (qtyChange && pxChange) {
      // cancel-replace: new order acked before the old is cancelled in the mock, so coverage never drops to zero
      this.newOrder(t, 'PROTECT', 'SELL', 'LMT', t.contract, null, required, t.desiredPx)
      this.cancelOrder(p, 'CANCEL_REPLACE')
    } else if (this.venue === 'ibkr') {
      this.amend(p, pxChange ? t.desiredPx : p.limit, p.filled + required)
    } else {
      this.newOrder(t, 'PROTECT', 'SELL', 'LMT', t.contract, null, required, t.desiredPx) // place-then-cancel
      this.cancelOrder(p, 'PLACE_THEN_CANCEL')
    }
    t.protection = 'COVERED'
  }

  // ── shields (13 §4) ──────────────────────────────────────────────────────
  shieldCfg(t: Trade) {
    const s = (t.shield ?? 'DAY').toLowerCase()
    const c = this.d.config
    const snap = t.cfg
    return {
      hard: c.num(`shield.${s}.hard_stop_pct`, snap), timeStop: c.num(`shield.${s}.time_stop_minutes`, snap) * 60,
      trail: c.num(`shield.${s}.time_stop_trail_pct`, snap), negTrail: c.num(`shield.${s}.time_stop_negative_trail_pct`, snap),
      ext: c.num(`shield.${s}.time_stop_extension_minutes`, snap) * 60, extLossOn: c.bool(`shield.${s}.extension_loss_enabled`, snap),
      extLoss: c.num(`shield.${s}.extension_loss_pct`, snap), softOn: c.bool(`shield.${s}.soft_stop_enabled`, snap),
      soft: c.num(`shield.${s}.soft_stop_pct`, snap), softMod: c.num(`shield.${s}.soft_stop_modify_pct`, snap),
      maxHold: c.num(`shield.${s}.max_hold_minutes`, snap) * 60, maxAction: String(c.get(`shield.${s}.max_hold_action`, snap)),
      maxCustom: c.num(`shield.${s}.max_hold_custom_pct`, snap), staleOn: c.bool(`shield.${s}.stale_sell_enabled`, snap),
      staleGap: c.num(`shield.${s}.stale_sell_gap_pct`, snap), freshS: c.num('shield.fresh_bid_max_age_s'),
    }
  }

  avgCost(t: Trade): Px {
    const open = this.lots.filter((l) => l.tradeId === t.id && l.remaining > 0)
    const q = open.reduce((s, l) => s + l.remaining, 0)
    return q ? Math.round(open.reduce((s, l) => s + l.cost * l.remaining, 0) / q) : 0
  }

  private shieldRules(t: Trade) {
    if (!t.contract || t.ladder || !t.openedTs || this.openQty(t) <= 0) return
    if (t.policy !== 'SYSTEM_MANAGED' && t.policy !== 'PROTECTION_ONLY') return
    const c = this.shieldCfg(t)
    const q = this.d.market.quote(t.contract)!
    const fresh = this.now() - q.lastChange <= c.freshS * 1000
    const bid = q.bid // fresh bid, else mark, else stale bid — the mock bid is the stream (source named below)
    const src = fresh ? 'bid' : 'stale_bid'
    const entry = this.avgCost(t)
    if (!entry) return
    const pnl = (bid - entry) / entry
    t.sh.excMax = Math.max(t.sh.excMax, pnl); t.sh.excMin = Math.min(t.sh.excMin, pnl)
    const age = (this.now() - t.openedTs) / 1000
    const inst = instrument(parseContractId(t.contract).symbol)
    const setTarget = (px: Px, reason: string) => {
      const r = roundToTick(inst, Math.max(px, tickFor(inst, px)), 'up')
      if (t.desiredPx === r && t.desiredReason === reason) return
      t.desiredPx = r; t.desiredReason = reason
      this.j('ShieldStateChanged', { trade: t.id, rule: reason, px: r, price_src: src }, t.id)
    }
    // 1. hard stop — always armed (REQ-PRT-008)
    if (pnl <= -c.hard) { this.startLadder(t, `${t.shield}_HARD_STOP`, false); return }
    // 2. max hold
    const effMax = t.sh.branch === 'GREEN' ? c.timeStop + c.ext : c.maxHold
    if (age >= effMax) {
      if (c.maxAction === 'breakeven_plus') setTarget(entry + pctOf(entry, 0.01), 'MAX_HOLD_BREAKEVEN')
      else if (c.maxAction === 'custom_pct') setTarget(entry + pctOf(entry, c.maxCustom), 'MAX_HOLD_CUSTOM')
      else { this.startLadder(t, `${t.shield}_MAX_HOLD`, false); return }
    }
    // 3. before time stop: only target + hard stop
    if (age < c.timeStop) return
    // 4a. stale-sell rescue
    const p = this.liveProtect(t)[0]
    if (c.staleOn && p && p.limit && p.limit > bid * (1 + c.staleGap) && !t.sh.timeStopDone) { this.startLadder(t, `${t.shield}_STALE_SELL_RESCUE`, false); return }
    // 4b. soft stop (blocked by profit lock, T-FSM-066)
    if (c.softOn && !t.sh.softStopDone && -pnl >= c.soft) {
      if (t.sh.profitLocked) this.j('ShieldRefused', { trade: t.id, rule: 'SOFT_STOP', reason: 'PROFIT_LOCKED' }, t.id)
      else { t.sh.softStopDone = this.now(); setTarget(entry - pctOf(entry, c.softMod), `${t.shield}_SOFT_STOP`) }
    }
    // 4c. time stop (once)
    if (!t.sh.timeStopDone) {
      t.sh.timeStopDone = this.now()
      if (pnl >= 0) { t.sh.branch = 'GREEN'; t.sh.profitLocked = this.now(); setTarget(entry + pctOf(entry, c.trail), `${t.shield}_TIME_STOP_PROFIT_LOCK`) }
      else { t.sh.branch = 'RED'; if (!t.sh.softStopDone) setTarget(entry + pctOf(entry, c.negTrail), `${t.shield}_TIME_STOP_RED`) }
      return
    }
    // 4d. extension loss (once)
    if (c.extLossOn && t.sh.branch === 'GREEN' && !t.sh.extensionDone && pnl < 0 && age < c.timeStop + c.ext) {
      t.sh.extensionDone = this.now(); setTarget(entry - pctOf(entry, c.extLoss), `${t.shield}_EXTENSION_LOSS`)
    }
  }

  /** Next rule and seconds until it can act, for the Positions badge. */
  nextRule(t: Trade): { rule: string; etaS: number | null; hardStopPx: Px } {
    const c = this.shieldCfg(t)
    const entry = this.avgCost(t)
    const hardStopPx = entry - pctOf(entry, c.hard)
    if (!t.openedTs) return { rule: 'waiting for fill', etaS: null, hardStopPx }
    const age = (this.now() - t.openedTs) / 1000
    if (t.ladder) return { rule: `exit ladder rung ${t.ladder.rung > 3 ? 'MKT' : t.ladder.rung}`, etaS: null, hardStopPx }
    if (!t.sh.timeStopDone) return { rule: 'time stop', etaS: Math.max(0, Math.round(c.timeStop - age)), hardStopPx }
    const effMax = t.sh.branch === 'GREEN' ? c.timeStop + c.ext : c.maxHold
    return { rule: 'max hold', etaS: Math.max(0, Math.round(effMax - age)), hardStopPx }
  }

  // ── stop ladder (13 §5) ──────────────────────────────────────────────────
  private startLadder(t: Trade, reason: string, owner: boolean) {
    if (!t.contract || t.ladder) return
    const qty = this.openQty(t)
    if (qty <= 0) return
    for (const o of [...this.orders.values()]) if (o.tradeId === t.id && LIVE_STATES.includes(o.state) && o.side === 'SELL') this.cancelOrder(o, 'LADDER_CLEARS_BOOK') // confirmed dead before MKT (L-19)
    t.exitReason = reason; t.protection = 'EXIT_MODE'
    if (t.state === 'OPEN') this.setTrade(t, 'EXITING', reason)
    const q = this.d.market.quote(t.contract)!
    const inst = instrument(parseContractId(t.contract).symbol)
    const fresh = this.now() - q.lastChange <= this.d.config.num('shield.fresh_bid_max_age_s') * 1000
    t.ladder = { rung: 0, nextTs: this.now() + this.d.config.num('ladder.rung_interval_ms'), orderId: null, reason, lastPx: null }
    if (!fresh || q.bid <= 0) { this.j('StopLadder', { trade: t.id, step: 'MKT', note: 'LADDER_SKIPPED:NO_FRESH_BID' }, t.id); this.ladderMkt(t); return }
    const px = stepTicks(inst, roundToTick(inst, q.bid, 'down'), -this.d.config.num('ladder.ticks_below_bid'))
    const o = this.newOrder(t, 'EXIT', 'SELL', 'LMT', t.contract, null, qty, px)
    t.ladder.orderId = o.id; t.ladder.lastPx = px
    this.j('StopLadder', { trade: t.id, step: 'RUNG0', px, reason, owner }, t.id)
  }

  private ladderStep(t: Trade) {
    const L = t.ladder
    if (!L || !t.contract || this.now() < L.nextTs) return
    const o = L.orderId ? this.orders.get(L.orderId) : undefined
    if (!o || !LIVE_STATES.includes(o.state)) return
    const inst = instrument(parseContractId(t.contract).symbol)
    L.rung++
    L.nextTs = this.now() + this.d.config.num('ladder.rung_interval_ms')
    if (L.rung > this.d.config.num('ladder.reprices')) { this.cancelOrder(o, 'LADDER_TO_MKT'); this.ladderMkt(t); return }
    const q = this.d.market.quote(t.contract)!
    const px = Math.min(stepTicks(inst, roundToTick(inst, q.bid, 'down'), -this.d.config.num('ladder.ticks_below_bid')), L.lastPx ?? Infinity) // never upward
    if (px !== o.limit) this.amend(o, px, o.qty)
    L.lastPx = px
    this.j('StopLadder', { trade: t.id, step: `RUNG${L.rung}`, px }, t.id)
  }

  private ladderMkt(t: Trade) {
    const qty = this.openQty(t)
    if (qty <= 0) return
    const o = this.newOrder(t, 'EXIT', 'SELL', 'MKT', t.contract, null, qty, null)
    t.ladder = { ...(t.ladder ?? { reason: t.exitReason ?? 'EXIT', lastPx: null }), rung: 4, nextTs: Infinity, orderId: o.id }
    this.j('StopLadder', { trade: t.id, step: 'MKT' }, t.id)
    this.simBroker(o)
  }

  // ── spreads (14) ─────────────────────────────────────────────────────────
  legQty(t: Trade) { const l = this.lots.find((x) => x.tradeId === t.id); return l ? Math.abs(l.qty) / (t.spread!.legs[0]!.ratio || 1) : 0 }
  spreadNet(t: Trade): Px {
    return Math.abs(t.spread!.legs.reduce((s, l) => s + (l.side === 'SELL' ? 1 : -1) * this.d.market.quote(l.contract)!.mid * l.ratio, 0))
  }
  private spreadRules(t: Trade) {
    if (t.state !== 'OPEN' || !t.spread || t.book === 'DRY') return
    const sp = t.spread
    const net = this.spreadNet(t)
    if (sp.credit) {
      if (net <= sp.netEntry * (1 - sp.tpPct)) this.closeSpread(t.id, 'SPREAD_TAKE_PROFIT')
      else if (net >= sp.netEntry * (1 + sp.slPct)) this.closeSpread(t.id, 'SPREAD_STOP_LOSS')
    } else if (net >= sp.netEntry * (1 + sp.tpPct)) this.closeSpread(t.id, 'SPREAD_TAKE_PROFIT')
  }

  // ── closure (09 §5) ──────────────────────────────────────────────────────
  private entryTimeout(t: Trade) {
    if (t.origin !== 'STRATEGY' || t.state === 'CLOSED_FINAL') return
    const o = this.orders.get(t.entryOrderId)
    if (!o || !LIVE_STATES.includes(o.state)) return
    if (this.now() - o.createdTs > 300_000) this.cancelOrder(o, 'ENTRY_TIMEOUT')
  }

  private closureCheck(t: Trade) {
    const entry = this.orders.get(t.entryOrderId)
    const live = [...this.orders.values()].some((o) => o.tradeId === t.id && LIVE_STATES.includes(o.state))
    if (t.state === 'ENTRY_WORKING' && entry && !LIVE_STATES.includes(entry.state) && entry.filled === 0) { this.setTrade(t, 'ABANDONED', entry.reason ?? 'entry_not_filled'); return }
    if ((t.state === 'OPEN' || t.state === 'EXITING') && !live && this.openAbs(t) === 0 && this.lots.some((l) => l.tradeId === t.id)) {
      // broker-zero evidence: the SimBroker position for every ExposureKey of this trade is 0 (REQ-ACC-006)
      const contracts = new Set(this.lots.filter((l) => l.tradeId === t.id).map((l) => l.contract))
      if ([...contracts].some((c) => this.brokerPosition(c, t.id) !== 0)) { t.reconciling = true; return }
      t.flatTs = this.now(); t.ladder = null; t.protection = 'NONE'
      this.j('BrokerPositionQueried', { trade: t.id, qty: 0 }, t.id)
      this.setTrade(t, 'FLAT_PENDING_FINAL', t.exitReason ?? 'flat')
      this.issueReceipt(t, 'PROVISIONAL')
    }
    if (t.state === 'FLAT_PENDING_FINAL') {
      const execs = [...this.execs.values()].filter((e) => e.tradeId === t.id)
      const timeout = this.d.config.num('mode.fee_final_timeout_min') * 60_000
      if (execs.every((e) => e.feesReported) || this.now() - (t.flatTs ?? 0) > timeout) {
        t.closedTs = this.now()
        this.setTrade(t, 'CLOSED_FINAL', 'fees_final')
        const r = this.issueReceipt(t, 'FINAL')
        if (t.book !== 'DRY') this.d.onWealth(t.wealthPlan, 'TRADE_PNL', r.net, t.id, this.now(), `${t.ref} ${t.exitReason ?? ''}`) // same batch as CLOSED_FINAL (REQ-WM-002)
      }
    }
  }

  /** SimBroker position by ExposureKey: in the mock, the broker book mirrors executions. */
  brokerPosition(contract: ContractId, tradeId?: string) {
    return [...this.execs.values()].filter((e) => e.contract === contract && (!tradeId || e.tradeId === tradeId)).reduce((s, e) => s + (e.side === 'BUY' ? e.qty : -e.qty), 0)
  }

  private dryRunFill(t: Trade, o: Order) {
    // DRY-3: instant fill at the intent limit, then close at the same price.
    const px = o.limit ?? this.d.market.quote(o.contract!)!.ask
    // The auto-close owns the exit, so no protective order is placed for a DRY trade.
    t.ladder = { rung: 9, nextTs: Infinity, orderId: null, reason: 'DRY_RUN_AUTO_CLOSE', lastPx: px }
    t.exitReason = 'DRY_RUN_AUTO_CLOSE'
    this.applyExecution({ id: this.id('E'), orderId: o.id, tradeId: t.id, contract: o.contract!, side: 'BUY', qty: o.qty, px, ts: this.now() })
    const x = this.newOrder(t, 'EXIT', 'SELL', 'LMT', o.contract, null, o.qty, px)
    this.applyExecution({ id: this.id('E'), orderId: x.id, tradeId: t.id, contract: o.contract!, side: 'SELL', qty: o.qty, px, ts: this.now() })
    this.closureCheck(t)
  }

  // ── receipts (09 §4) ─────────────────────────────────────────────────────
  private issueReceipt(t: Trade, status: ReceiptStatus): Receipt {
    const realized = this.ledger.filter((e) => e.tradeId === t.id).flatMap((e) => e.lines).filter((l) => l.code === 'PNL:REALIZED').reduce((s, l) => s + l.cr - l.dr, 0)
    const fees = this.ledger.filter((e) => e.tradeId === t.id).flatMap((e) => e.lines).filter((l) => l.code.startsWith('FEES:')).reduce((s, l) => s + l.dr - l.cr, 0)
    const premium = this.lots.filter((l) => l.tradeId === t.id).reduce((s, l) => s + mul(l.cost, Math.abs(l.qty) * instrument(parseContractId(l.contract).symbol).multiplier), 0)
    const prev = t.receipts[t.receipts.length - 1]
    const rid = prev?.receiptId ?? `R-${t.ref.slice(2)}`
    let revision = prev ? prev.revision : 1
    if (status === 'REVISED') revision++
    else if (prev && status === 'FINAL') revision = prev.revision
    const r: Receipt = { receiptId: rid, revision, status, ts: this.now(), gross: realized, fees, net: realized - fees, premium, diff: null }
    if (status === 'REVISED' && prev) r.diff = { fees: [String(prev.fees / 1e6), String(fees / 1e6)], net: [String(prev.net / 1e6), String(r.net / 1e6)] }
    if (status === 'FINAL' && prev?.status === 'PROVISIONAL' && prev.revision === revision) t.receipts[t.receipts.length - 1] = r
    else t.receipts.push(r)
    this.j('ReceiptIssued', { trade: t.id, receipt: rid, revision, status, gross: realized, fees, net: r.net }, t.id)
    return r
  }

  // ── order primitives ─────────────────────────────────────────────────────
  private newOrder(t: Trade, role: OrderRole, side: 'BUY' | 'SELL', type: 'LMT' | 'MKT', contract: ContractId | null, legs: Leg[] | null, qty: number, limit: Px | null): Order {
    const o: Order = { id: this.id('o'), tradeId: t.id, role, side, type, contract, legs, qty, filled: 0, limit, state: 'CREATED', createdTs: this.now(), updatedTs: this.now(), reason: null, fillValue: 0, venueOrderId: '' }
    this.orders.set(o.id, o)
    this.j('OrderCreated', { order: o.id, role, side, type, contract, legs, qty, limit }, t.id) // intent journaled before the socket write (REQ-A-013)
    this.setOrder(o, 'SUBMITTING', null)
    o.venueOrderId = `${this.venue.toUpperCase()}-${hash32(o.id) % 1_000_000}`
    this.setOrder(o, 'ACKED', null)
    return o
  }

  private amend(o: Order, limit: Px | null, qty: number) {
    this.setOrder(o, 'REPLACE_PENDING', 'AMEND')
    o.limit = limit; o.qty = qty
    this.setOrder(o, o.filled > 0 ? 'PARTIAL' : 'ACKED', null)
  }

  private cancelOrder(o: Order, reason: string) {
    if (!LIVE_STATES.includes(o.state)) return
    this.setOrder(o, 'CANCEL_PENDING', reason)
    this.setOrder(o, 'CANCELLED', reason)
  }

  private setOrder(o: Order, s: OrderState, reason: string | null) {
    o.state = s; o.updatedTs = this.now(); if (reason) o.reason = reason
    this.j('OrderStateChanged', { order: o.id, state: s, reason }, o.tradeId)
  }

  private setTrade(t: Trade, s: TradeState, reason: string) {
    t.state = s
    this.j('TradeStateChanged', { trade: t.id, state: s, reason }, t.id)
  }

  openTradeFor(contract: ContractId): Trade | undefined {
    return [...this.trades.values()].find((t) => t.contract === contract && (t.state === 'OPEN' || t.state === 'EXITING') && this.openQty(t) > 0)
  }

  // ── invariants (20) ──────────────────────────────────────────────────────
  invariants() {
    let unbalanced = 0, over = 0, oversell = 0, unprotected = 0
    for (const e of this.ledger) if (e.lines.reduce((s, l) => s + l.dr - l.cr, 0) !== 0) unbalanced++
    for (const t of this.trades.values()) {
      if (!t.contract || t.spread) continue
      const live = this.liveProtect(t)
      if (live.length > 1) over++
      const q = this.openQty(t)
      if (q < 0) oversell++
      const covered = live.reduce((s, o) => s + o.qty - o.filled, 0)
      if (q > 0 && !t.ladder && t.policy !== 'USER_MANAGED' && t.policy !== 'UNRESOLVED' && covered < q) unprotected++
    }
    return { unbalanced, over, oversell, unprotected }
  }

  label(t: Trade): string { return t.contract ? contractShort(t.contract) : `${t.structure.replace('_', ' ')}` }
}
