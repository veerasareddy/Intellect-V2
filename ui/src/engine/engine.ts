// MockEngine (ADR-0008): a deterministic stand-in for the Rust engine that speaks the
// /v1/live envelope (REQ-MOCK-004). It wires the mock MarketHub, ConfigAuthority, one
// AccountAuthority per (venue, account, book), the signal pipeline, wealth and alerts, and
// publishes topic snapshots and sequenced deltas.
import { applyOwnerAction } from './wealthOwner'
import { contractFor, contractShort, parseContractId, type ContractId } from './contract/contractId'
import { VENUES, type VenueId } from './contract/instrument'
import type {
  AlertView, Book, ConfigReceiptView, EntrySnapshot, ChainRow, ChainView, CommandResult, ConfigSectionView, DecisionView, Envelope, Environment, HealthView,
  ModeView, OptionsIntelView, OrderView, PositionView, QuoteView, ReceiptView, ScannerView, SpreadView, TimelineEvent, VenueView,
} from './contract/live'
import { fmtPx, mul, parsePx, pctOf, toPx, type Px } from './contract/money'
import { roundToTick, tickFor } from './contract/tick'
import { instrument } from './fixtures/instruments'
import { AlertDispatcher } from './alerts'
import { Messaging } from './messaging'
import { buildConfigReceipt } from './configReceipt'
import { AccountAuthority, LIVE_STATES, type AuthorityDeps, type Trade } from './authority'
import { replayOf } from './studio/replay'
import { Studio } from './studio/registry'
import { bindTelegram, connectBroker, linkedVenues, disconnectBroker, removeEmail, startEmail, startTelegram, unpairTelegram, verifyEmail } from './venueDesk'
import { ConfigAuthority, FIELDS } from './config'
import { moxy, moxyState } from './indicators'
import { Journal } from './journal'
import { EXPIRY, MarketSim, SESSION_OPEN, type OptState } from './market'
import { decide, emaCross, type SignalIn } from './pipeline'
import { pctForGain, runPreflight, type PreflightContext, type PreflightInput } from './preflight'
import { legsOf, spreadInputOf, spreadTokenKey } from './spreadOrders'
import { spreadExitLevels, spreadInstrument } from './spreadExits'
import { naturalNet } from './spreadMarket'
import { runSpreadPreflight, type SpreadContext, type SpreadResolved } from './spreadPreflight'
import { hash32 } from './rng'
import { WealthBook } from './wealth'
import { SCENARIOS, type ScenarioId } from './scenarios'

export type Source = 'fixture' | 'mock'
export interface EngineOptions { seed?: number; scenario?: ScenarioId; source?: Source }

const ET = (h: number, m: number, s = 0) => Date.UTC(2026, 10, 12, h + 5, m, s)
const OSS_IDS = ['spx_oss_call_2m', 'spx_oss_put_2m'] as const
const STARTER: Record<string, string | number | boolean> = {
  'venue.schwab.enabled': false, 'venue.tradier.enabled': false,
  'oss.spx_oss_call_2m.enabled': true, 'oss.spx_oss_put_2m.enabled': true, 'oss.spx_oss_call_2m.direction': 'CALL', 'oss.spx_oss_put_2m.direction': 'PUT',
  'lane.spx_oss_2m.enabled': true, 'lane.spx_oss_2m.shield': 'DAY', 'lane.spx_oss_2m.target_pct': 0.25, 'lane.spx_oss_2m.scanner_ids': 'spx_oss_call_2m,spx_oss_put_2m',
  'lane.es_5pt_scalper.scanner_ids': 'es_5pt_move_call', 'lane.es_5pt_scalper.direction': 'CALL', 'lane.es_5pt_scalper.shield': 'RAPID', 'lane.es_5pt_scalper.target_pct': 0.1,
  'scanner.es_5pt_move_call.symbol': 'ES', 'scanner.spy_5pt_move_put.symbol': 'SPY', 'scanner.spy_5pt_move_put.direction': 'PUT',
}

interface TopicState { seq: number; last: Map<string, string> | string | null }
type Emit = (e: Envelope) => void

/** A typed value as text, or nothing: a body field that is not text or a number is never turned into "[object Object]". */
const text = (v: unknown): string => (typeof v === 'string' || typeof v === 'number' ? String(v) : '')
export class MockEngine {
  readonly market: MarketSim
  readonly journal = new Journal()
  readonly config: ConfigAuthority
  readonly wealth: WealthBook
  readonly alerts: AlertDispatcher
  readonly messaging = new Messaging()
  readonly deps: AuthorityDeps
  readonly accounts = new Map<string, AccountAuthority>()
  readonly dry: AccountAuthority
  readonly decisions: DecisionView[] = []
  readonly tape: { ts: number; scanner: string; contract: string; trigger: string; price: string; outcome: string; decisionId: string }[] = []
  mode: ModeView
  /** The Scanner and Strategy Studio's definitions and their lifecycle. */
  studio!: Studio
  venueState: Record<VenueId, VenueView['state']> = { ibkr: 'READY', tastytrade: 'READY', schwab: 'NOT_LINKED', tradier: 'NOT_LINKED', sim: 'READY' }
  focus = 'SPX'
  speed = 1
  paused: boolean
  scenario: ScenarioId
  readonly startMs: number
  private topics = new Map<string, TopicState>()
  private subs = new Set<string>()
  private emitFns: Emit[] = []
  private idem = new Map<string, CommandResult>()
  private tokenSeq = 0
  private tokens = new Map<string, { params: string; exp: number }>()
  private cooling = new Map<string, number>()
  private vogCooldown = new Map<string, number>()
  private ossLast = new Map<string, { count: number; lastSignal: number | null; today: number; lastTxt: string | null }>()
  private lastBarCount = new Map<string, number>()
  private tradeSeq = 0
  private decN = 0
  private scriptStep = 0
  private latSamples: number[] = []
  private feedQ = new Map<string, string>()

  constructor(opts: EngineOptions = {}) {
    this.scenario = opts.scenario ?? 'NORMAL_SESSION'
    const sc = SCENARIOS[this.scenario] ?? SCENARIOS.NORMAL_SESSION!
    const seed = opts.seed ?? sc.seed
    this.paused = (opts.source ?? 'mock') === 'fixture'
    this.startMs = ET(9, 35)
    this.market = new MarketSim(seed, this.startMs, sc.trend ?? {})
    this.config = new ConfigAuthority(this.startMs, { ...STARTER, ...(sc.config ?? {}) })
    this.wealth = new WealthBook(String(this.config.get('wealth.active_plan')), this.startMs)
    this.mode = { environment: 'paper', dryRun: { paper: false, live: true }, killSwitch: false, platform: 'READY', autoDryRunAfterLive: false, source: opts.source ?? 'mock' }
    this.natural = sc.natural ?? false
    for (const [sym, bps] of Object.entries(sc.trend ?? {})) this.market.setDrift(sym, bps)
    this.alerts = new AlertDispatcher(() => this.mode.dryRun[this.mode.environment])
    this.journal.onCommit((r) => this.alerts.onCommit(r))
    const deps = {
      market: this.market, journal: this.journal, config: this.config,
      entriesAllowed: () => this.entriesBlocked(),
      onWealth: (plan: string, kind: string, amount: number, tradeId: string, ts: number, note: string) => {
        const tr = this.findTrade((x) => x.id === tradeId)?.t
        this.wealth.post(plan, kind, amount, `${tradeId}:${kind}:${this.journal.records.length}`, ts, note, tr?.ref ?? tradeId, { structure: tr?.spread ? 'SPREAD' : 'SINGLE', lane: tr?.strategy })
        this.journal.append('wealth', 'WealthPosted', ts, { plan, kind, amount, trade: tradeId }, tradeId)
      },
      nextTradeSeq: () => ++this.tradeSeq,
      dayNetAll: () => [...this.accounts.values()].reduce((sum, a) => sum + a.dayNet(), 0),
    }
    this.deps = deps
    this.studio = new Studio({ config: this.config, now: () => this.market.now, plans: () => Object.keys(this.wealth.ladders), journal: (type, payload) => { this.journal.append('studio', type, this.market.now, payload) }, view: () => replayOf(this.market) })
    this.accounts.set('ibkr', new AccountAuthority('ibkr', 'paper', 'DU1234567', 'PAPER', deps))
    this.accounts.set('tastytrade', new AccountAuthority('tastytrade', 'paper', '5WT20481', 'PAPER', deps))
    this.dry = new AccountAuthority('sim', 'paper', 'DRY', 'DRY', deps)
    this.journal.append('mode', 'ModeChanged', this.startMs, { text: 'Engine READY · PAPER', ...this.mode })
    sc.setup?.(this)
    // Fast-forward from 09:35 to the scenario start (default 10:41), running the script.
    this.runTo(sc.startEt ? ET(...sc.startEt) : ET(10, 41), sc.ffStepMs ?? 5000)
  }

  // ── time ─────────────────────────────────────────────────────────────────
  private runTo(target: number, stepMs: number) {
    while (this.market.now < target) this.stepSim(Math.min(stepMs, target - this.market.now))
  }

  /** Advance simulated time; the single tick loop keeps strict order (04 §4). */
  stepSim(dtMs: number) {
    this.market.staleAfterMs = this.config.num('market.feed_stale_s') * 1000
    this.market.downAfterMs = this.config.num('market.feed_down_s') * 1000
    this.market.step(dtMs)
    const sc = SCENARIOS[this.scenario]!
    while (sc.script[this.scriptStep] && ET(...sc.script[this.scriptStep]!.at) <= this.market.now) {
      sc.script[this.scriptStep]!.run(this)
      this.scriptStep++
    }
    this.watchFeeds()
    for (const a of this.allAccounts()) a.onTick()
    this.pipeline()
    this.alerts.pump(this.market.now)
  }

  tick(realMs: number) {
    if (this.paused) return
    this.stepSim(realMs * this.speed)
    this.publish()
  }

  /** The one broker every new order goes to, read from the configuration each time it is used (ADR-0021). */
  get executionVenue(): string { return String(this.config.get('routing.execution_venue')) }
  /** The one broker that gives prices for every instrument (ADR-0021). */
  get dataVenue(): string { return String(this.config.get('routing.data_venue')) }
  allAccounts() { return [...this.accounts.values(), this.dry] }
  /** The account of a linked broker, or nothing for one that is not linked (its history stays in `allAccounts`). */
  account(venue: string) { return venue === 'sim' ? this.dry : this.venueState[venue as VenueId] === 'NOT_LINKED' ? undefined : this.accounts.get(venue) }

  // ── mode and gates ───────────────────────────────────────────────────────
  entriesBlocked(): string | null {
    if (this.mode.killSwitch) return 'KILL_SWITCH'
    if (this.mode.platform !== 'READY') return 'ENTRIES_DISABLED'
    return null
  }

  private watchFeeds() {
    for (const u of this.market.u.values()) {
      const prev = this.feedQ.get(u.inst.symbol)
      if (prev !== u.quality) {
        if (prev) this.journal.append('market', 'FeedQualityChanged', this.market.now, { symbol: u.inst.symbol, quality: u.quality })
        this.feedQ.set(u.inst.symbol, u.quality)
      }
    }
  }

