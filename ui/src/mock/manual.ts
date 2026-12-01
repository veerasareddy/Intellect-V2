// Wire shape (snake_case, 19-api.md) of the Manual page: the tradeable instruments, the option chain of the selected one with
// the entry prices each contract offers, the manual route, the ticket's defaults and the instrument's history readiness.
// Stand-in for the Rust projector. Prices are worked out here on the instrument's tick grid; the screen only displays them.
import { contractShort } from '@engine/contract/contractId'
import { VENUE_LABEL, type VenueId } from '@engine/contract/instrument'
import type { OptQuote } from '@engine/contract/live'
import { parsePx, fmtPx, type Px } from '@engine/contract/money'
import { roundToTick, tickFor } from '@engine/contract/tick'
import { instrument, TRADEABLE } from '@engine/fixtures/instruments'
import { engine, expiryToday, iso } from './adapter'
import { trendWire, vixWire } from './manualRules'
const mask = (account: string): string => `••••${account.slice(-4)}`
const num = (dec: string): number => Number(dec)
const px = (micro: Px): number => Number(fmtPx(micro, 6))
/** The ways to price an entry, all on the tick grid and none repeated: the ask, the mid, the bid, and 5, 10 or 15 percent under the mid (V1's discounts). */
function entryPrices(symbol: string, bid: Px, ask: Px) {
  const inst = instrument(symbol)
  const tick = tickFor(inst, ask)
  const floor = (v: Px): Px => Math.max(tick, roundToTick(inst, v, 'down'))
  const mid = (bid + ask) / 2
  const all = [
    { key: 'ASK' as const, label: 'Ask', price: px(ask) }, { key: 'MID' as const, label: 'Mid', price: px(floor(mid)) }, { key: 'BID' as const, label: 'Bid', price: px(floor(bid)) },
    { key: 'D5' as const, label: 'Mid −5%', price: px(floor(mid * 0.95)) }, { key: 'D10' as const, label: 'Mid −10%', price: px(floor(mid * 0.9)) }, { key: 'D15' as const, label: 'Mid −15%', price: px(floor(mid * 0.85)) },
  ]
  // Two names for the same price would be one button twice: the first name wins.
  return all.filter((e, i) => all.findIndex((x) => x.price === e.price) === i)
}
function optionWire(symbol: string, o: OptQuote, itm: boolean) {
  const bid = parsePx(o.bid), ask = parsePx(o.ask)
  return {
    contract_id: o.contract, label: contractShort(o.contract), itm, bid: num(o.bid), ask: num(o.ask), mid: num(o.mid), delta: o.delta, iv: o.iv, age_ms: o.ageMs, moxy: o.moxy,
    tick: px(tickFor(instrument(symbol), ask > 0 ? ask : bid)), entry_prices: entryPrices(symbol, bid, ask),
  }
}
function chainWire(symbol: string) {
  const c = engine.chainView(symbol)
  if (!c) return null
  return {
    expiry: expiryToday(true), health: c.health, spot: num(c.spot), atm_strike: num(c.atmStrike), atm_iv: c.atmIv, max_greeks_age_ms: c.maxGreeksAgeMs,
    rows: c.rows.map((r) => ({ strike: num(r.strike), atm: r.strike === c.atmStrike, call: optionWire(symbol, r.call, num(r.strike) < num(c.spot)), put: optionWire(symbol, r.put, num(r.strike) > num(c.spot)) })),
  }
}
/** The brokers a manual order may go to: every connected one, the configured order broker marked as the default. */
function choicesWire() {
  const environment = engine.modeView().environment.toUpperCase()
  return engine.venuesView().filter((v) => v.state !== 'NOT_LINKED').map((v) => {
    const account = v.accounts[0]?.account ?? null
    return { id: v.venue, label: VENUE_LABEL[v.venue], account: account === null ? null : mask(account), environment, state: v.state, is_default: v.venue === engine.executionVenue }
  })
}
/** The broker a manual order goes to: the one picked on this page when it is connected, otherwise the configured order broker. */
function routeVenue(picked: string | null) {
  const views = engine.venuesView()
  return views.find((v) => v.venue === picked && v.state !== 'NOT_LINKED') ?? views.find((v) => v.venue === engine.executionVenue)
}
/** The masked account of a broker view, or nothing when it has none. */
const accountOf = (v: { accounts: readonly { account: string }[] } | undefined): string | null => { const a = v?.accounts[0]?.account; return a === undefined ? null : mask(a) }
/** Where a manual order goes. The engine's own orders always use the configured order broker. */
function routeWire(picked: string | null) {
  const venue = routeVenue(picked)
  const id: VenueId = venue?.venue ?? 'ibkr'
  const account = accountOf(venue)
  const environment = engine.modeView().environment.toUpperCase()
  const label = VENUE_LABEL[id]
  return {
    manual_route: 'ACCOUNT', venue_id: id, venue: label, venue_state: venue?.state ?? 'NOT_LINKED', account, environment,
    real_money: environment === 'LIVE', destination: `${label} ${account ?? '(not linked)'} · ${environment}`, broker_connected: venue?.state === 'READY', choices: choicesWire(),
  }
}
/** Every broker with its balance, and which one supplies prices and which one takes orders: the two configured brokers, the same for every instrument. */
function venuesWire() {
  return engine.venuesView().map((v) => ({
    id: v.venue, label: VENUE_LABEL[v.venue], state: v.state, linked: v.state !== 'NOT_LINKED', net_liq: v.accounts[0] ? num(v.accounts[0].netLiq) : null,
    data: engine.dataVenue === v.venue, exec: engine.executionVenue === v.venue,
  }))
}
function readinessWire(symbol: string) {
  const r = engine.intelView(symbol)?.readiness
  if (!r) return { state: 'READY', ready: 0, total: 0, min_bars: 0, blocking_reason: null }
  const ready = r.vogReady
  return {
    state: ready >= r.total ? 'READY' : 'FILLING', ready, total: r.total, min_bars: r.minBars,
    blocking_reason: ready >= r.total ? null : `Automated entries on ${symbol} wait until every contract has its history: ${String(ready)} of ${String(r.total)} are complete. Manual orders are not held.`,
  }
}
/** The instruments Config watches (Watch switch), each saying whether orders on it are allowed (Allow orders switch). */
const watched = (): typeof TRADEABLE => TRADEABLE.filter((i) => engine.config.bool(`instrument.${i.symbol}.enabled`))
const instrumentsWire = (focus: string) => watched().map((i) => {
  const q = engine.quotesView().find((x) => x.symbol === i.symbol)
  return { symbol: i.symbol, name: i.name, currency: i.currency, last: q ? num(q.px) : null, change: q ? num(q.chg) : null, change_pct: q ? q.chgPct : null, quality: q?.quality ?? 'DOWN', age_ms: q?.ageMs ?? null, selected: i.symbol === focus, orders_allowed: engine.config.bool(`instrument.${i.symbol}.tradeable`) }
})
export function manualWire(requested: string | null, broker: string | null = null) {
  const known = watched().some((i) => i.symbol === requested)
  const symbol = known && requested ? requested : (watched().some((i) => i.symbol === engine.focus) ? engine.focus : (watched()[0]?.symbol ?? engine.focus))
  const inst = instrument(symbol)
  const mode = engine.modeView()
  const cfg = engine.config
  return {
    generated_at: iso(), environment: mode.environment.toUpperCase(), kill_switch: mode.killSwitch, dry_run: mode.dryRun[mode.environment], route: routeWire(broker),
    defaults: { delta: cfg.num('manual.default_delta'), capital: cfg.num('manual.default_capital'), target_pct: cfg.num('manual.default_target_pct') * 100, quick_mode: cfg.bool('manual.quick_mode'), arm_window_s: cfg.num('manual.arm_window_s') },
    instruments: instrumentsWire(symbol), symbol, currency: inst.currency, zone: inst.exchangeTz, multiplier: inst.multiplier, chain: chainWire(symbol), readiness: readinessWire(symbol), rules: { vix: vixWire(), trend: trendWire(symbol) }, venues: venuesWire(),
    spreads_open: engine.spreadsView().filter((s) => s.state === 'OPEN' || s.state === 'EXITING').length,
  }
}
