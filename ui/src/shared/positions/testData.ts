// TEST MESSAGES for the Positions page, built on the contract types: no recording of the engine holds
// a position, an order or protection yet. Used by the unit tests and the browser tests of this page.
import type { Order, Position, Positions, PositionTotals, UnassignedSale } from '@/contract/types'

export const usd = (amount: string) => ({ amount, currency: 'USD' })

const CONTRACT = { contract_id: 'SPXW:20270310:5970:C', instrument: 'SPX', expiry: '20270310', strike: '5970', side: 'CALL' as const }

export function position(over: Partial<Position> = {}): Position {
  return {
    trade_id: 'T-A', side: 'LONG', route: { manual_route: 'SIM' }, book: 'PAPER', origin: 'STRATEGY', strategy: null,
    opened: '2027-03-10T09:45:00-05:00', qty: '2', avg_cost: '4.70', cost: usd('940.00'), quote: { bid: '4.90', ask: '5.00', age_ms: 400 },
    value: usd('980.00'), pnl: usd('40.00'), pnl_pct: '0.0426', policy: 'SYSTEM_MANAGED',
    protection: { required: '2', working: '2', state: 'COVERED' }, hard_stop_armed: true,
    shield: { shield: 'RAPID', state: 'ARMED', hard_stop_px: '3.00', next: { rule: 'TIME_STOP_PROFIT_LOCK', due_in_s: 45 } },
    target: { px: '5.90', if_fills: usd('240.00'), to_go: '1.00', progress: '0.1667' }, exit: null, hand_back: null,
    entry_working: false, reconciling: false, contract: CONTRACT, other_contract: null,
    ...over,
  }
}

export function order(over: Partial<Extract<Order, { role: 'PROTECT' }>> = {}): Order {
  return {
    order_id: 'o-1', trade_id: 'T-A', contract: CONTRACT, route: { manual_route: 'SIM' }, origin: 'STRATEGY', role: 'PROTECT', reason: 'FILL_PROTECTION',
    side: 'SELL', qty: '2', filled_qty: '0', limit_px: '5.90', avg_px: null, created: '2027-03-10T09:45:01-05:00', state: 'ACKED',
    venue_status: 'Submitted', worst_case: null, not_sent: null, reject: null, quote: { bid: '4.90', ask: '5.00', age_ms: 400 },
    entry_px: '4.70', over_entry_pct: '0.2553', ...over,
  }
}

export function totals(over: Partial<PositionTotals> = {}): PositionTotals {
  return {
    positions: 1, working_orders: 1, contracts: 2, covered: 2, cost: usd('940.00'), value: usd('980.00'), net_pnl: usd('40.00'),
    if_targets_fill: usd('240.00'), max_loss: usd('940.00'), reward_to_risk: '0.26', ...over,
  }
}

export const NOTHING = totals({ positions: 0, working_orders: 0, contracts: 0, covered: 0, cost: null, value: null, net_pnl: null, if_targets_fill: null, max_loss: null, reward_to_risk: null })

export function held(positions: Position[] = [position()], over: Partial<Positions> = {}): Positions {
  return { positions, totals: { real: totals({ positions: positions.length }), dry_run: NOTHING }, unassigned: [], ...over }
}

export const sale = (over: Partial<UnassignedSale> = {}): UnassignedSale => ({
  exec_key: 'ibkr:X1', account: 'ibkr:paper:••••4567', side: 'SELL', at: '2027-03-10T10:00:00-05:00', qty: '1', px: '5.10',
  trades: ['T-A', 'T-B'], contract: CONTRACT, other_contract: null, ...over,
})

/** An exit that waits for the broker's answer to what is held, after the owner asked to close (13 §5c). */
export const waiting = (trade_id: string, over: Partial<Position> = {}): Position => position({
  trade_id, ...over,
  exit: {
    step: 'HELD', reason: 'OWNER_FLATTEN', round: 1, next_try_ts_ns: null, next_try: null, stop_stands: false,
    waits_for: { reason_code: 'VENUE_NOT_READY', message: 'The broker is not ready', order_id: null, only_owner_can_end: false, position_unconfirmed: true },
  },
})
