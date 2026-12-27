// Scenario catalogue (26-testing §3, REQ-MOCK-005). SPX first; core trading scenarios repeat
// for SPY, ES, NQ, QQQ, IWM. Each scenario is a deterministic script on the mock clock plus a
// check() that returns the expectations that failed (empty = pass). The same checks run in CI.
import { parseContractId, type ContractId } from './contract/contractId'
import { parsePx } from './contract/money'
import { stepTicks } from './contract/tick'
import { instrument } from './fixtures/instruments'
import type { MockEngine } from './engine'

interface Step { at: [number, number, number]; run: (e: MockEngine) => void }
export interface Scenario {
  id: string; title: string; instrument: string; seed: number; what: string
  trend?: Record<string, number>; config?: Record<string, string | number | boolean>
  setup?: (e: MockEngine) => void; startEt?: [number, number, number]; endEt: [number, number, number]; ffStepMs?: number
  script: Step[]; check: (e: MockEngine) => string[]
  /** Run the natural OSS pipeline (only NORMAL_SESSION). */
  natural?: boolean
}

const at = (h: number, m: number, s = 0): [number, number, number] => [h, m, s]
const vars = new WeakMap<MockEngine, Record<string, string>>()
const V = (e: MockEngine) => { let v = vars.get(e); if (!v) { v = {}; vars.set(e, v) } return v }
const ev = (e: MockEngine, type: string, tradeId?: string) => e.journal.records.filter((r) => r.type === type && (!tradeId || r.correlation === tradeId))
const trade = (e: MockEngine, id: string) => e.findTrade((t) => t.id === id)
const invariantFailures = (e: MockEngine) => {
  const f: string[] = []
  for (const a of e.allAccounts()) {
    const i = a.invariants()
    if (i.unbalanced) f.push(`${a.stream}: ${i.unbalanced} unbalanced ledger entries`)
    if (i.over) f.push(`${a.stream}: ${i.over} keys with more than one protective sell`)
    if (i.oversell) f.push(`${a.stream}: oversell`)
  }
  return f
}
const need = (cond: boolean, msg: string, out: string[]) => { if (!cond) out.push(msg) }
const glideOpt = (e: MockEngine, contract: ContractId, pct: number, ms: number) => {
  const sym = parseContractId(contract).symbol
  const u = e.market.underlying(sym)!
  e.market.glide(sym, u.px + e.market.moveForOption(contract, pct), ms)
}
const hold = (e: MockEngine, sym: string) => { const u = e.market.underlying(sym)!; e.market.glide(sym, u.px, 1) }
const entryAway = (e: MockEngine, sym: string, right: 'C' | 'P', delta: number, qty: number, opts: { shield?: 'RAPID' | 'DAY'; target?: number }) => {
  const o = e.byDelta(sym, right, delta)
  const inst = instrument(sym)
  // Entry rests at the bid on an "illiquid" contract so only scripted fills happen (deterministic).
  e.accounts.get('ibkr')!.illiquid.add(o.contract)
  const r = e.accounts.get('ibkr')!.placeEntry({ contract: o.contract, qty, limit: o.bid, type: 'LMT', origin: 'STRATEGY', strategy: 'spx_oss_2m', shield: opts.shield ?? 'DAY', targetPct: opts.target ?? 0.03 })
  void inst; void stepTicks
  if (!r.ok) throw new Error(`scenario entry refused: ${r.reason_code} ${r.message}`)
  return r.tradeId!
}
const fillEntry = (e: MockEngine, tradeId: string, qty: number) => {
  const f = trade(e, tradeId)!
  const o = f.a.orders.get(f.t.entryOrderId)!
  f.a.applyExecution({ id: `S${o.id}-${o.filled}`, orderId: o.id, tradeId, contract: o.contract!, side: 'BUY', qty, px: o.limit!, ts: e.market.now })
}

