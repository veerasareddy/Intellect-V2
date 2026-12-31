// TEST MESSAGES of the Manual ticket: a chain and a check as the contract writes them. No recording of
// the engine holds a check or an order yet; once one does, only the source named here changes.
import type { ChainOption, OptionChain, OrderTicket, Preflight } from '@/contract/types'
import { usd } from '@/shared/positions/testData'

export function option(over: Partial<ChainOption> = {}): ChainOption {
  return { contract_id: 'SPXW270310C06005', bid: '2.00', ask: '2.10', mid: '2.05', delta: '0.41', gamma: '0.02', theta: '-1.1', vega: '0.3', iv: '0.2', age_ms: 200, moxy: 'BULL', ...over }
}

/** Strikes 6000 and 6005, calls and puts. */
export function chain(call: Partial<ChainOption> = {}): OptionChain {
  const row = (strike: string, delta: string, more: Partial<ChainOption> = {}) => ({
    strike,
    call: option({ contract_id: `C${strike}`, delta, ...more }),
    put: option({ contract_id: `P${strike}`, delta: `-${(1 - Number(delta)).toFixed(2)}` }),
  })
  return { symbol: 'SPX', expiry: '20270310', spot: '6002', atm_strike: '6000', quality: 'LIVE', greeks_age_ms: 200, strikes: [row('6000', '0.52'), row('6005', '0.31', call)] }
}

export const TICKET: OrderTicket = { account: 'sim:paper:RUN1', contract: 'C6005', side: 'BUY', qty: '1', type: 'LMT', limit_px: '2.10', target: { enabled: true, pct: '0.25' } }

interface Over {
  readonly bid?: string
  readonly cost?: string
  readonly token?: string
  readonly failed?: string
  readonly realMoney?: boolean
  readonly warnings?: Preflight['warnings']
}

export function preflight({ bid = '2.00', cost = '210.00', token = 'tok-1', failed, realMoney, warnings = [] }: Over = {}): Preflight {
  return {
    token, expires_ts_ns: 0, can_submit: failed === undefined, warnings, tick: '0.05', quote: { bid, ask: '2.10', age_ms: 200 },
    checks: [
      { name: 'venue_ready', result: 'PASS' },
      failed === undefined ? { name: 'session_open', result: 'PASS' } : { name: 'session_open', result: 'FAIL', reason_code: 'SESSION_CLOSED', message: failed },
    ],
    route: realMoney === undefined ? { manual_route: 'SIM' } : { manual_route: 'ACCOUNT', destination: 'IBKR', real_money: realMoney },
    summary: { cost: usd(cost), one_contract: usd('210.00'), max_loss: usd(cost), target_px: '2.65', target_gain: usd('55.00'), risk_budget: null },
  }
}
