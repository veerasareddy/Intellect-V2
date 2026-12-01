// Wire shape (snake_case, 19-api.md) of the Portfolio page: one card per broker account, the closed
// trades, the growth curve and the statistics. Stand-in for the Rust projector. Account numbers are
// masked here: the UI never needs the full number (REQ-UI-050).
import { VENUE_LABEL } from '@engine/contract/instrument'
import type { ReceiptView, VenueView } from '@engine/contract/live'
import { parseContractId } from '@engine/contract/contractId'
import { instrument } from '@engine/fixtures/instruments'
import { engine, iso, ref } from './adapter'
const mask = (account: string): string => `••••${account.slice(-4)}`
const num = (value: string | null): number | null => (value === null ? null : Number(value))
function accountWire(v: VenueView) {
  const a = v.accounts[0]
  const base = { venue: v.venue, label: VENUE_LABEL[v.venue], state: v.state, linked: v.state !== 'NOT_LINKED', environment: engine.modeView().environment, currency: 'USD' }
  if (!a) return { ...base, account: null, net_liq: null, cash: null, buying_power: null, today_pnl: null, all_time_pnl: null, positions: null, day_trades: null }
  return {
    ...base, account: mask(a.account), net_liq: Number(a.netLiq), cash: Number(a.cash), buying_power: Number(a.buyingPower),
    today_pnl: Number(a.todayPnl), all_time_pnl: Number(a.allTime), positions: a.positions, day_trades: { left: a.dayTrades, limit: 3 },
  }
}
/** The currency a trade is quoted in: its instrument's, found from the engine's own trade record. */
function currencyOf(r: ReceiptView): string | null {
  const contract = engine.tradeById(r.tradeId)?.contract
  return contract ? instrument(parseContractId(contract).symbol).currency : null
}
const tradeWire = (r: ReceiptView) => ({
  trade_id: ref(r.tradeRef), contract: r.contract, strategy: r.strategy, direction: r.direction, qty: r.qty,
  entry_price: Number(r.entryVwap), exit_price: Number(r.exitVwap), pnl: Number(r.net), return_pct: r.returnPct,
  entered_at: iso(r.firstEntryTs), hold_seconds: r.holdS, venue: VENUE_LABEL[r.venue], exit_reason: r.exitReason || null,
  receipt_status: r.status, book: r.book, closed_at: iso(r.lastExitTs), currency: currencyOf(r),
})
export function portfolioWire() {
  const p = engine.portfolioView()
  const s = p.stats
  return {
    generated_at: iso(),
    system: { running: true, broker_connected: engine.venueState.ibkr === 'READY', environment: engine.modeView().environment, dry_run: engine.modeView().dryRun[engine.modeView().environment] },
    accounts: engine.venuesView().map(accountWire),
    trades: [...p.closed].reverse().map(tradeWire),
    growth: { seed: p.seed, currency: 'USD', points: p.growth.map((g) => ({ ts: iso(g.t), value: g.v })) },
    spreads: { open: p.spreads.open, closed: p.spreads.closed, net_pnl: Number(p.spreads.net) },
    risk: { daily_loss_limit: engine.config.num('risk.max_daily_loss_owner') },
    stats: {
      trades: s.trades, wins: s.wins, losses: s.losses, flat: s.flat, win_rate: s.winRate, profit_factor: s.profitFactor,
      avg_win: num(s.avgWin), avg_loss: num(s.avgLoss), total_pnl: Number(s.total),
    },
  }
}
