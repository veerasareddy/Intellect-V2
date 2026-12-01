// Wire shape (snake_case, 19-api.md GET /v1/positions) of the Positions page: single-leg positions with
// their working orders nested under each, protection and shield state, and the page's headline figures.
// Stand-in for the Rust projector. Every figure is worked out here; the UI only displays it.
import { contractShort, parseContractId } from '@engine/contract/contractId'
import { VENUE_LABEL } from '@engine/contract/instrument'
import type { OrderView, PositionView } from '@engine/contract/live'
import { instrument } from '@engine/fixtures/instruments'
import { SESSION_CLOSE, SESSION_OPEN } from '@engine/market'
import { engine, iso, ref } from './adapter'
const mask = (account: string): string => `••••${account.slice(-4)}`
const num = (dec: string | null): number | null => (dec === null ? null : Number(dec))
const multiplierOf = (contract: string): number => instrument(parseContractId(contract).symbol).multiplier
const currencyOf = (contract: string): string => instrument(parseContractId(contract).symbol).currency
/** One working order with everything needed to read and act on it, whether or not its position exists yet. */
function orderWire(o: OrderView) {
  const entry = num(o.entryPx)
  const limit = num(o.limitPx)
  const contract = o.contract ?? ''
  return {
    order_id: o.orderId, trade_id: ref(o.tradeRef), contract_id: contract, symbol: parseContractId(contract).symbol, contract: contractShort(contract), currency: currencyOf(contract), role: o.role, side: o.side, type: o.type,
    qty: o.qty, filled_qty: o.filledQty, limit_px: limit, avg_px: num(o.avgPx), entry_px: entry, bid: num(o.bid), ask: num(o.ask), state: o.state, reason: o.reason, created_at: iso(o.createdTs),
    target_pct: o.role === 'PROTECT' && limit !== null && entry !== null && entry > 0 ? ((limit - entry) / entry) * 100 : null,
    route: { venue: VENUE_LABEL[o.venue], account: mask(o.account), environment: engine.modeView().environment },
    has_position: engine.positionsView().some((p) => p.tradeId === o.tradeId),
  }
}
/** P&L and value are measured at the bid: what the position could be sold for now. */
/** The nearest target the position is working toward: its protective sell order's limit, if one rests. */
const targetOf = (p: PositionView): number | null => num(p.protection.targetPx)
function positionWire(p: PositionView) {
  const mult = multiplierOf(p.contract)
  const entry = Number(p.avgCost), bid = Number(p.bid), target = targetOf(p)
  const cost = entry * p.qty * mult
  return {
    exposure_key: p.exposureKey, allocation_id: `${p.exposureKey}#${p.tradeRef}`, trade_id: ref(p.tradeRef), contract_id: p.contract, symbol: parseContractId(p.contract).symbol, contract: contractShort(p.contract), currency: currencyOf(p.contract), side: 'LONG', qty: p.qty,
    multiplier: mult, avg_cost: entry, bid, ask: Number(p.ask), pnl: Number(p.pnl), pnl_pct: p.pnlPct, pnl_basis: 'bid', cost, value: bid * p.qty * mult,
    policy: p.policy, origin: p.origin, strategy: p.strategy, book: p.book, opened_at: iso(p.openedTs), quote_age_ms: p.quoteAgeMs, reconciling: p.reconciling, entry_working: p.entryWorking,
    route: { venue: VENUE_LABEL[p.venue], account: mask(p.account), environment: engine.modeView().environment },
    protection: { state: p.protection.state, required: p.protection.required, working: p.protection.working, target_px: target },
    shield: p.shield ? { name: p.shield.name, state: p.shield.state, next_rule: p.shield.nextRule, eta_s: p.shield.etaS, profit_locked: p.shield.profitLocked, hard_stop_px: Number(p.shield.hardStopPx), ladder_rung: p.shield.ladderRung } : null,
    target: target === null ? null : { px: target, to_go: target - bid, if_fills: (target - entry) * p.qty * mult, progress_pct: target > entry ? Math.max(0, Math.min(100, ((bid - entry) / (target - entry)) * 100)) : 0 },
  }
}
type Wire = ReturnType<typeof positionWire>
const sum = (xs: readonly number[]): number => xs.reduce((a, b) => a + b, 0)
function summaryWire(positions: readonly Wire[], workingOrders: number, avgHoldS: number | null) {
  const cost = sum(positions.map((p) => p.cost))
  const ifFills = sum(positions.map((p) => p.target?.if_fills ?? 0))
  const covered = positions.filter((p) => p.protection.state === 'COVERED').length
  const left = Math.max(0, Math.round((SESSION_CLOSE - engine.market.now) / 1000))
  return {
    net_pnl: sum(positions.map((p) => p.pnl)), positions: positions.length, working_orders: workingOrders, if_targets_fill: ifFills,
    deployed: cost, value_now: sum(positions.map((p) => p.value)), max_risk: cost, reward_to_risk: cost > 0 ? ifFills / cost : null,
    covered, contracts: sum(positions.map((p) => p.qty)), avg_hold_s: avgHoldS, seconds_to_close: left, market_open: engine.market.now >= SESSION_OPEN && left > 0,
  }
}
function pulseWire() {
  const fills = engine.journal.records.filter((r) => r.type === 'ExecutionConfirmed')
  const recent = fills.slice(-8).reverse().map((r) => ({
    ts: iso(r.ts), side: r.payload.side === 'BUY' ? 'BOT' : 'SLD', qty: Number(r.payload.qty), contract: typeof r.payload.contract === 'string' ? contractShort(r.payload.contract) : '—', price: Number(r.payload.px) / 1e6,
    currency: typeof r.payload.contract === 'string' ? currencyOf(r.payload.contract) : null,
  }))
  return { fills: fills.length, events: engine.journal.records.length, recent_fills: recent }
}
export function positionsWire() {
  const open = engine.positionsView().filter((p) => p.structure === 'SINGLE' && p.book !== 'DRY')
  const orders = engine.ordersView().filter((o) => o.book !== 'DRY' && o.contract !== null)
  const positions = open.map((p) => positionWire(p))
  const working = orders.map(orderWire)
  const mode = engine.modeView()
  return {
    generated_at: iso(),
    system: { environment: mode.environment, dry_run: mode.dryRun[mode.environment], kill_switch: mode.killSwitch, broker_connected: engine.venueState.ibkr === 'READY' },
    summary: summaryWire(positions, working.length, open.length ? sum(open.map((p) => (engine.market.now - p.openedTs) / 1000)) / open.length : null),
    positions,
    orders: working,
    pulse: pulseWire(),
  }
}