  // ── pipeline (12) ────────────────────────────────────────────────────────
  /** Natural OSS signals run in NORMAL_SESSION; scripted scenarios drive signals explicitly. */
  natural: boolean

  private pipeline() {
    if (!this.natural) return
    const u = this.market.underlying('SPX')!
    const now = this.market.now
    const cands: Record<'C' | 'P', { o: OptState; score: number; scanner: string }[]> = { C: [], P: [] }
    for (const scanner of OSS_IDS) {
      if (!this.config.bool(`oss.${scanner}.enabled`)) continue
      const right = String(this.config.get(`oss.${scanner}.direction`)) === 'PUT' ? 'P' : 'C'
      const lo = toPx(this.config.num(`oss.${scanner}.price_min`)), hi = toPx(this.config.num(`oss.${scanner}.price_max`))
      const fast = this.config.num(`oss.${scanner}.ema_fast`), slow = this.config.num(`oss.${scanner}.ema_slow`)
      const cdS = this.config.num(`oss.${scanner}.cooldown_seconds`) // consumed (L-09)
      const need = this.config.num(`oss.${scanner}.required_history_bars`)
      for (const o of u.opts.values()) {
        if (o.right !== right) continue
        const bars = o.bars['2m'].bars
        const k = `${scanner}|${o.contract}`
        const prevCount = this.lastBarCount.get(k)
        this.lastBarCount.set(k, bars.length)
        if (prevCount === undefined || prevCount === bars.length) continue // evaluate on bar close only
        if (o.mid < lo || o.mid > hi || bars.length < Math.min(need, 60)) continue
        const st = this.ossLast.get(scanner) ?? { count: 0, lastSignal: null, today: 0, lastTxt: null }
        if (st.lastSignal && now - st.lastSignal < cdS * 1000) continue
        if (!emaCross(bars, fast, slow, true)) continue
        cands[right].push({ o, score: -Math.abs(o.mid - (lo + hi) / 2), scanner })
      }
    }
    for (const right of ['C', 'P'] as const) {
      const best = cands[right].sort((a, b) => b.score - a.score)[0]
      if (best) this.signal({ scanner: best.scanner, lane: 'spx_oss_2m', contract: best.o.contract, direction: right === 'C' ? 'CALL' : 'PUT', trigger: 'ema_cross', price: best.o.bid, ts: now })
    }
  }

  /** The market around `contract` right now, for the decision record. */
  private entrySnapshot(contract: ContractId): EntrySnapshot {
    const { symbol, right } = parseContractId(contract)
    const spot = this.market.underlying(symbol)
    const opt = this.market.quote(contract)
    const intel = this.intelView(symbol)
    return {
      spot: spot ? { symbol, px: spot.px, atm: spot.atm } : null,
      vix: this.market.underlying('VIX')?.px ?? null,
      option: opt ? { strike: opt.strike, right, bid: opt.bid / 1e6, ask: opt.ask / 1e6, mid: opt.mid / 1e6, delta: opt.delta, gamma: opt.gamma, theta: opt.theta, iv: opt.iv } : null,
      intel: intel ? { atmIv: intel.atmIv, ivRank: intel.ivRank, expectedMove: intel.expectedMove, pcr: intel.pcr, netGex: intel.netGex, maxPain: intel.maxPain } : null,
    }
  }
  /** Evaluate one signal through the 8 gates and, when approved, route the intent (REQ-SIG-006). */
  signal(sig: SignalIn): DecisionView {
    const t0 = performance.now()
    const now = this.market.now
    const st = this.ossLast.get(sig.scanner) ?? { count: 0, lastSignal: null, today: 0, lastTxt: null }
    st.lastSignal = now; st.today++; st.lastTxt = `${contractShort(sig.contract)} @ ${fmtPx(sig.price)}`
    this.ossLast.set(sig.scanner, st)
    const strikeKey = `${sig.lane}|${sig.contract}|${sig.direction}`
    const book: Book = this.mode.dryRun[this.mode.environment] ? 'DRY' : 'PAPER'
    const target = book === 'DRY' ? this.dry : this.accounts.get(this.executionVenue)!
    const vogCd = (this.vogCooldown.get(strikeKey) ?? 0) - now
    const id = `D${String(++this.decN).padStart(5, '0')}`
    const q = this.market.quote(sig.contract)!
    const plan = String(this.config.get(`lane.${sig.lane}.wealth_plan`))
    const ctx = {
      cfg: this.config, nowMs: now, bars: q.bars[this.config.num(`lane.${sig.lane}.vog.timeframe_s`) === 300 ? '5m' : '2m'].bars, book,
      levelCapital: this.wealth.level(plan).capital,
      cooling: (key: string) => Math.max(0, Math.round(((this.cooling.get(key) ?? 0) - now) / 1000)),
      entriesBlocked: this.entriesBlocked() ?? this.signalBlocked(parseContractId(sig.contract).symbol),
      venueReady: book === 'DRY' || target.state === 'READY',
      windowOpen: now >= ET(9, 35) && now <= ET(15, 30),
    }
    let res: ReturnType<typeof decide>
    if (vogCd > 0) {
      res = { view: { decisionId: id, ts: now, source: sig.scanner, lane: sig.lane, contract: sig.contract, direction: sig.direction, outcome: 'SUPPRESSED', reasonCode: 'VOG_NO_GO_COOLDOWN', vog: null, vogReasons: [], indicators: {}, gates: [{ gate: 'vog', result: 'FAIL', values: { cooldown_remaining_s: Math.round(vogCd / 1000) } }], book, tradeId: null, traceUs: {}, snapshot: null, vogChecks: [] }, qty: 0, limit: sig.price, vog: null }
    } else res = decide(sig, ctx, id)
    const v = res.view
    v.snapshot = this.entrySnapshot(sig.contract)
    if (res.vog?.outcome === 'NO_GO') this.vogCooldown.set(strikeKey, now + this.config.num(`lane.${sig.lane}.vog.no_go_cooldown_s`) * 1000)
    if (v.outcome === 'APPROVED') {
      const r = target.placeEntry({
        contract: sig.contract, qty: res.qty, limit: res.limit, type: 'LMT', origin: 'STRATEGY', strategy: sig.lane, decisionId: id,
        shield: String(this.config.get(`lane.${sig.lane}.shield`)) as 'RAPID' | 'DAY', targetPct: this.config.num(`lane.${sig.lane}.target_pct`), wealthPlan: plan,
      })
      if (r.ok) { v.tradeId = r.tradeId ?? null; this.cooling.set(`${sig.lane}|${sig.scanner}|${parseContractId(sig.contract).symbol}|${sig.direction}`, now + this.config.num(`lane.${sig.lane}.cooldown_minutes`) * 60_000) }
      else { v.outcome = 'SUPPRESSED'; v.reasonCode = r.reason_code }
    }
    v.traceUs.total = Math.round((performance.now() - t0) * 1000)
    this.latSamples.push(v.traceUs.total); if (this.latSamples.length > 500) this.latSamples.shift()
    this.decisions.unshift(v); if (this.decisions.length > 200) this.decisions.length = 200
    this.tape.unshift({ ts: now, scanner: sig.scanner, contract: sig.contract, trigger: sig.trigger, price: fmtPx(sig.price), outcome: v.outcome === 'APPROVED' ? 'APPROVED' : (v.reasonCode ?? 'SUPPRESSED'), decisionId: id })
    if (this.tape.length > 100) this.tape.length = 100
    this.journal.append('signal', 'DecisionRecorded', now, { decision: id, outcome: v.outcome, reason: v.reasonCode, vog: v.vog, reasons: v.vogReasons, contract: sig.contract }, v.tradeId)
    return v
  }

  // ── commands (19-api; one handler per endpoint) ──────────────────────────
  command(name: string, body: Record<string, unknown> = {}, idempotencyKey?: string): CommandResult {
    if (idempotencyKey && this.idem.has(idempotencyKey)) return this.idem.get(idempotencyKey)!
    const res = this.handle(name, body)
    if (idempotencyKey) this.idem.set(idempotencyKey, res)
    this.publish()
    return res
  }

  private ok(data?: Record<string, unknown>): CommandResult { return { ok: true, command_id: `C${this.journal.records.length}`, ...(data ? { data } : {}) } }
  private no(status: number, reason_code: string, message: string, evidence: Record<string, unknown> = {}): CommandResult { return { ok: false, status, reason_code, message, evidence } }
  private wrap(r: { ok: boolean; [k: string]: unknown }): CommandResult {
    return r.ok ? this.ok(r as Record<string, unknown>) : (r as unknown as CommandResult)
  }