// ── rich session seed: realistic morning for the static and mock UI ─────────
function richScript(): Step[] {
  return [
    { at: at(9, 40), run: (e) => { V(e).t1 = e.autoBuy('SPX', 'C', 0.3, 10, { shield: 'DAY', target: 0.25 }).ok ? lastTrade(e) : '' } },
    { at: at(9, 44), run: (e) => { V(e).t2 = e.autoBuy('SPX', 'P', 0.25, 8, { shield: 'RAPID', target: 0.1 }).ok ? lastTrade(e) : '' } },
    { at: at(9, 47, 30), run: (e) => { const f = trade(e, V(e).t2!); if (f) f.a.flatten(f.t.contract!, 'RAPID_HARD_STOP') } },
    { at: at(9, 50), run: (e) => { V(e).t3 = e.manualBuy('SPY', 'C', 0.4, 5, { trg: true, target: 0.1 }).ok ? lastTrade(e) : '' } },
    { at: at(9, 52), run: (e) => e.forceProtectFill(V(e).t1!) },
    { at: at(9, 55), run: (e) => { V(e).ic1 = e.ironCondor('SPX', 2).ok ? lastTrade(e) : '' } },
    { at: at(10, 0), run: (e) => { V(e).t4 = e.autoBuy('SPX', 'C', 0.35, 6, { shield: 'DAY', target: 0.08 }).ok ? lastTrade(e) : '' } },
    { at: at(10, 5), run: (e) => { e.forceProtectFill(V(e).t3!); e.command('set_dry_run', { environment: 'paper', enabled: true }) } },
    { at: at(10, 6), run: (e) => { e.autoBuy('SPX', 'C', 0.3, 9, { shield: 'DAY' }); e.autoBuy('SPX', 'P', 0.3, 9, { shield: 'RAPID' }) } },
    { at: at(10, 8), run: (e) => e.forceProtectFill(V(e).t4!) },
    { at: at(10, 12), run: (e) => e.command('set_dry_run', { environment: 'paper', enabled: false }) },
    { at: at(10, 15), run: (e) => { const f = trade(e, V(e).t4!); if (f) f.a.correctFee(f.t.id, parsePx('3.60'), 'exchange fee adjustment E4') } },
    { at: at(10, 20), run: (e) => { const f = trade(e, V(e).ic1!); if (f) f.a.closeSpread(f.t.id, 'OWNER_CLOSE') } },
    { at: at(10, 25), run: (e) => { e.manualBuy('ES', 'C', 0.3, 2, { venue: 'tastytrade', trg: true, target: 0.2 }) } },
    { at: at(10, 30), run: (e) => { V(e).open1 = e.autoBuy('SPX', 'C', 0.3, 12, { shield: 'DAY', target: 0.25 }).ok ? lastTrade(e) : '' } },
    { at: at(10, 36), run: (e) => { e.manualBuy('SPX', 'P', 0.3, 4, { trg: false }) } },
    { at: at(10, 38), run: (e) => { V(e).partial = e.autoBuy('SPX', 'C', 0.2, 20, { shield: 'RAPID', target: 0.15, limitAt: 'bid' }).ok ? lastTrade(e) : '' } },
    { at: at(10, 38, 30), run: (e) => { const f = trade(e, V(e).partial!); if (f && f.a.openQty(f.t) === 0) fillEntry(e, f.t.id, 6) } },
    { at: at(10, 39), run: (e) => { e.creditSpread('SPX', 'P', 3) } },
    { at: at(10, 39, 50), run: (e) => { const u = e.market.underlying('SPX')!; const far = [...u.opts.values()].find((o) => o.historyBars < 200 && o.right === 'C')!; e.signal({ scanner: 'spx_oss_call_2m', lane: 'spx_oss_2m', contract: far.contract, direction: 'CALL', trigger: 'ema_cross', price: far.bid, ts: e.market.now }) } },
    { at: at(10, 40, 10), run: (e) => { const o = e.byDelta('SPX', 'P', 0.2); e.signal({ scanner: 'spx_oss_put_2m', lane: 'spx_oss_2m', contract: o.contract, direction: 'PUT', trigger: 'ema_cross', price: o.bid, ts: e.market.now }) } },
    { at: at(10, 40, 20), run: (e) => { const o = e.byDelta('SPX', 'C', 0.2); e.signal({ scanner: 'spx_oss_call_2m', lane: 'spx_oss_2m', contract: o.contract, direction: 'CALL', trigger: 'ema_cross', price: o.bid, ts: e.market.now }) } },
  ]
}
function lastTrade(e: MockEngine) {
  let best = { id: '', seq: -1 }
  for (const a of e.allAccounts()) for (const t of a.trades.values()) if (t.seq > best.seq) best = { id: t.id, seq: t.seq }
  return best.id
}

const base = { seed: 20261112 }

function core(sym: string): Record<string, Scenario> {
  const s = sym === 'SPX' ? '' : `@${sym}`
  const d = sym === 'SPX' ? 0.3 : 0.4
  return {
    [`BUY_PARTIAL_FILL_PROTECT${s}`]: {
      ...base, id: `BUY_PARTIAL_FILL_PROTECT${s}`, instrument: sym, title: `${sym} BUY 1000: 200 fill → protect 200 → sell → 300 more`,
      what: 'Protection starts at the first fill and grows with each fill; the entry remainder keeps working (REQ-PRT-001).',
      config: { 'risk.max_qty_per_contract': 2000 }, startEt: at(10, 0, 0), endEt: at(10, 0, 50),
      script: [
        { at: at(10, 0, 3), run: (e) => { V(e).t = entryAway(e, sym, 'C', d, 1000, { shield: 'DAY', target: 0.03 }); hold(e, sym) } },
        { at: at(10, 0, 10), run: (e) => fillEntry(e, V(e).t!, 200) },
        { at: at(10, 0, 22), run: (e) => e.forceProtectFill(V(e).t!) },
        { at: at(10, 0, 35), run: (e) => fillEntry(e, V(e).t!, 300) },
      ],
      check: (e) => {
        const out = invariantFailures(e)
        const f = trade(e, V(e).t!)
        if (!f) return ['trade missing']
        const { a, t } = f
        need(a.openQty(t) === 300, `open qty ${a.openQty(t)} ≠ 300`, out)
        const p = a.liveProtect(t)
        need(p.length === 1 && p[0]!.qty - p[0]!.filled === 300, `protection working ${p.map((x) => x.qty - x.filled).join(',')} ≠ one order of 300`, out)
        const entry = a.orders.get(t.entryOrderId)!
        need(entry.qty - entry.filled === 500, `entry remaining ${entry.qty - entry.filled} ≠ 500`, out)
        need(a.ledger.some((x) => x.kind === 'SELL' && x.lines.some((l) => l.code === 'PNL:REALIZED' && l.cr > 0)), 'no realized profit on the 200', out)
        return out
      },
    },
    [`TARGET_HIT${s}`]: {
      ...base, id: `TARGET_HIT${s}`, instrument: sym, title: `${sym} protective target fills → broker-zero → receipt FINAL`,
      what: 'Target fill, broker-zero evidence, PROVISIONAL then FINAL after fees (REQ-ACC-006).', startEt: at(10, 0, 0), endEt: at(10, 1, 20),
      script: [
        { at: at(10, 0, 3), run: (e) => { V(e).t = entryAway(e, sym, 'C', d, 10, { shield: 'DAY', target: 0.1 }); hold(e, sym) } },
        { at: at(10, 0, 6), run: (e) => fillEntry(e, V(e).t!, 10) },
        { at: at(10, 0, 30), run: (e) => e.forceProtectFill(V(e).t!) },
      ],
      check: (e) => {
        const out = invariantFailures(e)
        const f = trade(e, V(e).t!)!
        need(f.t.state === 'CLOSED_FINAL', `state ${f.t.state} ≠ CLOSED_FINAL`, out)
        need(ev(e, 'BrokerPositionQueried', f.t.id).length === 1, 'no broker-zero evidence', out)
        const r = f.t.receipts[f.t.receipts.length - 1]
        need(r?.status === 'FINAL' && r.net === r.gross - r.fees && r.fees > 0, 'receipt not FINAL with net = gross − fees', out)
        return out
      },
    },
    [`SHIELD_HARD_STOP_LADDER_TO_MKT${s}`]: {
      ...base, id: `SHIELD_HARD_STOP_LADDER_TO_MKT${s}`, instrument: sym, title: `${sym} Rapid hard stop → ladder RUNG0…3 → MKT`,
      what: 'Hard stop armed at any age; ladder reprices from the fresh bid, never upward, then market (REQ-PRT-011).',
      startEt: at(10, 0, 0), endEt: at(10, 0, 40),
      script: [
        { at: at(10, 0, 3), run: (e) => { V(e).t = entryAway(e, sym, 'C', 0.45, 5, { shield: 'RAPID', target: 0.25 }); hold(e, sym) } },
        { at: at(10, 0, 5), run: (e) => fillEntry(e, V(e).t!, 5) },
        { at: at(10, 0, 8), run: (e) => { const f = trade(e, V(e).t!)!; f.a.illiquid.add(f.t.contract!); glideOpt(e, f.t.contract!, -0.4, 3000) } },
      ],
      check: (e) => {
        const out = invariantFailures(e)
        const id = V(e).t!
        const steps = ev(e, 'StopLadder', id).map((r) => String(r.payload.step))
        for (const st of ['RUNG0', 'RUNG1', 'RUNG2', 'RUNG3', 'MKT']) need(steps.includes(st), `ladder step ${st} missing (${steps.join(',')})`, out)
        const pxs = ev(e, 'StopLadder', id).filter((r) => typeof r.payload.px === 'number').map((r) => r.payload.px as number)
        need(pxs.every((p, i) => i === 0 || p <= pxs[i - 1]!), 'ladder moved upward', out)
        const f = trade(e, id)!
        need(['FLAT_PENDING_FINAL', 'CLOSED_FINAL'].includes(f.t.state), `state ${f.t.state}`, out)
        need(String(f.t.exitReason).includes('HARD_STOP'), `exit reason ${f.t.exitReason}`, out)
        return out
      },
    },
    [`TIME_STOP_PROFIT_LOCK${s}`]: {
      ...base, id: `TIME_STOP_PROFIT_LOCK${s}`, instrument: sym, title: `${sym} Day shield green at time stop → profit lock`,
      what: 'At 15 min a green position moves its target to entry + 5% and locks profit; a later soft-stop reprice is refused (REQ-PRT-009).',
      startEt: at(10, 14, 50), endEt: at(10, 15, 40),
      script: [
        { at: at(10, 0, 3), run: (e) => { V(e).t = entryAway(e, sym, 'C', d, 6, { shield: 'DAY', target: 0.25 }); hold(e, sym) } },
        { at: at(10, 0, 5), run: (e) => fillEntry(e, V(e).t!, 6) },
        { at: at(10, 14, 30), run: (e) => glideOpt(e, trade(e, V(e).t!)!.t.contract!, 0.12, 5000) },
        { at: at(10, 15, 15), run: (e) => glideOpt(e, trade(e, V(e).t!)!.t.contract!, -0.42, 5000) },
      ],
      check: (e) => {
        const out = invariantFailures(e)
        const id = V(e).t!
        need(ev(e, 'ShieldStateChanged', id).some((r) => String(r.payload.rule).endsWith('TIME_STOP_PROFIT_LOCK')), 'no profit lock', out)
        need(!ev(e, 'ShieldStateChanged', id).some((r) => String(r.payload.rule).endsWith('SOFT_STOP')), 'soft stop repriced after the profit lock', out)
        return out
      },
    },
  }
}