  private handle(name: string, b: Record<string, unknown>): CommandResult {
    const venue = String(b.venue ?? this.executionVenue)
    const acct = this.account(venue)
    switch (name) {
      case 'preflight_order': return this.preflightOrder(venue, b)
      case 'place_order': {
        if (!acct) return this.no(404, 'VENUE_NOT_LINKED', `${venue} is not linked`)
        if (!b.quick) {
          const tok = this.tokens.get(String(b.preflight_token ?? ''))
          const params = JSON.stringify({ contract: String(b.contract), qty: Number(b.qty), limit: b.limit ?? null, venue })
          if (!tok || tok.exp < this.market.now || tok.params !== params) return this.no(422, 'PREFLIGHT_TOKEN_INVALID', 'Preflight token missing, expired or for different parameters')
          this.tokens.delete(String(b.preflight_token)) // single use (REQ-API-006)
        }
        return this.wrap(acct.placeEntry({ contract: String(b.contract), qty: Number(b.qty), limit: b.limit ? parsePx(String(b.limit)) : null, type: b.type === 'MKT' ? 'MKT' : 'LMT', origin: 'MANUAL', strategy: 'manual', trg: Boolean(b.trg), targetPct: this.manualTargetPct(b) }))
      }
      case 'modify_order': return this.wrap(this.ownerOf(String(b.order_id))?.modify(String(b.order_id), b.limit ? parsePx(String(b.limit)) : null, b.qty ? Number(b.qty) : null) ?? { ok: false, status: 404, reason_code: 'ORDER_NOT_FOUND', message: 'unknown order', evidence: {} })
      case 'cancel_order': return this.wrap(this.ownerOf(String(b.order_id))?.cancel(String(b.order_id)) ?? { ok: false, status: 404, reason_code: 'ORDER_NOT_FOUND', message: 'unknown order', evidence: {} })
      case 'cancel_all': for (const a of this.allAccounts()) a.cancelAll(); return this.ok()
      case 'limit_exit': return this.wrap(this.byKey(String(b.exposure_key))?.limitExit(this.keyContract(String(b.exposure_key)), parsePx(String(b.limit)), this.keyTrade(String(b.exposure_key))) ?? this.notFound())
      case 'flatten': return this.wrap(this.byKey(String(b.exposure_key))?.flatten(this.keyContract(String(b.exposure_key)), undefined, this.keyTrade(String(b.exposure_key))) ?? this.notFound())
      case 'flatten_all': for (const a of this.allAccounts()) a.flattenAll(); return this.ok()
      case 'set_policy': return this.wrap(this.byKey(String(b.exposure_key))?.setPolicy(this.keyContract(String(b.exposure_key)), b.policy as 'USER_MANAGED', this.keyTrade(String(b.exposure_key))) ?? this.notFound())
      case 'preflight_spread': return this.preflightSpread(venue, b)
      case 'place_spread': {
        const refused = this.spendSpreadToken(venue, b)
        if (refused) return refused
        const target = this.mode.dryRun[this.mode.environment] && b.automated ? this.dry : acct
        if (!target) return this.no(404, 'VENUE_NOT_LINKED', `${venue} is not linked`)
        const legs = (b.legs as { contract: string; side: 'BUY' | 'SELL'; ratio: number }[])
        return this.wrap(target.placeSpread({ legs, qty: Number(b.qty), netLimit: parsePx(String(b.net)), credit: Boolean(b.credit), structure: b.structure as 'IRON_CONDOR', width: parsePx(String(b.width)), strategy: 'manual_spread', origin: 'MANUAL', ...(b.wealth_plan ? { wealthPlan: String(b.wealth_plan) } : {}) }))
      }
      case 'close_spread': return this.wrap(this.ownerOfTrade(String(b.trade_id))?.closeSpread(String(b.trade_id), 'OWNER_CLOSE', typeof b.limit === 'string' && b.limit !== '' ? parsePx(b.limit) : null) ?? this.notFound())
      case 'preview_spread_exits': return this.previewSpreadExits(b)
      case 'set_spread_exits': return this.wrap(this.ownerOfTrade(String(b.trade_id))?.setSpreadExits(String(b.trade_id), Number(b.take_profit_pct) / 100, Number(b.stop_loss_pct) / 100) ?? this.notFound())
      case 'set_dry_run': {
        if (typeof b.enabled !== 'boolean') return this.no(400, 'ENABLED_REQUIRED', '`enabled` is required with no default (REQ-DRY-002)')
        const env = (b.environment as Environment) ?? this.mode.environment
        if (env === 'live' && !b.enabled && !b.confirm) return this.no(422, 'CONFIRMATION_REQUIRED', 'Turning off Dry Run in live needs confirmation')
        this.mode.dryRun[env] = b.enabled
        this.journal.append('mode', 'ModeChanged', this.market.now, { text: b.enabled ? `🛡 DRY RUN ENABLED (${env})` : `🔴 DRY RUN DISABLED (${env}) — real orders`, dry_run: b.enabled, environment: env })
        return this.ok()
      }
      case 'set_environment': {
        const env = b.environment as Environment
        if (env === 'live' && !b.confirm) return this.no(422, 'CONFIRMATION_REQUIRED', 'Switching to live needs confirmation')
        this.mode.environment = env
        this.journal.append('mode', 'ModeChanged', this.market.now, { text: `Environment → ${env.toUpperCase()}`, environment: env })
        return this.ok()
      }
      case 'set_kill_switch': {
        this.mode.killSwitch = Boolean(b.engaged)
        this.mode.platform = this.mode.killSwitch ? 'EXIT_ONLY' : 'READY'
        if (this.mode.killSwitch) for (const a of this.allAccounts()) for (const o of a.orders.values()) if (o.role === 'ENTRY' && LIVE_STATES.includes(o.state)) a.cancel(o.id, 'KILL_SWITCH')
        this.journal.append('mode', 'ModeChanged', this.market.now, { text: this.mode.killSwitch ? '⚠ KILL SWITCH ENGAGED — EXIT ONLY' : 'Kill switch released', kill: this.mode.killSwitch })
        return this.ok()
      }
      case 'focus': {
        const sym = String(b.symbol)
        const open = this.positionsView().filter((p) => parseContractId(p.contract).symbol === this.focus)
        const working = this.ordersView().filter((o) => o.contract !== null && parseContractId(o.contract).symbol === this.focus).length
        if (sym !== this.focus && (open.length || working) && !b.confirm) return this.no(409, 'SWITCH_CONFLICT', `Open exposure on ${this.focus}`, { previous: this.focus, positions: open.map((p) => p.label), working_orders: working })
        this.focus = sym
        return this.ok({ focus: sym })
      }
      case 'config_save_draft': this.config.saveDraft(String(b.section), b.values as Record<string, string | number | boolean>); return this.ok()
      case 'config_discard': this.config.discardDraft(String(b.section)); return this.ok()
      case 'config_validate': { const e = this.config.validate(String(b.section)); return Object.keys(e).length ? this.no(422, 'CONFIG_VALIDATION_FAILED', 'Validation failed', e) : this.ok() }
      case 'config_apply': {
        const r = this.config.apply(String(b.section), this.market.now, String(b.note ?? ''))
        if (!r.ok) { this.journal.append('config', 'ConfigRejected', this.market.now, { section: b.section, errors: r.errors }); return this.no(422, 'CONFIG_VALIDATION_FAILED', 'Config rejected', r.errors) }
        this.journal.append('config', 'ConfigVersionApplied', this.market.now, { section: b.section, version: r.version })
        return this.ok({ version: r.version })
      }
      case 'config_rollback': { const r = this.config.rollback(Number(b.version), this.market.now); this.journal.append('config', 'ConfigVersionApplied', this.market.now, { section: 'all', version: r.version, rollback_to: b.version }); return r.ok ? this.ok({ version: r.version }) : this.no(404, 'VERSION_NOT_FOUND', 'No such version') }
      case 'studio_create': return this.wrap(this.studio.create(b))
      case 'studio_duplicate': return this.wrap(this.studio.duplicate(b))
      case 'studio_rename': return this.wrap(this.studio.rename(b))
      case 'studio_save_draft': return this.wrap(this.studio.saveDraft(b))
      case 'studio_discard_draft': return this.wrap(this.studio.discardDraft(b))
      case 'studio_validate': return this.wrap(this.studio.validate(b))
      case 'studio_pause': return this.wrap(this.studio.pause(b))
      case 'studio_resume': return this.wrap(this.studio.resume(b))
      case 'studio_preview': return this.wrap(this.studio.preview(b))
      case 'studio_apply': return this.wrap(this.studio.apply(b))
      case 'venue_connect': return this.wrap(connectBroker(this, b))
      case 'venue_disconnect': return this.wrap(disconnectBroker(this, b))
      case 'telegram_start': return this.wrap(startTelegram(this))
      case 'telegram_bind': return this.wrap(bindTelegram(this, b))
      case 'telegram_unpair': return this.wrap(unpairTelegram(this))
      case 'email_start': return this.wrap(startEmail(this, b))
      case 'email_verify': return this.wrap(verifyEmail(this, b))
      case 'email_remove': return this.wrap(removeEmail(this))
      case 'config_check': return this.ok({ errors: this.config.check(configChanges(b.changes), Object.keys(this.wealth.ladders), linkedVenues(this)) })
      case 'config_apply_changes': return this.applyConfigChanges(configChanges(b.changes), text(b.note))
      case 'config_restore': return this.restoreConfig(Number(b.version))
      case 'alert_test': this.journal.append('alerts', 'TestAlert', this.market.now, { channel: b.channel ?? 'telegram' }); return this.ok({ note: 'MOCK — not sent' })
      case 'alert_ack': this.alerts.ack(String(b.alert_id)); return this.ok()
      case 'wealth_active': {
        if (!this.wealth.ladders[String(b.plan)]) return this.no(404, 'PLAN_NOT_FOUND', `No plan ${String(b.plan)}`)
        this.wealth.active = String(b.plan); this.config.saveDraft('wealth_models', { 'wealth.active_plan': String(b.plan) }); this.config.apply('wealth_models', this.market.now, 'active plan')
        return this.ok()
      }
      case 'wealth_withdraw': return this.wealthOwnerAction('WITHDRAWAL', b)
      case 'wealth_adjust': return this.wealthOwnerAction(['MANUAL_ADJUST', 'REPAIR', 'RESET'].includes(String(b.kind)) ? String(b.kind) : 'INVALID', b)
      case 'wealth_verify': return this.ok({ checks: this.wealth.verify(String(b.plan)) })
      case 'venue_drop': case 'venue_restore': {
        const v = venue as VenueId
        if (this.venueState[v] === 'NOT_LINKED') return this.no(404, 'VENUE_NOT_LINKED', `${v} is not linked`)
        const down = name === 'venue_drop'
        this.venueState[v] = down ? 'DOWN' : 'READY'
        const a = this.accounts.get(v); if (a) a.state = down ? 'DOWN' : 'READY'
        this.journal.append('venue', 'VenueStateChanged', this.market.now, { venue: v, state: down ? 'DOWN' : 'READY' })
        return this.ok()
      }
      case 'restart': {
        const rth = this.market.now >= ET(8, 45) && this.market.now <= ET(16, 15)
        if (this.config.bool('mode.rth_restart_blackout') && rth && !b.confirm_open_positions) return this.no(423, 'RTH_RESTART_BLOCKED', 'Restart is blocked during regular trading hours unless you confirm open positions')
        return this.ok({ note: 'MOCK — engine restart simulated' })
      }
      case 'correct_fee': return this.wrap(this.ownerOfTrade(String(b.trade_id))?.correctFee(String(b.trade_id), parsePx(String(b.delta)), String(b.note ?? '')) ?? this.notFound())
      case 'set_speed': this.speed = Number(b.speed); return this.ok()
      case 'pause': this.paused = Boolean(b.paused); return this.ok()
      case 'step': this.stepSim(Number(b.ms ?? 1000)); return this.ok()
      case 'timeline': return this.ok({ events: this.timeline(String(b.trade_id)) })
      default: return this.no(404, 'UNKNOWN_COMMAND', name)
    }
  }

  private notFound(): { ok: false; status: number; reason_code: string; message: string; evidence: Record<string, unknown> } { return { ok: false, status: 404, reason_code: 'POSITION_NOT_FOUND', message: 'No open position', evidence: {} } }
  private ownerOf(orderId: string) { return this.allAccounts().find((a) => a.orders.has(orderId)) }
  private ownerOfTrade(tradeId: string) { return this.allAccounts().find((a) => a.trades.has(tradeId)) }
  private byKey(key: string) { const v = key.split(':')[0]!; return this.account(v) }
  /** An AllocationId is `ExposureKey#trade` (05 §1): the part before `#` is the broker position, the part after is the trade. */
  private keyContract(key: string): ContractId { return (key.split('#')[0] ?? key).split(':').slice(3).join(':') }
  private keyTrade(key: string): string | undefined { return key.includes('#') ? key.slice(key.indexOf('#') + 1) : undefined }

  // ── projections (read models) ────────────────────────────────────────────
  modeView(): ModeView { return { ...this.mode, dryRun: { ...this.mode.dryRun } } }

  quotesView(): QuoteView[] {
    return [...this.market.u.values()].map((u) => ({
      symbol: u.inst.symbol, px: u.px.toFixed(2), chg: (u.px - u.prevClose).toFixed(2), chgPct: ((u.px - u.prevClose) / u.prevClose) * 100,
      ageMs: this.market.now - u.lastTs, quality: u.quality, implied: false, spark: u.spark.slice(-40),
    }))
  }

  chainView(sym: string): ChainView | null {
    const u = this.market.underlying(sym)
    if (!u || !u.inst.tradeable) return null
    const q = (strike: number, right: 'C' | 'P') => this.market.quote(contractFor(instrument(sym), EXPIRY, toPx(strike), right))!
    const rows: ChainRow[] = u.strikes.map((k) => ({ strike: String(k), call: this.optQuote(q(k, 'C')), put: this.optQuote(q(k, 'P')) }))
    const atmC = q(u.atm, 'C'), atmP = q(u.atm, 'P')
    const maxAge = Math.max(...rows.map((r) => Math.max(r.call.ageMs, r.put.ageMs)))
    const health = u.quality === 'LIVE' ? 'LIVE' : u.quality === 'STALE' ? 'STALE' : u.quality === 'DOWN' ? 'FROZEN' : 'DELAYED'
    return { symbol: sym, expiry: EXPIRY, spot: u.px.toFixed(2), atmStrike: String(u.atm), health, maxGreeksAgeMs: maxAge, rows, atmIv: { call: atmC.iv * 100, put: atmP.iv * 100 } }
  }

  private optQuote(o: OptState) {
    const bars = o.bars['2m'].bars
    const st = bars.length >= 60 ? moxyState(moxy(bars.slice(-120))) : null
    const spreadPct = o.mid ? (o.ask - o.bid) / o.mid : 1
    return {
      contract: o.contract, bid: fmtPx(o.bid), ask: fmtPx(o.ask), mid: fmtPx(o.mid), delta: o.delta, iv: o.iv * 100, gamma: o.gamma, theta: o.theta,
      ageMs: this.market.now - o.lastChange, moxy: (st ? (st.momBull ? 'bull' : 'bear') : 'warming') as 'bull' | 'bear' | 'warming',
      width: (spreadPct < 0.03 ? 'T' : spreadPct < 0.08 ? 'M' : 'W') as 'T' | 'M' | 'W', bars: bars.length,
    }
  }

  barsView(key: string, tf: string) {
    if (key.startsWith('U:')) {
      const u = this.market.underlying(key.slice(2))
      return { key, tf, bars: (u?.ubars[tf]?.withForming() ?? []).slice(-240) }
    }
    const q = this.market.quote(key)
    return { key, tf, bars: (q?.bars[tf as '2m']?.withForming() ?? []).slice(-240) }
  }

  ordersView(): OrderView[] {
    const out: OrderView[] = []
    for (const a of this.allAccounts()) for (const o of a.orders.values()) {
      if (!LIVE_STATES.includes(o.state)) continue
      const t = a.trades.get(o.tradeId)!
      if (t.spread) continue // spread orders belong to the Spread Desk (REQ-SPR-008)
      const q = o.contract ? this.market.quote(o.contract) : undefined
      out.push({
        orderId: o.id, tradeId: t.id, tradeRef: t.ref, venue: a.venue, account: a.account, book: a.book, contract: o.contract,
        label: o.contract ? contractShort(o.contract) : `${t.structure.replace(/_/g, ' ')} (${o.legs!.length} legs)`, legs: o.legs,
        side: o.side, type: o.type, role: o.role, qty: o.qty, filledQty: o.filled, limitPx: o.limit === null ? null : fmtPx(o.limit),
        avgPx: o.filled ? fmtPx(Math.round(o.fillValue / o.filled)) : null, entryPx: fmtPx(a.avgCost(t)),
        bid: q ? fmtPx(q.bid) : null, ask: q ? fmtPx(q.ask) : null, state: o.state, createdTs: o.createdTs, reason: o.reason,
      })
    }
    return out.sort((x, y) => y.createdTs - x.createdTs)
  }

  positionsView(): PositionView[] {
    const out: PositionView[] = []
    for (const a of this.allAccounts()) for (const t of a.trades.values()) {
      if (!t.contract || t.spread || !['OPEN', 'EXITING', 'ENTRY_WORKING'].includes(t.state)) continue
      const qty = a.openQty(t)
      if (qty <= 0) continue
      const q = this.market.quote(t.contract)!
      const inst = instrument(parseContractId(t.contract).symbol)
      const cost = a.avgCost(t)
      const live = a.liveProtect(t)
      const working = live.reduce((s, o) => s + o.qty - o.filled, 0)
      const entryOrder = a.orders.get(t.entryOrderId)
      const nr = a.nextRule(t)
      out.push({
        exposureKey: a.key(t.contract), tradeId: t.id, tradeRef: t.ref, venue: a.venue, account: a.account, book: a.book, contract: t.contract,
        label: contractShort(t.contract), qty, avgCost: fmtPx(cost, 6), bid: fmtPx(q.bid), ask: fmtPx(q.ask), mark: fmtPx(q.bid),
        pnl: fmtPx(mul(q.bid - cost, qty * inst.multiplier)), pnlPct: cost ? ((q.bid - cost) / cost) * 100 : 0, policy: t.policy, origin: t.origin, strategy: t.strategy,
        protection: { state: t.protection, required: qty, working, targetPx: live[0]?.limit ? fmtPx(live[0].limit) : (t.desiredPx ? fmtPx(t.desiredPx) : null) },
        shield: t.shield && t.policy !== 'USER_MANAGED' ? { name: t.shield, state: t.sh.branch ? `TIME_STOP_${t.sh.branch}` : 'ARMED', nextRule: nr.rule, etaS: nr.etaS, profitLocked: Boolean(t.sh.profitLocked), hardStopPx: fmtPx(nr.hardStopPx), ladderRung: t.ladder ? (t.ladder.rung > 3 ? 'MKT' : `RUNG${t.ladder.rung}`) : null } : null,
        entryWorking: Boolean(entryOrder && LIVE_STATES.includes(entryOrder.state)), reconciling: t.reconciling, openedTs: t.openedTs ?? t.createdTs,
        quoteAgeMs: this.market.now - q.lastChange, structure: 'SINGLE', spreadId: null,
      })
    }
    return out
  }

  spreadsView(): SpreadView[] {
    const out: SpreadView[] = []
    for (const a of this.allAccounts()) for (const t of a.trades.values()) {
      if (!t.spread || !['OPEN', 'EXITING', 'ENTRY_WORKING', 'FLAT_PENDING_FINAL'].includes(t.state)) continue
      const sp = t.spread
      const qty = a.legQty(t) || t.qtyOrdered
      const mult = instrument(parseContractId(sp.legs[0]!.contract).symbol).multiplier
      const netNow = a.spreadNet(t)
      const exits = spreadExitLevels(sp, sp.tpPct, sp.slPct, qty, mult)
      const pnl = sp.credit ? mul(sp.netEntry - netNow, qty * mult) : mul(netNow - sp.netEntry, qty * mult)
      const maxProfit = sp.credit ? mul(sp.netEntry, qty * mult) : mul(sp.width - sp.netEntry, qty * mult)
      out.push({
        tradeId: t.id, tradeRef: t.ref, venue: a.venue, structure: t.structure, qty, label: sp.legs.map((l) => `${l.side === 'SELL' ? '−' : '+'}${contractShort(l.contract).split(' ')[1]}`).join(' '),
        legs: sp.legs.map((l) => {
          const q = this.market.quote(l.contract)!
          const fills = [...a.execs.values()].filter((e) => e.tradeId === t.id && e.contract === l.contract && e.side === l.side)
          const fpx = fills[0]?.px ?? q.mid
          const legPnl = l.side === 'BUY' ? mul(q.mid - fpx, qty * l.ratio * mult) : mul(fpx - q.mid, qty * l.ratio * mult)
          return { contract: l.contract, side: l.side, qty: qty * l.ratio, fillPx: fmtPx(fpx), bid: fmtPx(q.bid), ask: fmtPx(q.ask), pnl: fmtPx(legPnl) }
        }),
        netEntry: fmtPx(sp.netEntry), netNow: fmtPx(netNow), credit: sp.credit, pnl: fmtPx(pnl), pctOfMax: maxProfit ? (pnl / maxProfit) * 100 : 0,
        maxLoss: fmtPx(sp.credit ? mul(sp.width - sp.netEntry, qty * mult) : mul(sp.netEntry, qty * mult)), width: fmtPx(sp.width), state: t.state,
        exits: { takeProfitPct: sp.tpPct * 100, stopLossPct: sp.slPct * 100, eod: sp.eod, takeProfitNet: fmtPx(exits.takeProfitNet), stopLossNet: fmtPx(exits.stopLossNet) }, book: t.book,
        wealthPlan: t.wealthPlan, openedTs: t.openedTs ?? t.createdTs,
        working: (() => { const o = [...a.orders.values()].find((x) => x.tradeId === t.id && LIVE_STATES.includes(x.state)); return o ? { orderId: o.id, side: o.side, net: fmtPx(o.limit ?? 0), state: o.state, role: o.role, marketNet: fmtPx(netNow), naturalNet: fmtPx(naturalNet(o.legs ?? [], (c) => this.market.quote(c))), tick: fmtPx(tickFor(spreadInstrument(sp), o.limit ?? netNow)), ageMs: this.market.now - o.createdTs } : null })(),
      })
    }
    return out
  }

  receiptsView(structure: 'SINGLE' | 'SPREAD' | 'ALL' = 'ALL'): ReceiptView[] {
    const out: ReceiptView[] = []
    for (const a of this.allAccounts()) for (const t of a.trades.values()) for (const r of t.receipts) {
      if (structure === 'SINGLE' && t.spread) continue
      if (structure === 'SPREAD' && !t.spread) continue
      const lots = a.lots.filter((l) => l.tradeId === t.id)
      const buys = lots.filter((l) => l.qty > 0), qty = buys.reduce((s, l) => s + l.qty, 0)
      const closes = lots.flatMap((l) => l.closes)
      const cq = closes.reduce((s, c) => s + c.qty, 0)
      const first = Math.min(...lots.map((l) => l.openedTs)), lastExit = Math.max(...closes.map((c) => c.ts), first)
      out.push({
        receiptId: r.receiptId, revision: r.revision, status: r.status, tradeId: t.id, tradeRef: t.ref, seq: t.seq,
        contract: t.contract ? contractShort(t.contract) : `${t.structure.replace(/_/g, ' ')} ${t.spread ? contractShort(t.spread.legs[0]!.contract).split(' ')[0] : ''}`,
        strategy: t.strategy, direction: t.spread ? 'SPREAD' : t.contract!.endsWith(':C') ? 'CALL' : 'PUT', venue: a.venue, account: a.account, book: t.book,
        qty: qty || Math.abs(lots[0]?.qty ?? 0), entryVwap: fmtPx(qty ? Math.round(buys.reduce((s, l) => s + l.cost * l.qty, 0) / qty) : (t.spread?.netEntry ?? 0)),
        exitVwap: fmtPx(cq ? Math.round(closes.reduce((s, c) => s + c.px * c.qty, 0) / cq) : 0), gross: fmtPx(r.gross), fees: fmtPx(r.fees), net: fmtPx(r.net),
        returnPct: r.premium ? (r.net / r.premium) * 100 : 0, firstEntryTs: first, lastExitTs: lastExit, holdS: Math.round((lastExit - first) / 1000),
        lots: lots.map((l) => {
          const lq = l.closes.reduce((s, c) => s + c.qty, 0)
          const xv = lq ? Math.round(l.closes.reduce((s, c) => s + c.px * c.qty, 0) / lq) : null
          const m = instrument(parseContractId(l.contract).symbol).multiplier
          return { lotId: l.id, contract: l.contract, qty: l.qty, costPx: fmtPx(l.cost), exitVwap: xv === null ? null : fmtPx(xv), realized: fmtPx(xv === null ? 0 : (l.qty > 0 ? mul(xv - l.cost, lq * m) : mul(l.cost - xv, lq * m))), holdS: l.closes.length ? Math.round((Math.max(...l.closes.map((c) => c.ts)) - l.openedTs) / 1000) : null }
        }),
        diff: r.diff, exitReason: t.exitReason ?? '', wealthPlan: t.wealthPlan, configVersion: t.configVersion,
        vixAtEntry: t.vixAtEntry ?? null, entryLimit: (() => { const o = a.orders.get(t.entryOrderId); return o?.limit ? fmtPx(o.limit) : null })(),
      })
    }
    return out.sort((x, y) => y.lastExitTs - x.lastExitTs || y.revision - x.revision)
  }