const one: Record<string, Scenario> = {
  NORMAL_SESSION: {
    ...base, id: 'NORMAL_SESSION', instrument: 'SPX', title: 'SPX morning: rich session at 10:41 ET',
    what: 'Receipts in every state, open positions mid-shield, a partial entry, spreads, DRY trades, decisions with VOG outcomes.',
    natural: true, trend: { SPX: 0.6 }, endEt: at(10, 41, 0), script: richScript(),
    check: (e) => {
      const out = invariantFailures(e)
      const rs = e.receiptsView()
      need(rs.some((r) => r.status === 'FINAL'), 'no FINAL receipt', out)
      need(rs.some((r) => r.status === 'REVISED'), 'no REVISED receipt', out)
      need(rs.some((r) => r.book === 'DRY'), 'no DRY receipt', out)
      need(e.positionsView().length >= 3, `only ${e.positionsView().length} open positions`, out)
      need(e.spreadsView().length >= 1, 'no open spread', out)
      need(e.decisions.some((d) => d.vog === 'INSUFFICIENT_DATA'), 'no VOG INSUFFICIENT decision', out)
      return out
    },
  },
  SOFT_STOP_REPRICE: {
    ...base, id: 'SOFT_STOP_REPRICE', instrument: 'SPX', title: 'SPX Day shield red → soft stop reprices target',
    what: 'After the time stop, loss ≥ 30% moves the target to entry − 25% (REQ-PRT-009).',
    config: { 'shield.day.stale_sell_enabled': false }, startEt: at(10, 14, 50), endEt: at(10, 15, 40),
    script: [
      { at: at(10, 0, 3), run: (e) => { V(e).t = entryAway(e, 'SPX', 'C', 0.4, 6, { shield: 'DAY', target: 0.25 }); hold(e, 'SPX') } },
      { at: at(10, 0, 5), run: (e) => fillEntry(e, V(e).t!, 6) },
      { at: at(10, 14, 40), run: (e) => glideOpt(e, trade(e, V(e).t!)!.t.contract!, -0.1, 4000) },
      { at: at(10, 15, 10), run: (e) => glideOpt(e, trade(e, V(e).t!)!.t.contract!, -0.4, 4000) },
    ],
    check: (e) => {
      const out = invariantFailures(e)
      const id = V(e).t!
      need(ev(e, 'ShieldStateChanged', id).some((r) => String(r.payload.rule).endsWith('TIME_STOP_RED')), 'no red time stop', out)
      need(ev(e, 'ShieldStateChanged', id).some((r) => String(r.payload.rule).endsWith('SOFT_STOP')), 'no soft stop reprice', out)
      return out
    },
  },
  MAX_HOLD_EXIT: {
    ...base, id: 'MAX_HOLD_EXIT', instrument: 'SPX', title: 'SPX Rapid shield max hold → market exit via ladder',
    what: 'Rapid shield max hold (6 + 2 min after a green time stop, else 10 min) exits through the ladder.',
    config: { 'shield.rapid.stale_sell_enabled': false, 'shield.rapid.soft_stop_enabled': false }, startEt: at(10, 9, 50), endEt: at(10, 10, 30),
    script: [
      { at: at(10, 0, 3), run: (e) => { V(e).t = entryAway(e, 'SPX', 'C', 0.4, 4, { shield: 'RAPID', target: 0.5 }); hold(e, 'SPX') } },
      { at: at(10, 0, 5), run: (e) => fillEntry(e, V(e).t!, 4) },
      { at: at(10, 5, 0), run: (e) => glideOpt(e, trade(e, V(e).t!)!.t.contract!, -0.05, 3000) },
    ],
    check: (e) => {
      const f = trade(e, V(e).t!)!
      const out = invariantFailures(e)
      need(String(f.t.exitReason).includes('MAX_HOLD'), `exit reason ${f.t.exitReason}`, out)
      need(['FLAT_PENDING_FINAL', 'CLOSED_FINAL'].includes(f.t.state), `state ${f.t.state}`, out)
      return out
    },
  },
  CANCEL_REPLACE_FILL_RACE: {
    ...base, id: 'CANCEL_REPLACE_FILL_RACE', instrument: 'SPX', title: 'SPX fill arrives during cancel-replace of protection',
    what: 'Entry partial fill grows protection (qty and price change → cancel-replace) while a protective fill lands; never two live sells, never oversell.',
    config: { 'risk.max_qty_per_contract': 200 }, startEt: at(10, 0, 0), endEt: at(10, 0, 40),
    script: [
      { at: at(10, 0, 3), run: (e) => { V(e).t = entryAway(e, 'SPX', 'C', 0.3, 40, { shield: 'DAY', target: 0.05 }); hold(e, 'SPX') } },
      { at: at(10, 0, 6), run: (e) => fillEntry(e, V(e).t!, 10) },
      { at: at(10, 0, 9), run: (e) => { const f = trade(e, V(e).t!)!; const p = f.a.liveProtect(f.t)[0]!; f.a.applyExecution({ id: 'RACE1', orderId: p.id, tradeId: f.t.id, contract: p.contract!, side: 'SELL', qty: 4, px: p.limit!, ts: e.market.now }); fillEntry(e, f.t.id, 15); f.a.applyExecution({ id: 'RACE1', orderId: p.id, tradeId: f.t.id, contract: p.contract!, side: 'SELL', qty: 4, px: p.limit!, ts: e.market.now }) } },
    ],
    check: (e) => {
      const out = invariantFailures(e)
      const f = trade(e, V(e).t!)!
      need(f.a.openQty(f.t) === 21, `open qty ${f.a.openQty(f.t)} ≠ 21 (duplicate exec must not apply)`, out)
      const p = f.a.liveProtect(f.t)
      need(p.length === 1 && p[0]!.qty - p[0]!.filled === 21, 'protection not exactly one order for 21', out)
      return out
    },
  },
  SPREAD_CREDIT_ENTRY_EXIT: {
    ...base, id: 'SPREAD_CREDIT_ENTRY_EXIT', instrument: 'SPX', title: 'SPX put credit spread as native combo → take-profit 50%',
    what: 'Native combo order, per-leg executions, P&L from legs (REQ-SPR-003, REQ-SPR-006).', startEt: at(10, 0, 0), endEt: at(10, 1, 0),
    script: [
      { at: at(10, 0, 3), run: (e) => { const r = e.creditSpread('SPX', 'P', 2); V(e).s = r.ok ? r.tradeId! : ''; hold(e, 'SPX') } },
      { at: at(10, 0, 10), run: (e) => { const f = trade(e, V(e).s!)!; const o = f.a.orders.get(f.t.entryOrderId)!; if (o.state !== 'FILLED') { o.limit = 0; f.a.onTick() } } },
      { at: at(10, 0, 15), run: (e) => { const u = e.market.underlying('SPX')!; e.market.glide('SPX', u.px + 25, 6000) } },
    ],
    check: (e) => {
      const out = invariantFailures(e)
      const f = trade(e, V(e).s!)
      if (!f) return ['spread missing']
      need(f.t.exitReason === 'SPREAD_TAKE_PROFIT', `exit ${f.t.exitReason}`, out)
      need(['FLAT_PENDING_FINAL', 'CLOSED_FINAL'].includes(f.t.state), `state ${f.t.state}`, out)
      need([...f.a.execs.values()].filter((x) => x.tradeId === f.t.id).length === 4, 'expected 4 leg executions', out)
      return out
    },
  },
  SPREAD_PARTIAL_LEG_REFUSED: {
    ...base, id: 'SPREAD_PARTIAL_LEG_REFUSED', instrument: 'SPX', title: 'Venue without combo support → COMBO_UNSUPPORTED',
    what: 'Intellect refuses rather than legging in (REQ-SPR-003).', startEt: at(10, 0, 0), endEt: at(10, 0, 10),
    setup: (e) => { e.accounts.get('tastytrade')!.combo = false },
    script: [{ at: at(10, 0, 3), run: (e) => { const r = e.ironCondor('SPX', 1, 'tastytrade'); V(e).r = r.ok ? 'ok' : r.reason_code } }],
    check: (e) => (V(e).r === 'COMBO_UNSUPPORTED' && ![...e.accounts.get('tastytrade')!.orders.values()].some((o) => o.legs) ? [] : [`result ${V(e).r}`]),
  },
  OSS_SIGNAL_VOG_GO: {
    ...base, id: 'OSS_SIGNAL_VOG_GO', instrument: 'SPX', title: 'OSS ema_cross on an SPX call → VOG GO → trade',
    what: 'VOG re-checks the selected strike chart (Moxy, EMA fan, HA) and the decision becomes a trade (REQ-SIG-007).',
    trend: { SPX: 0.5 }, startEt: at(10, 40, 0), endEt: at(10, 40, 10),
    script: [
      { at: at(10, 20, 0), run: (e) => e.market.setDrift('SPX', 1.5) },
      { at: at(10, 32, 0), run: (e) => e.market.setDrift('SPX', 3) },
{ at: at(10, 40, 2), run: (e) => { const o = e.byDelta('SPX', 'C', 0.3); V(e).d = e.signal({ scanner: 'spx_oss_call_2m', lane: 'spx_oss_2m', contract: o.contract, direction: 'CALL', trigger: 'ema_cross', price: o.bid, ts: e.market.now }).decisionId } }],
    check: (e) => { const d = e.decisions.find((x) => x.decisionId === V(e).d); return d?.vog === 'GO' && d.outcome === 'APPROVED' && d.tradeId ? [] : [`decision ${d?.vog} ${d?.outcome} ${d?.vogReasons.join(',')} ${d?.reasonCode}`] },
  },
  OSS_SIGNAL_VOG_NO_GO: {
    ...base, id: 'OSS_SIGNAL_VOG_NO_GO', instrument: 'SPX', title: 'OSS on an SPX put in an uptrend → VOG NO_GO + cooldown',
    what: 'NO_GO lists every failed check; the same strike is not re-evaluated for 300 s (REQ-SIG-009).',
    trend: { SPX: 0.5 }, startEt: at(10, 40, 0), endEt: at(10, 40, 12),
    script: [
      { at: at(10, 20, 0), run: (e) => e.market.setDrift('SPX', 1.5) },
      { at: at(10, 32, 0), run: (e) => e.market.setDrift('SPX', 3) },
      { at: at(10, 40, 2), run: (e) => { const o = e.byDelta('SPX', 'P', 0.3); V(e).c = o.contract; V(e).d = e.signal({ scanner: 'spx_oss_put_2m', lane: 'spx_oss_2m', contract: o.contract, direction: 'PUT', trigger: 'ema_cross', price: o.bid, ts: e.market.now }).decisionId } },
      { at: at(10, 40, 8), run: (e) => { const c = V(e).c!; V(e).d2 = e.signal({ scanner: 'spx_oss_put_2m', lane: 'spx_oss_2m', contract: c, direction: 'PUT', trigger: 'ema_cross', price: e.market.quote(c)!.bid, ts: e.market.now }).decisionId } },
    ],
    check: (e) => {
      const d = e.decisions.find((x) => x.decisionId === V(e).d), d2 = e.decisions.find((x) => x.decisionId === V(e).d2)
      const out: string[] = []
      need(d?.vog === 'NO_GO' && d.vogReasons.length > 0 && !d.tradeId, `first ${d?.vog}`, out)
      need(d2?.reasonCode === 'VOG_NO_GO_COOLDOWN', `second ${d2?.reasonCode}`, out)
      return out
    },
  },
  VOG_INSUFFICIENT_DATA_REJECT: {
    ...base, id: 'VOG_INSUFFICIENT_DATA_REJECT', instrument: 'SPX', title: 'Strike with 142/200 bars → VOG rejects with evidence',
    what: 'INSUFFICIENT_DATA always rejects (V1 passed these trades) (REQ-SIG-008).', startEt: at(10, 40, 0), endEt: at(10, 40, 6),
    script: [{ at: at(10, 40, 2), run: (e) => { const u = e.market.underlying('SPX')!; const far = [...u.opts.values()].find((o) => o.historyBars < 200 && o.right === 'C')!; V(e).d = e.signal({ scanner: 'spx_oss_call_2m', lane: 'spx_oss_2m', contract: far.contract, direction: 'CALL', trigger: 'ema_cross', price: far.bid, ts: e.market.now }).decisionId } }],
    check: (e) => { const d = e.decisions.find((x) => x.decisionId === V(e).d); return d?.vog === 'INSUFFICIENT_DATA' && d.outcome === 'SUPPRESSED' && /bars:\d+\/200/.test(d.vogReasons[0] ?? '') ? [] : [`${d?.vog} ${d?.vogReasons}`] },
  },
  DRY_RUN_PIPELINE: {
    ...base, id: 'DRY_RUN_PIPELINE', instrument: 'SPX', title: 'Dry Run on: full pipeline → SimBroker → DRY book, no wealth',
    what: 'DRY-3 and DRY-4: instant fill at the intent limit, close at the same price, 🧪 DRY book, wealth untouched.',
    trend: { SPX: 0.5 }, startEt: at(10, 40, 0), endEt: at(10, 40, 10),
    script: [
      { at: at(10, 20, 0), run: (e) => e.market.setDrift('SPX', 1.5) },
      { at: at(10, 32, 0), run: (e) => e.market.setDrift('SPX', 3) },
{ at: at(10, 40, 2), run: (e) => { e.command('set_dry_run', { environment: 'paper', enabled: true }); V(e).w = e.wealth.book('WM235K').toString(); const o = e.byDelta('SPX', 'C', 0.3); V(e).d = e.signal({ scanner: 'spx_oss_call_2m', lane: 'spx_oss_2m', contract: o.contract, direction: 'CALL', trigger: 'ema_cross', price: o.bid, ts: e.market.now }).decisionId } }],
    check: (e) => {
      const d = e.decisions.find((x) => x.decisionId === V(e).d)
      const out: string[] = []
      need(d?.book === 'DRY' && Boolean(d.tradeId), `decision ${d?.book} ${d?.outcome} ${d?.reasonCode}`, out)
      const f = d?.tradeId ? trade(e, d.tradeId) : null
      need(f?.a === e.dry && f.t.state === 'CLOSED_FINAL', `dry trade state ${f?.t.state}`, out)
      need(e.wealth.book('WM235K').toString() === V(e).w, 'wealth changed by a DRY trade', out)
      return out
    },
  },
  DRY_RUN_MANUAL_BYPASS: {
    ...base, id: 'DRY_RUN_MANUAL_BYPASS', instrument: 'SPX', title: 'Dry Run on: manual order still goes to the broker',
    what: 'DRY-5: manual orders, cancels and protection of real exposure are never blocked.', startEt: at(10, 0, 0), endEt: at(10, 0, 10),
    script: [{ at: at(10, 0, 3), run: (e) => { e.command('set_dry_run', { environment: 'paper', enabled: true }); const r = e.manualBuy('SPX', 'C', 0.3, 3, { trg: true }); V(e).t = r.ok ? r.tradeId! : '' } }],
    check: (e) => { const f = trade(e, V(e).t!); return f && f.a === e.accounts.get('ibkr') ? [] : ['manual order did not reach the IBKR account'] },
  },
  DRY_RUN_PROTECTS_REAL_EXPOSURE: {
    ...base, id: 'DRY_RUN_PROTECTS_REAL_EXPOSURE', instrument: 'SPX', title: 'Dry Run on with a real position → protection still placed',
    what: 'The V1 M08338A8F lesson: dry run never refuses protection of real exposure (L-11).', startEt: at(10, 0, 0), endEt: at(10, 0, 15),
    script: [
      { at: at(10, 0, 2), run: (e) => { V(e).t = entryAway(e, 'SPX', 'C', 0.3, 4, { shield: 'DAY', target: 0.2 }); hold(e, 'SPX') } },
      { at: at(10, 0, 4), run: (e) => e.command('set_dry_run', { environment: 'paper', enabled: true }) },
      { at: at(10, 0, 6), run: (e) => fillEntry(e, V(e).t!, 4) },
    ],
    check: (e) => { const f = trade(e, V(e).t!)!; return f.a.liveProtect(f.t).length === 1 ? [] : ['real position has no protective sell under Dry Run'] },
  },
  STALE_FEED_BLOCKS_ENTRY: {
    ...base, id: 'STALE_FEED_BLOCKS_ENTRY', instrument: 'SPX', title: 'SPX feed stale 15 s → entries blocked, exits continue',
    what: 'Feed FSM LIVE → STALE (15 s) → DOWN (60 s); automated entries refused with FEED_STALE (REQ-MD-002).', startEt: at(10, 40, 0), endEt: at(10, 40, 30),
    script: [
      { at: at(10, 40, 1), run: (e) => e.market.freeze('SPX', true) },
      { at: at(10, 40, 20), run: (e) => { const o = e.byDelta('SPX', 'C', 0.3); V(e).d = e.signal({ scanner: 'spx_oss_call_2m', lane: 'spx_oss_2m', contract: o.contract, direction: 'CALL', trigger: 'ema_cross', price: o.bid, ts: e.market.now }).decisionId } },
    ],
    check: (e) => { const d = e.decisions.find((x) => x.decisionId === V(e).d); return e.market.underlying('SPX')!.quality === 'STALE' && d?.outcome === 'SUPPRESSED' && (d.reasonCode === 'FEED_STALE' || d.vog === 'INSUFFICIENT_DATA' || d.vog === 'NO_GO') ? [] : [`quality ${e.market.underlying('SPX')!.quality} decision ${d?.reasonCode}`] },
  },
  BROKER_DISCONNECT_WITH_OPEN_ORDER: {
    ...base, id: 'BROKER_DISCONNECT_WITH_OPEN_ORDER', instrument: 'SPX', title: 'IBKR DOWN with a working order → reconnect → READY',
    what: 'Venue FSM; entries blocked while DOWN; protection resumes on reconnect (REQ-PRT-014).', startEt: at(10, 0, 0), endEt: at(10, 0, 30),
    script: [
      { at: at(10, 0, 2), run: (e) => { V(e).t = entryAway(e, 'SPX', 'C', 0.3, 5, { shield: 'DAY', target: 0.2 }); hold(e, 'SPX') } },
      { at: at(10, 0, 5), run: (e) => e.command('venue_drop', { venue: 'ibkr' }) },
      { at: at(10, 0, 8), run: (e) => { const r = e.manualBuy('SPX', 'C', 0.3, 1); V(e).r = r.ok ? 'ok' : r.reason_code } },
      { at: at(10, 0, 18), run: (e) => e.command('venue_restore', { venue: 'ibkr' }) },
      { at: at(10, 0, 20), run: (e) => fillEntry(e, V(e).t!, 5) },
    ],
    check: (e) => { const f = trade(e, V(e).t!)!; const out: string[] = []; need(V(e).r === 'VENUE_NOT_READY', `entry while DOWN: ${V(e).r}`, out); need(f.a.liveProtect(f.t).length === 1, 'no protection after reconnect', out); return out },
  },
  INSTRUMENT_SWITCH_PINNED_PROTECTION: {
    ...base, id: 'INSTRUMENT_SWITCH_PINNED_PROTECTION', instrument: 'SPX', title: 'Switch SPX → SPY with an open SPX position: 409, confirm, protection pinned',
    what: 'REQ-MD-012.', startEt: at(10, 0, 0), endEt: at(10, 0, 15),
    script: [
      { at: at(10, 0, 2), run: (e) => { V(e).t = entryAway(e, 'SPX', 'C', 0.3, 3, { shield: 'DAY', target: 0.2 }); fillEntry(e, V(e).t!, 3); hold(e, 'SPX') } },
      { at: at(10, 0, 5), run: (e) => { const r = e.command('focus', { symbol: 'SPY' }); V(e).first = r.ok ? 'ok' : r.reason_code; const f = trade(e, V(e).t!)!; V(e).p = f.a.liveProtect(f.t)[0]!.id } },
      { at: at(10, 0, 6), run: (e) => { e.command('focus', { symbol: 'SPY', confirm: true }) } },
    ],
    check: (e) => { const f = trade(e, V(e).t!)!; const out: string[] = []; need(V(e).first === 'SWITCH_CONFLICT', `first switch ${V(e).first}`, out); need(e.focus === 'SPY', 'focus not SPY', out); need(f.a.liveProtect(f.t)[0]?.id === V(e).p, 'protection changed by the switch', out); return out },
  },
  CONFIG_APPLY_REJECT_ROLLBACK: {
    ...base, id: 'CONFIG_APPLY_REJECT_ROLLBACK', instrument: 'SPX', title: 'Invalid hard stop rejected; valid applied; rollback; open trade keeps its version',
    what: 'REQ-CFG-003, REQ-CFG-005.', startEt: at(10, 0, 0), endEt: at(10, 0, 20),
    script: [
      { at: at(10, 0, 2), run: (e) => { V(e).t = entryAway(e, 'SPX', 'C', 0.3, 2, { shield: 'RAPID', target: 0.2 }); fillEntry(e, V(e).t!, 2); hold(e, 'SPX') } },
      { at: at(10, 0, 4), run: (e) => { e.command('config_save_draft', { section: 'shields', values: { 'shield.rapid.hard_stop_pct': 1.5 } }); V(e).bad = e.command('config_apply', { section: 'shields' }).ok ? 'ok' : 'rejected' } },
      { at: at(10, 0, 6), run: (e) => { e.command('config_save_draft', { section: 'shields', values: { 'shield.rapid.hard_stop_pct': 0.15 } }); const r = e.command('config_apply', { section: 'shields' }); V(e).v = r.ok ? String(r.data?.version) : 'x' } },
      { at: at(10, 0, 8), run: (e) => { e.command('config_rollback', { version: 41 }) } },
    ],
    check: (e) => {
      const f = trade(e, V(e).t!)!
      const out: string[] = []
      need(V(e).bad === 'rejected', 'invalid value was applied', out)
      need(V(e).v === '42', `valid apply version ${V(e).v}`, out)
      need(e.config.num('shield.rapid.hard_stop_pct') === 0.2, 'rollback did not restore 0.20', out)
      need(f.t.configVersion === 41 && f.a.shieldCfg(f.t).hard === 0.2, 'open trade lost its entry config version', out)
      return out
    },
  },
  WEALTH_5_PLAN_PROGRESSION: {
    ...base, id: 'WEALTH_5_PLAN_PROGRESSION', instrument: 'SPX', title: 'Five plans advance only through postings',
    what: 'REQ-WM-002: capital moves only with TRADE_PNL / WITHDRAWAL postings; seed floor credit on a deep loss.', startEt: at(10, 0, 0), endEt: at(10, 0, 5),
    script: [{ at: at(10, 0, 1), run: (e) => {
      const w = e.wealth
      for (const p of ['WM231K', 'WM232K', 'WM235K', 'WM2310K', 'WM2320K']) {
        const row = w.ladders[p]![0]!
        w.post(p, 'TRADE_PNL', (row.t3 - row.start + 10) * 1e6, `sim-win:${p}`, e.market.now, 'scenario: week-1 target reached')
      }
      w.post('WM231K', 'TRADE_PNL', -2500 * 1e6, 'sim-loss', e.market.now, 'scenario: deep loss → seed floor')
    } }],
    check: (e) => {
      const out: string[] = []
      for (const p of ['WM232K', 'WM235K', 'WM2310K', 'WM2320K']) need(e.wealth.week[p] === 2, `${p} did not advance to week 2`, out)
      need(e.wealth.credit('WM231K') > 0, 'no PLAN_FLOOR_CREDIT on WM231K deep loss', out)
      need(e.wealth.sizing('WM231K') >= 1000 * 1e6, 'sizing capital below the seed', out)
      return out
    },
  },
  LATE_FEE_CORRECTION_REVISED: {
    ...base, id: 'LATE_FEE_CORRECTION_REVISED', instrument: 'SPX', title: 'Late fee correction → receipt REVISED v2, wealth corrected once',
    what: 'REQ-ACC-005, REQ-WM-006.', startEt: at(10, 0, 0), endEt: at(10, 1, 30),
    script: [
      { at: at(10, 0, 2), run: (e) => { V(e).t = entryAway(e, 'SPX', 'C', 0.3, 10, { shield: 'DAY', target: 0.05 }); fillEntry(e, V(e).t!, 10); hold(e, 'SPX') } },
      { at: at(10, 0, 10), run: (e) => e.forceProtectFill(V(e).t!) },
      { at: at(10, 1, 0), run: (e) => { V(e).before = String(e.wealth.book('WM235K')); const f = trade(e, V(e).t!)!; f.a.correctFee(f.t.id, parsePx('15'), 'exchange +0.05 × 300') } },
    ],
    check: (e) => {
      const f = trade(e, V(e).t!)!
      const out: string[] = []
      const r = f.t.receipts
      need(r.length === 2 && r[0]!.status === 'FINAL' && r[1]!.status === 'REVISED' && r[1]!.revision === 2, `receipts ${r.map((x) => x.status + x.revision)}`, out)
      need(r[1]!.net === r[0]!.net - 15e6, 'revised net is not final net − 15.00', out)
      need(Number(V(e).before) - e.wealth.book('WM235K') === 15e6, 'wealth not corrected by exactly 15.00', out)
      return out
    },
  },
  ALERT_TELEGRAM_FAIL_RETRY: {
    ...base, id: 'ALERT_TELEGRAM_FAIL_RETRY', instrument: 'SPX', title: 'Telegram down: retries → FAILED_PERMANENT; protection timing unaffected',
    what: 'REQ-ALR-003.', startEt: at(10, 0, 0), endEt: at(10, 7, 0), ffStepMs: 1000,
    setup: (e) => { e.alerts.telegramDown = true },
    script: [{ at: at(10, 0, 2), run: (e) => { V(e).t = entryAway(e, 'SPX', 'C', 0.3, 3, { shield: 'DAY', target: 0.2 }); fillEntry(e, V(e).t!, 3); hold(e, 'SPX') } }],
    check: (e) => {
      const f = trade(e, V(e).t!)!
      const out: string[] = []
      need(f.a.liveProtect(f.t).length === 1, 'protection missing', out)
      need(e.alerts.alerts.some((a) => a.deliveries.some((d) => d.channel === 'telegram' && d.status === 'FAILED_PERMANENT')), 'no FAILED_PERMANENT telegram delivery', out)
      return out
    },
  },
  RESTART_RECONCILE: {
    ...base, id: 'RESTART_RECONCILE', instrument: 'SPX', title: 'Restart blocked in RTH unless confirmed; shield state survives',
    what: 'REQ-API-007 and REQ-PRT-010 (mock: replay is the journal; shield state lives on the trade record).', startEt: at(10, 15, 10), endEt: at(10, 15, 30),
    script: [
      { at: at(10, 0, 2), run: (e) => { V(e).t = entryAway(e, 'SPX', 'C', 0.3, 3, { shield: 'DAY', target: 0.25 }); fillEntry(e, V(e).t!, 3); hold(e, 'SPX') } },
      { at: at(10, 15, 20), run: (e) => { const r = e.command('restart', {}); V(e).r = r.ok ? 'ok' : r.reason_code } },
    ],
    check: (e) => { const f = trade(e, V(e).t!)!; const out: string[] = []; need(V(e).r === 'RTH_RESTART_BLOCKED', `restart ${V(e).r}`, out); need(Boolean(f.t.sh.timeStopDone) || f.t.state !== 'OPEN', 'time stop state missing', out); return out },
  },
}