  scannersView(): ScannerView[] {
    const now = this.market.now
    const oss = OSS_IDS.map((id) => {
      const st = this.ossLast.get(id)
      const cd = this.config.num(`oss.${id}.cooldown_seconds`)
      return {
        id, kind: 'OSS' as const, enabled: this.config.bool(`oss.${id}.enabled`), instrument: String(this.config.get(`oss.${id}.instrument`)),
        direction: String(this.config.get(`oss.${id}.direction`)), trigger: String(this.config.get(`oss.${id}.trigger_mode`)),
        timeframe: `${this.config.num(`oss.${id}.timeframe_s`) / 60}m`, band: `${this.config.num(`oss.${id}.price_min`).toFixed(2)}–${this.config.num(`oss.${id}.price_max`).toFixed(2)}`,
        cooldownRemainingS: st?.lastSignal ? Math.max(0, Math.round(cd - (now - st.lastSignal) / 1000)) : 0, lastSignal: st?.lastTxt ?? null, signalsToday: st?.today ?? 0,
      }
    })
    const und = ['es_5pt_move_call', 'spy_5pt_move_put'].map((id) => ({
      id, kind: 'UNDERLYING' as const, enabled: this.config.bool(`scanner.${id}.enabled`), instrument: String(this.config.get(`scanner.${id}.symbol`)),
      direction: String(this.config.get(`scanner.${id}.direction`)), trigger: 'rule set', timeframe: String(this.config.get(`scanner.${id}.timeframe`)), band: '—', cooldownRemainingS: 0, lastSignal: null, signalsToday: 0,
    }))
    return [...oss, ...und]
  }

  venuesView(): VenueView[] {
    return VENUES.map((v) => {
      const a = this.accounts.get(v)
      const linked = this.venueState[v] !== 'NOT_LINKED'
      const seedCash = v === 'ibkr' ? 48_210 : 25_000
      const realized = a ? a.ledger.flatMap((e) => e.lines).filter((l) => l.code === 'PNL:REALIZED').reduce((s, l) => s + l.cr - l.dr, 0) : 0
      const fees = a ? a.ledger.flatMap((e) => e.lines).filter((l) => l.code.startsWith('FEES:')).reduce((s, l) => s + l.dr - l.cr, 0) : 0
      const unreal = a ? this.positionsView().filter((p) => p.venue === v).reduce((s, p) => s + parsePx(p.pnl), 0) : 0
      const cash = a ? toPx(seedCash) + a.ledger.flatMap((e) => e.lines).filter((l) => l.code === 'CASH').reduce((s, l) => s + l.dr - l.cr, 0) : 0
      const posValue = a ? this.positionsView().filter((p) => p.venue === v).reduce((s, p) => s + mul(parsePx(p.mark), p.qty * instrument(parseContractId(p.contract).symbol).multiplier), 0) : 0
      return {
        venue: v, state: this.venueState[v], roles: [...(this.dataVenue === v ? ['DATA' as const] : []), ...(this.executionVenue === v ? ['EXEC' as const] : [])],
        accounts: linked && a ? [{ account: a.account, netLiq: fmtPx(cash + posValue), buyingPower: fmtPx((cash + posValue) * 2), todayPnl: fmtPx(realized - fees + unreal), positions: this.positionsView().filter((p) => p.venue === v).length, cash: fmtPx(cash), dayTrades: 3, allTime: fmtPx(realized - fees + toPx(v === 'ibkr' ? 12_480 : 2_150)) }] : [],
        lastHeartbeatMs: linked ? 400 : 0, combo: a?.combo ?? false,
        latency: v === 'ibkr' ? { ackP50: 18, ackP99: 41, fillP50: 210, class: 'A' } : v === 'tastytrade' ? { ackP50: 46, ackP99: 120, fillP50: 380, class: 'A' } : { ackP50: 0, ackP99: 0, fillP50: 0, class: 'A' },
      }
    })
  }

  healthView(): HealthView {
    const inv = this.allAccounts().map((a) => a.invariants()).reduce((s, x) => ({ unbalanced: s.unbalanced + x.unbalanced, over: s.over + x.over, oversell: s.oversell + x.oversell, unprotected: s.unprotected + x.unprotected }), { unbalanced: 0, over: 0, oversell: 0, unprotected: 0 })
    const u = this.market.underlying(this.focus)!
    const opts = [...u.opts.values()]
    const stale = [...this.market.u.values()].filter((x) => x.quality !== 'LIVE').length
    const sorted = [...this.latSamples].sort((a, b) => a - b)
    const pct = (p: number) => sorted.length ? sorted[Math.min(sorted.length - 1, Math.floor(sorted.length * p))]! : 0
    const st = (ok: boolean, warn = false) => (ok ? 'ok' : warn ? 'warn' : 'critical') as 'ok' | 'warn' | 'critical'
    const unknown = this.allAccounts().reduce((s, a) => s + [...a.orders.values()].filter((o) => o.state === 'UNKNOWN').length, 0)
    const reconciling = this.positionsView().filter((p) => p.reconciling).length
    return {
      uptimeS: Math.round((this.market.now - this.startMs) / 1000), journalSeq: this.journal.records.length, fsyncLagMs: 0.4, version: '2.0.0-proto.1',
      feeds: [...this.market.u.values()].map((x) => ({ symbol: x.inst.symbol, quality: x.quality, ageMs: this.market.now - x.lastTs, px: x.px.toFixed(2), spark: x.spark.slice(-30) })),
      invariants: [
        { name: 'journal_append_failures', value: '0', target: '0', tier: 'HALT', status: 'ok' },
        { name: 'database_integrity', value: 'ok', target: 'ok', tier: 'HALT', status: 'ok' },
        { name: 'engine_heartbeat_age', value: '0.3 s', target: '< 2 s', tier: 'HALT', status: 'ok' },
        { name: 'ledger_unbalanced_entries', value: String(inv.unbalanced), target: '0', tier: 'HALT', status: st(inv.unbalanced === 0) },
        { name: 'unprotected_exposure_seconds_over_budget', value: String(inv.unprotected), target: '0', tier: 'SCOPE', status: st(inv.unprotected === 0) },
        { name: 'protection_over_coverage', value: String(inv.over), target: '0', tier: 'SCOPE', status: st(inv.over === 0) },
        { name: 'unknown_orders', value: String(unknown), target: '0', tier: 'SCOPE', status: st(unknown === 0) },
        { name: 'oversell_events', value: String(inv.oversell), target: '0', tier: 'SCOPE', status: st(inv.oversell === 0) },
        { name: 'reconcile_mismatches', value: String(reconciling), target: '0', tier: 'SCOPE', status: st(reconciling === 0, true) },
        { name: 'wealth_drift', value: '$0.00', target: '$0', tier: 'REPORT', status: 'ok' },
        { name: 'fill_to_protection_p99', value: 'mock', target: '≤ 100 µs', tier: 'REPORT', status: 'ok' },
        { name: 'feed_stale_instruments', value: String(stale), target: '0', tier: 'HEAL', status: st(stale === 0, true) },
        { name: 'alert_critical_backlog', value: String(this.alerts.stats.critical.backlog), target: '< 10', tier: 'REPORT', status: st(this.alerts.stats.critical.backlog < 10, true) },
      ],
      latency: [
        { stage: 'Parse + normalize', p50: 5, p99: 20, p999: 40, unit: 'µs' }, { stage: 'Quote book publish', p50: 0.5, p99: 2, p999: 5, unit: 'µs' },
        { stage: 'Indicators', p50: 1, p99: 5, p999: 10, unit: 'µs' }, { stage: 'Rules + VOG + risk', p50: 3, p99: 15, p999: 30, unit: 'µs' },
        { stage: 'Sizing', p50: 0.5, p99: 2, p999: 5, unit: 'µs' }, { stage: 'Order from template', p50: 0.5, p99: 2, p999: 5, unit: 'µs' },
        { stage: 'Journal append', p50: 1, p99: 5, p999: 15, unit: 'µs' }, { stage: 'Venue encode + write', p50: 5, p99: 30, p999: 80, unit: 'µs' },
        { stage: 'Signal → wire', p50: 20, p99: 100, p999: 250, unit: 'µs' }, { stage: 'Fill → protection', p50: 15, p99: 100, p999: 250, unit: 'µs' },
      ],
      mockNote: 'Stage values are the Phase 2 budget (03-latency). The mock engine is JavaScript; its own measured decision time is shown separately.',
      chain: { subscribed: opts.length, vogReady: opts.filter((o) => o.bars['2m'].bars.length >= 200).length, moxyWarm: opts.filter((o) => o.bars['2m'].bars.length >= 60).length, fullHistory: opts.filter((o) => o.historyBars >= 900).length, total: opts.length },
      alerts: (['critical', 'trade', 'info'] as const).map((l) => ({ lane: l, ...this.alerts.stats[l] })),
      storage: { diskFreeGb: 212, journalMb: Math.round(this.journal.records.length * 0.35) / 1000, stateDbMb: 4.2, lastBackup: '2026-11-11 17:30 ET' },
      doctor: [
        { check: 'Clock drift (NTP)', result: 'PASS', detail: '12 ms' }, { check: 'Disk free', result: 'PASS', detail: '212 GB' },
        { check: 'Broker reachability', result: this.venueState.ibkr === 'READY' ? 'PASS' : 'FAIL', detail: `IBKR ${this.venueState.ibkr}, Tastytrade ${this.venueState.tastytrade}` },
        { check: 'Data entitlements', result: 'PASS', detail: 'OPRA + CME options live (mock)' }, { check: 'Token expiry', result: 'WARN', detail: 'Tastytrade refresh in 36 h' },
        { check: 'Power / sleep', result: 'PASS', detail: 'AC power' }, { check: 'Engine service', result: 'PASS', detail: 'running (mock)' },
      ],
      engineLatencyUs: { p50: pct(0.5), p99: pct(0.99), samples: sorted.length },
    }
  }

  intelView(sym: string): OptionsIntelView | null {
    const u = this.market.underlying(sym)
    if (!u?.inst.tradeable) return null
    const opts = [...u.opts.values()]
    const atmC = opts.find((o) => o.strike === u.atm && o.right === 'C')!, atmP = opts.find((o) => o.strike === u.atm && o.right === 'P')!
    const atmIv = ((atmC.iv + atmP.iv) / 2) * 100
    const mins = Math.max((Date.UTC(2026, 10, 12, 21) - this.market.now) / 60_000, 1)
    const em = u.px * (atmIv / 100) * Math.sqrt(mins / (365 * 24 * 60))
    const inBand = (o: OptState) => Math.abs(o.delta) >= 0.1 && Math.abs(o.delta) <= 0.7
    const callPrem = opts.filter((o) => o.right === 'C' && inBand(o)).reduce((s, o) => s + o.mid, 0), putPrem = opts.filter((o) => o.right === 'P' && inBand(o)).reduce((s, o) => s + o.mid, 0)
    const pcr = callPrem ? putPrem / callPrem : 1
    const oi = (k: number) => 1000 + (hash32(`${sym}${k}`) % 4000)
    const prof = u.strikes.map((k) => {
      const c = opts.find((o) => o.strike === k && o.right === 'C')!, p = opts.find((o) => o.strike === k && o.right === 'P')!
      return { strike: k, gex: (c.gamma * oi(k) - p.gamma * oi(k + 1)) * 100 * u.px * u.px * 0.01 / 1e6 }
    })
    const net = prof.reduce((s, x) => s + x.gex, 0)
    const byG = [...prof].sort((a, b) => b.gex - a.gex)
    const agg = (right: 'C' | 'P') => {
      const sel = opts.filter((o) => o.right === right && inBand(o) && o.bars['2m'].bars.length >= 120)
      if (!sel.length) return { mom: [], signal: [], state: 'warming' }
      const n = Math.min(...sel.map((o) => o.bars['2m'].bars.length), 150)
      const bars = Array.from({ length: n }, (_, i) => {
        let o = 0, h = 0, l = 0, c = 0
        for (const s of sel) { const b = s.bars['2m'].bars[s.bars['2m'].bars.length - n + i]!; o += b.o; h += b.h; l += b.l; c += b.c }
        return { t: i, o, h, l, c, origin: 'live' as const }
      })
      const m = moxy(bars).slice(-60)
      const st = moxyState(m)
      return { mom: m.map((x) => x.mom), signal: m.map((x) => x.signal), state: st ? `${st.momBull ? 'MOM↑' : 'MOM↓'} ${st.accelUp ? 'ACCEL↑' : 'ACCEL↓'} ${st.aboveZero ? 'ZERO+' : 'ZERO−'}` : 'warming' }
    }
    const ready = opts.filter((o) => o.bars['2m'].bars.length >= 200).length
    const master = pcr > 1.25 ? 'BEAR' : pcr < 0.8 ? 'BULL' : atmIv > 25 ? 'VOLATILE' : net > 0 ? 'BULL' : 'NEUTRAL'
    return {
      symbol: sym, atmIv, ivRank: 22 + (hash32(sym) % 30), hv20: atmIv * 0.86, expectedMove: em, emLow: u.px - em, emHigh: u.px + em, pcr,
      pcrSignal: pcr > 1.15 ? 'BEAR' : pcr < 0.85 ? 'BULL' : 'NEUTRAL', netGex: net, gexWallCall: byG[0]!.strike, gexWallPut: byG[byG.length - 1]!.strike, gexProfile: prof,
      resistance: u.strikes.filter((k) => k > u.px).slice(0, 3), support: u.strikes.filter((k) => k < u.px).slice(-3).reverse(), maxPain: u.atm,
      master, dataPct: Math.round((ready / opts.length) * 100), moxyAgg: { call: agg('C'), put: agg('P') },
      readiness: { vogReady: ready, moxyWarm: opts.filter((o) => o.bars['2m'].bars.length >= 60).length, fullHistory: opts.filter((o) => o.historyBars >= 900).length, total: opts.length, minBars: 200 },
    }
  }

  configView(): ConfigSectionView[] {
    const sections = [...new Map(FIELDS.map((f) => [f.sectionKey, f.section])).entries()]
    return sections.map(([key, section]) => ({
      section, sectionKey: key, effectiveVersion: this.config.version, draftVersion: this.config.draft(key) ? this.config.version + 1 : null,
      values: this.config.sectionValues(key), draft: this.config.draft(key), errors: this.config.draft(key) ? this.config.validate(key) : {}, versions: this.config.history().slice(-12).reverse(),
    }))
  }

  timeline(tradeId: string): TimelineEvent[] {
    return this.journal.forCorrelation(tradeId).map((r) => ({ seq: r.seq, ts: r.ts, type: r.type, text: describe(r.type, r.payload), data: r.payload }))
  }