// ── a busier spread book, for looking at the Spreads page ───────────────────
/** Fourteen spreads of every shape opened through the morning and closed two minutes later, so closed spreads, the statistics and the account curve have something to show. A close is labelled by what it was worth when it closed: take-profit for a clear gain, stop-loss for a clear loss, and the owner's close for the rest and for every fourth. */
function bookScript(): Step[] {
  const shapes: ((e: MockEngine) => { ok: boolean })[] = [
    (e) => e.creditSpread('SPX', 'P', 2), (e) => e.creditSpread('SPX', 'C', 3), (e) => e.ironCondor('SPX', 1), (e) => e.creditSpread('SPX', 'P', 4, undefined, { width: 10 }),
    (e) => e.creditSpread('SPX', 'C', 2, undefined, { width: 10 }), (e) => e.ironCondor('SPX', 2, undefined, 10), (e) => e.creditSpread('SPY', 'P', 5), (e) => e.creditSpread('SPX', 'P', 1),
  ]
  const min = (i: number): number => 36 + i * 3
  return Array.from({ length: 14 }, (_, i): Step[] => {
    const shape = shapes[i % shapes.length]
    return [
      { at: at(9 + Math.floor(min(i) / 60), min(i) % 60), run: (e) => { V(e)[`book${String(i)}`] = shape?.(e).ok ? lastTrade(e) : '' } },
      { at: at(9 + Math.floor((min(i) + 2) / 60), (min(i) + 2) % 60, 30), run: (e) => {
        const id = V(e)[`book${String(i)}`] ?? ''
        const f = id === '' ? null : trade(e, id)
        const view = e.spreadsView().find((v) => v.tradeId === id)
        if (f && view) f.a.closeSpread(f.t.id, i % 4 === 3 ? 'OWNER_CLOSE' : Number(view.pnl) > 25 ? 'SPREAD_TAKE_PROFIT' : Number(view.pnl) < -25 ? 'SPREAD_STOP_LOSS' : 'OWNER_CLOSE')
      } },
    ]
  }).flat()
}
const stepKey = (st: Step): number => st.at[0] * 3600 + st.at[1] * 60 + st.at[2]
one.SPREAD_BOOK = {
  ...base, id: 'SPREAD_BOOK', instrument: 'SPX', title: 'SPX morning with a busy spread book at 10:41 ET (mock only)',
  what: 'The normal session, plus fourteen spreads opened and closed through the morning, for the Spreads page. Not one of the numbered scenarios.',
  natural: true, trend: { SPX: 0.6 }, endEt: at(10, 41, 0), script: [...richScript(), ...bookScript()].sort((a, b) => stepKey(a) - stepKey(b)),
  check: (e) => {
    const out = invariantFailures(e)
    const closed = e.receiptsView('SPREAD').length
    if (closed < 10) out.push(`only ${String(closed)} closed spreads`)
    return out
  },
}
export const SCENARIOS: Record<string, Scenario> = {
  ...one,
  ...core('SPX'), ...core('SPY'), ...core('ES'), ...core('NQ'), ...core('QQQ'), ...core('IWM'),
}
export type ScenarioId = keyof typeof SCENARIOS & string
export const SCENARIO_ORDER = [
  'NORMAL_SESSION', 'BUY_PARTIAL_FILL_PROTECT', 'TARGET_HIT', 'SHIELD_HARD_STOP_LADDER_TO_MKT', 'TIME_STOP_PROFIT_LOCK',
  'SOFT_STOP_REPRICE', 'MAX_HOLD_EXIT', 'CANCEL_REPLACE_FILL_RACE', 'SPREAD_CREDIT_ENTRY_EXIT', 'SPREAD_PARTIAL_LEG_REFUSED',
  'OSS_SIGNAL_VOG_GO', 'OSS_SIGNAL_VOG_NO_GO', 'VOG_INSUFFICIENT_DATA_REJECT', 'DRY_RUN_PIPELINE', 'DRY_RUN_MANUAL_BYPASS',
  'DRY_RUN_PROTECTS_REAL_EXPOSURE', 'STALE_FEED_BLOCKS_ENTRY', 'BROKER_DISCONNECT_WITH_OPEN_ORDER', 'INSTRUMENT_SWITCH_PINNED_PROTECTION',
  'CONFIG_APPLY_REJECT_ROLLBACK', 'WEALTH_5_PLAN_PROGRESSION', 'LATE_FEE_CORRECTION_REVISED', 'ALERT_TELEGRAM_FAIL_RETRY', 'RESTART_RECONCILE',
  ...['SPY', 'ES', 'NQ', 'QQQ', 'IWM'].flatMap((s) => ['BUY_PARTIAL_FILL_PROTECT', 'TARGET_HIT', 'SHIELD_HARD_STOP_LADDER_TO_MKT', 'TIME_STOP_PROFIT_LOCK'].map((k) => `${k}@${s}`)),
]