  /** The spread token a placing request carries, when it carries one: refused unless it is for exactly the spread that was checked. */
  private spendSpreadToken(venue: string, b: Record<string, unknown>): CommandResult | null {
    if (b.preflight_token === undefined) return null
    const token = this.tokens.get(text(b.preflight_token))
    const legs = legsOf(b.legs) ?? []
    const key = spreadTokenKey({ venue, structure: text(b.structure), legs, qty: Number(b.qty), net: parsePx(text(b.net) || '0'), plan: text(b.wealth_plan) })
    if (!token || token.exp < this.market.now || token.params !== key) return this.no(422, 'PREFLIGHT_TOKEN_INVALID', 'Preflight token missing, expired or for a different spread')
    this.tokens.delete(text(b.preflight_token)) // single use (REQ-API-006)
    return null
  }
  /** The sizing capital of a wealth plan for spreads, in dollars: its sizing capital times the allocation, or nothing for a plan that does not exist. */
  private planCapital(plan: string): number {
    return this.wealth.ladders[plan] === undefined ? 0 : (this.wealth.sizing(plan) / 1e6) * this.config.num('wealth.allocation_pct')
  }
  /** Why a strategy signal on this instrument may not become an order right now, or null: the instrument is not scanned, or its feed is not live. */
  signalBlocked(symbol: string): string | null {
    if (!this.config.bool(`instrument.${symbol}.scannable`)) return 'INSTRUMENT_NOT_SCANNED'
    return this.market.underlying(symbol)?.quality === 'LIVE' ? null : 'FEED_STALE'
  }
  /** The state of the price feed an order would rely on: the feed's own state, and STALE when its last update is older than the oldest quote an order may use. */
  feedQualityFor(symbol: string): string {
    const u = this.market.underlying(symbol)
    if (!u) return 'DOWN'
    return u.quality === 'LIVE' && this.market.now - u.lastTs > this.config.num('md.exec_quote_max_age_ms') ? 'STALE' : u.quality
  }
  /** What a spread's pre-flight needs to know about the venue, the account and the config. */
  private spreadContext(acct: AccountAuthority, venue: string, symbol: string, plan: string): { ctx: SpreadContext; buyingPower: string | null } {
    const bp = this.venuesView().find((v) => v.venue === venue)?.accounts[0]?.buyingPower ?? null
    return {
      buyingPower: bp,
      ctx: {
        inst: instrument(symbol), venueState: acct.state, combo: acct.combo, killSwitch: this.mode.killSwitch, feedQuality: this.feedQualityFor(symbol), entryRefusal: acct.entryCheck(symbol),
        buyingPower: bp === null ? null : parsePx(bp), maxQty: this.config.num('risk.max_qty_per_contract'), planKnown: this.wealth.ladders[plan] !== undefined, takeProfitPct: this.config.num('spread.take_profit_pct'), stopLossPct: this.config.num('spread.stop_loss_pct'),
      },
    }
  }
  /** One manual spread's checks, the numbers it resolves to, and a single-use token bound to the spread that was checked. */
  private preflightSpread(venue: string, b: Record<string, unknown>): CommandResult {
    const acct = this.account(venue)
    if (!acct) return this.no(404, 'VENUE_NOT_LINKED', `${venue} is not linked`)
    const plan = text(b.wealth_plan) || text(this.config.get('wealth.active_plan'))
    const read = spreadInputOf(b, this.market, this.planCapital(plan))
    if (!read.ok) return this.no(400, read.code, read.message)
    const symbol = parseContractId(read.input.legs[0]?.contract ?? '').symbol
    const { ctx, buyingPower } = this.spreadContext(acct, venue, symbol, plan)
    const result = runSpreadPreflight(read.input, ctx)
    const r = result.resolved
    const token = `pfs_${hash32(`${JSON.stringify(b)}${String(this.market.now)}${String(++this.tokenSeq)}`).toString(36)}`
    const ttlMs = this.config.num('manual.preflight_token_ttl_s') * 1000
    this.tokens.set(token, { params: spreadTokenKey({ venue, structure: read.input.structure, legs: read.input.legs, qty: r.qty, net: r.net, plan }), exp: this.market.now + ttlMs })
    return this.ok({
      token, expires_in_ms: ttlMs, checks: result.checks, blocked: result.blocked, can_submit: result.canSubmit, wealth_plan: plan, tick: fmtPx(result.tick), spot: this.market.underlying(symbol)?.px ?? null, buying_power: buyingPower,
      resolved: spreadResolvedWire(r, read.input.width),
    })
  }
  /** Applies every proposed setting in one new version, or refuses all of them with the reason for each. A change a running part reads is journaled. */
  private applyConfigChanges(changes: Record<string, string | number | boolean>, note: string): CommandResult {
    const r = this.config.applyChanges(changes, this.market.now, note, Object.keys(this.wealth.ladders), linkedVenues(this))
    if (!r.ok) {
      this.journal.append('config', 'ConfigRejected', this.market.now, { section: 'settings', errors: r.errors })
      return this.no(422, 'CONFIG_VALIDATION_FAILED', 'The change was refused and nothing was saved', r.errors)
    }
    this.journal.append('config', 'ConfigVersionApplied', this.market.now, { section: 'settings', version: r.version, changed: r.changed })
    return this.ok({ version: r.version, changed: r.changed })
  }
  /** Puts the values of an earlier version back as a new version. The earlier version itself is never edited (REQ-CFG-003). */
  private restoreConfig(version: number): CommandResult {
    const r = this.config.rollback(version, this.market.now)
    if (!r.ok) return this.no(404, 'VERSION_NOT_FOUND', `There is no configuration version ${String(version)}`, { version })
    this.journal.append('config', 'ConfigVersionApplied', this.market.now, { section: 'all', version: r.version, rollback_to: version })
    return this.ok({ version: r.version })
  }
  /** What a take-profit and stop-loss would trigger at, for an open spread, without changing anything. */
  private previewSpreadExits(b: Record<string, unknown>): CommandResult {
    const found = this.ownerOfTrade(text(b.trade_id))?.trades.get(text(b.trade_id))
    if (!found?.spread) return this.notFound()
    const sp = found.spread
    const mult = spreadInstrument(sp).multiplier
    const l = spreadExitLevels(sp, Number(b.take_profit_pct) / 100, Number(b.stop_loss_pct) / 100, this.ownerOfTrade(found.id)?.spreadQty(found) ?? found.qtyOrdered, mult)
    return this.ok({ take_profit_net: fmtPx(l.takeProfitNet), stop_loss_net: fmtPx(l.stopLossNet), take_profit_pnl: fmtPx(l.takeProfitPnl), stop_loss_pnl: fmtPx(l.stopLossPnl), problems: l.problems, warnings: l.warnings })
  }
  /** The percent above the entry for a manual order's target: the percent asked for, or the one that earns the dollars asked for. */
  private manualTargetPct(b: Record<string, unknown>): number {
    const contract = text(b.contract)
    const q = this.market.quote(contract)
    const inst = instrument(parseContractId(contract).symbol)
    const price = b.limit ? parsePx(text(b.limit)) : (q?.ask ?? 0)
    const pct = typeof b.target_gain === 'number' && q ? pctForGain(inst, price, Number(b.qty) * inst.multiplier, b.target_gain) : null
    return pct ?? Number(b.target_pct ?? 0.25)
  }
  /** What the engine knows about the account and the quote that a BUY's checks depend on. */
  private preflightContext(acct: AccountAuthority, venue: string, contract: string): PreflightContext | null {
    const q = this.market.quote(contract)
    if (!q) return null
    const symbol = parseContractId(contract).symbol
    const bp = this.venuesView().find((v) => v.venue === venue)?.accounts[0]?.buyingPower
    return {
      inst: instrument(symbol), venueState: acct.state, killSwitch: this.mode.killSwitch, feedQuality: this.feedQualityFor(symbol), bid: q.bid, ask: q.ask, mid: q.mid,
      buyingPower: bp === undefined ? null : parsePx(bp), openTrades: acct.openTradeCount(), countsAgainstPositions: acct.book !== 'DRY', maxQty: this.config.num('risk.max_qty_per_contract'),
      maxPositions: this.config.num('risk.max_open_positions'), fatFingerPct: this.config.num('risk.fat_finger_pct'), entryRefusal: acct.entryCheck(symbol),
    }
  }
  /** One manual BUY's checks, the numbers it resolves to, and a single-use token bound to what was checked (REQ-API-006). */
  private preflightOrder(venue: string, b: Record<string, unknown>): CommandResult {
    const acct = this.account(venue)
    if (!acct) return this.no(404, 'VENUE_NOT_LINKED', `${venue} is not linked`)
    const contract = String(b.contract)
    const ctx = this.preflightContext(acct, venue, contract)
    if (!ctx) return this.no(404, 'UNKNOWN_CONTRACT', contract)
    const input: PreflightInput = {
      qtyMode: b.qty_mode === 'AUTO' ? 'AUTO' : 'MAN', qty: Number(b.qty ?? 0), capital: Number(b.capital ?? this.config.num('manual.default_capital')),
      limit: b.limit ? parsePx(text(b.limit)) : null, targetPct: typeof b.target_pct === 'number' ? b.target_pct : null, targetGain: typeof b.target_gain === 'number' ? b.target_gain : null,
    }
    const result = runPreflight(input, ctx)
    const r = result.resolved
    const token = `pf_${hash32(`${JSON.stringify(b)}${String(this.market.now)}${String(++this.tokenSeq)}`).toString(36)}`
    const ttlMs = this.config.num('manual.preflight_token_ttl_s') * 1000
    this.tokens.set(token, { params: JSON.stringify({ contract, qty: r.qty, limit: b.limit ?? null, venue }), exp: this.market.now + ttlMs })
    const dec = (v: number | null): string | null => (v === null ? null : fmtPx(v))
    return this.ok({
      token, expires_in_ms: ttlMs, checks: result.checks, blocked: result.blocked, can_submit: result.canSubmit, warnings: ['Manual orders go to the broker even when Dry Run is on'],
      cost: fmtPx(r.cost), bid: fmtPx(ctx.bid), ask: fmtPx(ctx.ask), mid: fmtPx(ctx.mid), tick: fmtPx(result.tick),
      resolved: { qty: r.qty, price: fmtPx(r.price), cost: fmtPx(r.cost), one_contract: fmtPx(r.oneContract), left_over: dec(r.leftOver), capped: r.capped, target_px: dec(r.targetPx), target_gain: dec(r.targetGain), max_loss: fmtPx(r.cost) },
    })
  }
  /** A wealth withdrawal, adjustment, repair or reset: owner commands with a mandatory reason and guards (REQ-WM-007). */
  private wealthOwnerAction(kind: string, b: Record<string, unknown>): CommandResult {
    const r = applyOwnerAction(this.wealth, { plan: String(b.plan), kind, reason: b.reason, amount: b.amount, key: `owner:${kind}:${String(this.journal.records.length)}`, ts: this.market.now })
    return r.ok ? this.ok({ posted: r.posted }) : this.no(r.status, r.code, r.message, r.evidence)
  }
  /** The trade with this displayed reference (T-XXXXXX), from any account. */
  tradeByRef(ref: string): { trade: Trade; account: AccountAuthority } | null {
    for (const account of this.allAccounts()) for (const trade of account.trades.values()) if (trade.ref === ref) return { trade, account }
    return null
  }
  tradeById(id: string): Trade | null {
    for (const account of this.allAccounts()) { const trade = account.trades.get(id); if (trade) return trade }
    return null
  }
  configReceipt(ref: string): ConfigReceiptView | null {
    const found = this.tradeByRef(ref)
    if (!found) return null
    const { trade, account } = found
    const buys = account.lots.filter((l) => l.tradeId === trade.id && l.qty > 0)
    const qty = buys.reduce((n, l) => n + l.qty, 0)
    const vwap = qty ? fmtPx(Math.round(buys.reduce((n, l) => n + l.cost * l.qty, 0) / qty)) : null
    const decision = this.decisions.find((d) => d.decisionId === trade.decisionId) ?? null
    return buildConfigReceipt(trade, decision, this.timeline(trade.id), vwap)
  }
  /**
   * The Portfolio page's figures (REQ-UI-032, REQ-UI-009). The trade log and the statistics hold single-leg
   * trades only; spreads are one summary line. The growth curve is the whole account, spreads included.
   */
  portfolioView() {
    const closedOf = (structure: 'SINGLE' | 'SPREAD'): ReceiptView[] => {
      const latest = new Map<string, ReceiptView>()
      for (const r of this.receiptsView(structure)) {
        if (r.book === 'DRY' || r.status === 'PROVISIONAL') continue
        const kept = latest.get(r.receiptId)
        if (!kept || kept.revision < r.revision) latest.set(r.receiptId, r)
      }
      return [...latest.values()].sort((a, b) => a.lastExitTs - b.lastExitTs)
    }
    const closed = closedOf('SINGLE'), spreads = closedOf('SPREAD')
    const nets = closed.map((r) => parsePx(r.net))
    const wins = nets.filter((n) => n > 0), losses = nets.filter((n) => n < 0)
    const sum = (xs: number[]) => xs.reduce((s, x) => s + x, 0)
    const seed = toPx(this.wealth.ladders[this.wealth.active]?.[0]?.start ?? 0)
    let equity = seed
    const growth = [...closed, ...spreads].sort((a, b) => a.lastExitTs - b.lastExitTs).map((r) => { equity += parsePx(r.net); return { t: r.lastExitTs, v: equity / 1e6 } })
    return {
      closed, seed: seed / 1e6, growth,
      spreads: { open: this.spreadsView().filter((x) => x.state === 'OPEN' || x.state === 'EXITING').length, closed: spreads.length, net: fmtPx(sum(spreads.map((r) => parsePx(r.net)))) },
      stats: {
        trades: closed.length, wins: wins.length, losses: losses.length, flat: nets.length - wins.length - losses.length,
        winRate: closed.length ? (wins.length / closed.length) * 100 : null,
        profitFactor: losses.length ? sum(wins) / -sum(losses) : null,
        avgWin: wins.length ? fmtPx(Math.round(sum(wins) / wins.length)) : null, avgLoss: losses.length ? fmtPx(Math.round(sum(losses) / losses.length)) : null,
        total: fmtPx(sum(nets)),
      },
    }
  }
  // ── topic publication: snapshot then sequenced deltas (REQ-API-004) ─────
  onEmit(fn: Emit) { this.emitFns.push(fn) }

  private compute(topic: string): { list: boolean; key?: (x: never) => string; data: unknown } {
    const [base, a, b] = topic.split(':') as [string, string?, string?]
    switch (base) {
      case 'mode': return { list: false, data: this.modeView() }
      case 'system': return { list: false, data: { now: this.market.now, startMs: this.startMs, focus: this.focus, speed: this.speed, paused: this.paused, scenario: this.scenario, scenarioTitle: SCENARIOS[this.scenario]?.title ?? '', source: this.mode.source, platform: this.mode.platform } }
      case 'quotes': return { list: true, key: (x: QuoteView) => x.symbol, data: this.quotesView() }
      case 'chain': return { list: false, data: this.chainView(a ?? this.focus) }
      case 'bars': return { list: false, data: this.barsView(topic.slice(5, topic.lastIndexOf(':')), topic.slice(topic.lastIndexOf(':') + 1)) }
      case 'orders': return { list: true, key: (x: OrderView) => x.orderId, data: this.ordersView() }
      case 'positions': return { list: true, key: (x: PositionView) => `${x.exposureKey}|${x.tradeId}`, data: this.positionsView() }
      case 'spreads': return { list: true, key: (x: SpreadView) => x.tradeId, data: this.spreadsView() }
      case 'receipts': return { list: true, key: (x: ReceiptView) => `${x.receiptId}:${x.revision}`, data: this.receiptsView('SINGLE') }
      case 'spread_receipts': return { list: true, key: (x: ReceiptView) => `${x.receiptId}:${x.revision}`, data: this.receiptsView('SPREAD') }
      case 'decisions': return { list: true, key: (x: DecisionView) => x.decisionId, data: this.decisions }
      case 'tape': return { list: true, key: (x: { decisionId: string }) => x.decisionId, data: this.tape }
      case 'scanners': return { list: true, key: (x: ScannerView) => x.id, data: this.scannersView() }
      case 'wealth': return { list: true, key: (x: { plan: string }) => x.plan, data: Object.keys(this.wealth.ladders).map((p) => this.wealth.view(p)) }
      case 'alerts': return { list: true, key: (x: AlertView) => x.alertId, data: this.alerts.alerts.slice(0, 120) }
      case 'venues': return { list: true, key: (x: VenueView) => x.venue, data: this.venuesView() }
      case 'health': return { list: false, data: this.healthView() }
      case 'intel': return { list: false, data: this.intelView(a ?? this.focus) }
      case 'config': return { list: true, key: (x: ConfigSectionView) => x.sectionKey, data: this.configView() }
      case 'portfolio': return { list: false, data: this.portfolioView() }
      case 'events': return { list: true, key: (x: { seq: number }) => String(x.seq), data: this.journal.records.slice(-150).reverse().map((r) => ({ seq: r.seq, ts: r.ts, stream: r.stream, type: r.type, trade: r.correlation, text: describe(r.type, r.payload) })) }
      default: void b; return { list: false, data: null }
    }
  }

  subscribe(topic: string): Envelope {
    this.subs.add(topic)
    const c = this.compute(topic)
    const st: TopicState = { seq: (this.topics.get(topic)?.seq ?? 0) + 1, last: null }
    if (c.list) st.last = new Map((c.data as never[]).map((x) => [c.key!(x), JSON.stringify(x)]))
    else st.last = JSON.stringify(c.data)
    this.topics.set(topic, st)
    return { v: 1, topic, kind: 'snapshot', seq: st.seq, ts_ns: this.market.now * 1e6, data: c.data }
  }
  unsubscribe(topic: string) { this.subs.delete(topic) }

  publish() {
    for (const topic of this.subs) {
      const st = this.topics.get(topic)
      if (!st) continue
      const c = this.compute(topic)
      let data: unknown
      if (c.list) {
        const prev = st.last as Map<string, string>
        const next = new Map<string, string>()
        const upsert: unknown[] = []
        for (const x of c.data as never[]) { const k = c.key!(x), j = JSON.stringify(x); next.set(k, j); if (prev.get(k) !== j) upsert.push(x) }
        const remove = [...prev.keys()].filter((k) => !next.has(k))
        if (!upsert.length && !remove.length) continue
        st.last = next
        data = { upsert, remove, order: [...next.keys()] }
      } else {
        const j = JSON.stringify(c.data)
        if (j === st.last) continue
        st.last = j
        data = { replace: c.data }
      }
      st.seq++
      const env: Envelope = { v: 1, topic, kind: 'delta', seq: st.seq, ts_ns: this.market.now * 1e6, data }
      for (const f of this.emitFns) f(env)
    }
  }

  // ── helpers used by scenarios and the rich seed ──────────────────────────
  contract(sym: string, strike: number, right: 'C' | 'P') { return contractFor(instrument(sym), EXPIRY, toPx(strike), right) }
  /** Strike whose |delta| is nearest `delta` on `right`. */
  byDelta(sym: string, right: 'C' | 'P', delta: number): OptState {
    const u = this.market.underlying(sym)!
    return [...u.opts.values()].filter((o) => o.right === right).sort((a, b) => Math.abs(Math.abs(a.delta) - delta) - Math.abs(Math.abs(b.delta) - delta))[0]!
  }
  manualBuy(sym: string, right: 'C' | 'P', delta: number, qty: number, opts: { venue?: string; trg?: boolean; target?: number; atAsk?: boolean } = {}) {
    const o = this.byDelta(sym, right, delta)
    return this.account(opts.venue ?? this.executionVenue)!.placeEntry({ contract: o.contract, qty, limit: opts.atAsk === false ? o.bid : o.ask, type: 'LMT', origin: 'MANUAL', strategy: 'manual', trg: opts.trg ?? true, targetPct: opts.target ?? 0.25 })
  }
  autoBuy(sym: string, right: 'C' | 'P', delta: number, qty: number, opts: { shield?: 'RAPID' | 'DAY'; target?: number; lane?: string; limitAt?: 'bid' | 'ask' } = {}) {
    const o = this.byDelta(sym, right, delta)
    const book: Book = this.mode.dryRun[this.mode.environment] ? 'DRY' : 'PAPER'
    const acct = book === 'DRY' ? this.dry : this.accounts.get(this.executionVenue)!
    return acct.placeEntry({ contract: o.contract, qty, limit: opts.limitAt === 'bid' ? o.bid : o.ask, type: 'LMT', origin: 'STRATEGY', strategy: opts.lane ?? 'spx_oss_2m', shield: opts.shield ?? 'DAY', targetPct: opts.target ?? 0.25 })
  }
  forceProtectFill(tradeId: string) {
    const a = this.ownerOfTrade(tradeId)!
    const t = a.trades.get(tradeId)!
    for (const o of a.liveProtect(t)) a.applyExecution({ id: `X${o.id}${o.filled}`, orderId: o.id, tradeId, contract: o.contract!, side: 'SELL', qty: o.qty - o.filled, px: o.limit!, ts: this.market.now })
  }
  findTrade(pred: (t: Trade) => boolean) { for (const a of this.allAccounts()) for (const t of a.trades.values()) if (pred(t)) return { a, t }; return null }
  /** An iron condor at the mid net price, or `edge` above it: a credit above the market rests as a working order until the market comes to it. */
  ironCondor(sym: string, qty: number, venue = this.executionVenue, width = 5, edge: Px = 0) {
    const u = this.market.underlying(sym)!
    const step = Number(fmtPx(u.inst.strikeStep, 6))
    const sp = this.byDelta(sym, 'P', 0.15).strike, sc = this.byDelta(sym, 'C', 0.15).strike
    const w = Math.max(width, step)
    const legs = [
      { contract: this.contract(sym, sp, 'P'), side: 'SELL' as const, ratio: 1 }, { contract: this.contract(sym, sp - w, 'P'), side: 'BUY' as const, ratio: 1 },
      { contract: this.contract(sym, sc, 'C'), side: 'SELL' as const, ratio: 1 }, { contract: this.contract(sym, sc + w, 'C'), side: 'BUY' as const, ratio: 1 },
    ]
    const net = Math.abs(legs.reduce((s, l) => s + (l.side === 'SELL' ? 1 : -1) * this.market.quote(l.contract)!.mid, 0))
    return this.account(venue)!.placeSpread({ legs, qty, netLimit: roundToTick(u.inst, net + edge, 'down'), credit: true, structure: 'IRON_CONDOR', width: toPx(w), strategy: 'manual_spread', origin: 'MANUAL' })
  }
  /** A credit spread at the mid net price, or `edge` above it (see `ironCondor`). */
  creditSpread(sym: string, right: 'C' | 'P', qty: number, venue = this.executionVenue, shape: { width?: number; edge?: Px } = {}) {
    const u = this.market.underlying(sym)!
    const step = Number(fmtPx(u.inst.strikeStep, 6))
    const w = Math.max(shape.width ?? 5, step)
    const edge = shape.edge ?? 0
    const short = this.byDelta(sym, right, 0.25).strike
    const long = right === 'P' ? short - w : short + w
    const legs = [{ contract: this.contract(sym, short, right), side: 'SELL' as const, ratio: 1 }, { contract: this.contract(sym, long, right), side: 'BUY' as const, ratio: 1 }]
    const net = Math.abs(legs.reduce((s, l) => s + (l.side === 'SELL' ? 1 : -1) * this.market.quote(l.contract)!.mid, 0))
    return this.account(venue)!.placeSpread({ legs, qty, netLimit: roundToTick(u.inst, net + edge, 'down'), credit: true, structure: 'CREDIT_SPREAD', width: toPx(w), strategy: 'manual_spread', origin: 'MANUAL' })
  }
  sessionOpen() { return SESSION_OPEN }
  pctOf = pctOf
}

/** A resolved spread as decimals on the wire. */
function spreadResolvedWire(r: SpreadResolved, width: Px) {
  const dec = (v: number | null): string | null => (v === null ? null : fmtPx(v))
  return {
    credit: r.credit, net: fmtPx(r.net), natural: fmtPx(r.natural), mid: fmtPx(r.mid), qty: r.qty, max_loss_unit: fmtPx(r.maxLossUnit), max_loss: fmtPx(r.maxLoss), max_profit: dec(r.maxProfit),
    breakevens: r.breakevens.map((x) => fmtPx(x)), take_profit_net: fmtPx(r.takeProfitNet), stop_loss_net: dec(r.stopLossNet), left_over: dec(r.leftOver), width: fmtPx(width), capped: r.capped,
    payoff: r.payoff.map((p) => ({ price: fmtPx(p.price), pnl: fmtPx(p.pnl) })),
  }
}
/** The proposed settings of a command: only text, numbers and yes-or-no values are kept. */
function configChanges(v: unknown): Record<string, string | number | boolean> {
  const out: Record<string, string | number | boolean> = {}
  if (typeof v !== 'object' || v === null) return out
  for (const [id, x] of Object.entries(v)) if (typeof x === 'string' || typeof x === 'number' || typeof x === 'boolean') out[id] = x
  return out
}
const pctText = (v: unknown, k: string): string => `${String(Math.round(((v as Record<string, number> | undefined)?.[k] ?? 0) * 100))}%`
function describe(type: string, p: Record<string, unknown>): string {
  const px = (v: unknown) => (typeof v === 'number' ? (v / 1e6).toFixed(2) : String(v ?? ''))
  switch (type) {
    case 'TradePlanned': return p.structure ? `Planned ${String(p.structure)} × ${String(p.qty)}` : `Planned ${String(p.qty)} ${String(p.contract)} · ${String(p.policy)} · shield ${String(p.shield ?? '—')}`
    case 'OrderCreated': return `Order ${String(p.role)} ${String(p.side)} ${String(p.qty)} ${p.type === 'MKT' ? 'MKT' : '@ ' + px(p.limit)} (intent journaled)`
    case 'OrderStateChanged': return `Order → ${String(p.state)}${p.reason ? ' · ' + String(p.reason) : ''}`
    case 'ExecutionConfirmed': return `Fill ${String(p.side)} ${String(p.qty)} @ ${px(p.px)} (${String(p.exec)})`
    case 'LedgerEntryPosted': return `Ledger ${String(p.kind)} balanced`
    case 'CommissionReported': return `Fees commission ${px(p.commission)} · exchange ${px(p.exchange)}`
    case 'TradeStateChanged': return `Trade → ${String(p.state)} · ${String(p.reason)}`
    case 'ShieldStateChanged': return `Shield ${String(p.rule)} → target ${px(p.px)} (price ${String(p.price_src)})`
    case 'StopLadder': return `Exit ladder ${String(p.step)}${p.px ? ' @ ' + px(p.px) : ''} ${String(p.reason ?? p.note ?? '')}`
    case 'ReceiptIssued': return `Receipt ${String(p.receipt)} v${String(p.revision)} ${String(p.status)} · net ${px(p.net)}`
    case 'BrokerPositionQueried': return 'Broker position = 0 (broker-zero evidence)'
    case 'DecisionRecorded': return `Decision ${String(p.outcome)}${p.reason ? ' · ' + String(p.reason) : ''}${p.vog ? ' · VOG ' + String(p.vog) : ''}`
    case 'WealthPosted': return `Wealth ${String(p.kind)} ${px(p.amount)} → ${String(p.plan)}`
    case 'PolicyChanged': return `Policy → ${String(p.policy)}`
    case 'ProtectionChanged': return `Protection target ${px(p.px)} · ${String(p.reason)}`
    case 'SpreadExitsChanged': return `Spread exits changed: take profit ${pctText(p.to, 'tp')}, stop loss ${pctText(p.to, 'sl')}`
    case 'SpreadPriceChanged': return `Spread order price ${px(p.from)} → ${px(p.to)}`
    case 'ModeChanged': return String(p.text ?? 'Mode changed')
    default: return type
  }
}

export { ET }
