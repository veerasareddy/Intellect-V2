# 11 — Market Data

## 1. Instrument registry

The registry is data (config section `instruments`, shipped in the starter content pack).
Adding an instrument needs no code change (REQ-G-005).

| Field | Type | Example (SPX) |
|---|---|---|
| `symbol` | InstrumentId | `SPX` |
| `name` | text | S&P 500 Index |
| `type` | `future` · `index` · `etf` | `index` |
| `exchange` | text | `CBOE` |
| `market` | MarketId (MIC) | `XCBO` |
| `currency` | ISO code | `USD` |
| `multiplier` | integer | 100 |
| `lot_size` | integer | 1 |
| `exercise_style` | `european` · `american` | `european` |
| `strike_step` | Px | 5 |
| `trading_class` | text or null | `SPXW` |
| `session` | `rth` · `eth` · `futures_24h` | `rth` |
| `exchange_tz` | IANA zone | `America/Chicago` |
| `settlement` | `cash_pm` · `cash_am` · `physical` | `cash_pm` |
| `calendar` | exchange calendar ID | `CBOE_INDEX_OPTIONS` |
| `tick_grid` | list of `{below_px, tick}` tiers | see §2 |
| `venue_tick_overrides` | map venue → tick grid | — |
| `venue_symbols` | list of versioned `VenueContractRef` mappings (05 §1) | `{ibkr, …, v1}` |
| `fee_schedule` | market fee schedule ID (09 §2a) | `US_OPTIONS_STD` |
| `history_provider` | VenueId, optional override of the market's history provider (REQ-GLB-007) | `dxfeed` |
| `enabled`, `tradeable`, `scannable` | bool | true, true, true |
| `display_order` | integer | 1 |
| `color`, `icon` | display | `#c9a84c`, 🏛️ |

**Seed values** (from V1 `instrument_migration.py`, reordered SPX-first):

| Order | Symbol | Type | Exchange | Mult | Strike step | Trading class | Session | Tradeable |
|---|---|---|---|---|---|---|---|---|
| 1 | SPX | index | CBOE | 100 | 5 | SPXW | rth | yes |
| 2 | SPY | etf | SMART (ARCA) | 100 | 1 | — | eth | yes |
| 3 | ES | future | CME | 50 | 5 | ES | futures_24h | yes |
| 4 | NQ | future | CME | 20 | 25 | NQ | futures_24h | yes |
| 5 | QQQ | etf | SMART (NASDAQ) | 100 | 1 | — | eth | yes |
| 6 | IWM | etf | SMART (ARCA) | 100 | 1 | — | eth | yes |
| — | VIX | index | CBOE | 100 | 1 | — | rth | no (regime only) |

**Provider selection (REQ-GLB-007).** Quotes and history each come from one certified provider per
contract. The effective provider is the first that applies, in this order: (1) a per-series
override in the series registry; (2) the configured data venue (`routing.data_venue`, one for all instruments, ADR-0021) and the instrument's `history_provider`; (3) the
default provider of the instrument's market (the market record in the content pack; in V2.0 the
US default is DXFeed for quotes and history, IBKR as the named fallback, REQ-MD-023). A provider
counts only if it is certified for the market (26 §2) and its declared entitlements and coverage
include that contract. When none qualifies, **the contract** is `VENDOR_UNAVAILABLE`, and entries
are blocked only where that contract is required (REQ-MD-023). A provider that fails for one
contract, series or instrument never marks the rest of its market unavailable.

**Expiry and session times come from exchange calendars, never a hard-coded clock time**
(corrected 2026-11-14, third review; replaces decision D-07). V1 used 16:15 ET for ES in one
reconciler and 16:00 in another; V2 has one source.

- Each instrument names an exchange calendar (shipped in the signed content pack, versioned
  like the series registry): regular and extended session hours, holidays, early closes, and
  daylight-saving transitions in the exchange time zone.
- Each option series (05 §1, keyed by class and expiry) carries its own `last_trade_time`,
  `settlement_time`, settlement style (AM / PM / physical) and exercise style. The engine reads
  the expiry cut-off of the **exact contract**, not of the instrument: SPXW PM daily, SPX AM
  monthly (last trade the day before), SPY and QQQ physical, ES and NQ options by their CME
  product rules.
- Every time-of-day rule that refers to the close — spread EOD close, 0DTE liquidation window,
  gamma shield, restart blackout, fee timeout start — is configured as an **offset from the
  contract's calendar close** (for example `close − 10 min`), so an early-close day moves it
  automatically.
- A contract whose calendar or series record is missing, expired or ambiguous is not tradeable
  (`CALENDAR_UNKNOWN`), and the Health page names it.

## 2. Tick grid

Tick grids are registry data. Rounding is integer arithmetic on micro-dollars; an on-tick
price never changes (REQ-MD-008, T-MD-008 includes 2.40 → 2.40).

| Instrument | Option tick tiers | Venue override |
|---|---|---|
| SPX / SPXW | 0.05 below $3.00; 0.10 at $3.00 and above | — |
| ES | 0.05 below $5; 0.10 below $20; 0.25 below $100; 0.50 at $100 and above | Tastytrade: 0.25 at all prices |
| NQ | 0.05 below $100; 0.25 at $100 and above | Tastytrade: 0.25 at all prices |
| SPY, QQQ, IWM | 0.01 | — |

Rounding direction: entry limits round **down**, target sells round **up**, stop ladder rungs
round **down** — always onto the tier that applies to the rounded price.

## 3. Feeds and sources

- Data venue is chosen per instrument (REQ-MD-004). When Tastytrade is linked, DXFeed via
  DXLink owns option quotes, Greeks and option history, including ES and NQ through their
  futures-option streamer symbols. A direct DXFeed subscription works without Tastytrade
  (REQ-MD-016). IBKR is the named fallback; a fallback is shown in the UI.
- Every quote carries `source_ts_ns` (when provided), `recv_ts_ns`, `age_ms` and `quality`
  (REQ-MD-001).
- Liveness of a **subscription** (the connection is healthy): no data for 15 s → STALE and
  re-subscribe; 60 s → DOWN and alert (REQ-MD-002). A keepalive or unchanged quote confirmed by
  the feed counts as data (REQ-MD-003). Subscription liveness is a health signal, not
  permission to trade; trading uses §3a.
- Subscription priority when capacity is limited: (1) contracts with exposure or working
  orders, (2) contracts watched by shields and strategies, (3) the Manual page's selected
  contract, (4) visible charts, (5) the scanner universe. Cold subscriptions show WARMING.
- Parity-implied underlying: when the underlying feed lags the chain by more than 2 s, the
  UI shows `K + C − P` from the ATM pair, marked ⚠ implied (REQ-MD-013).

## 3a. Per-field freshness and execution-qualified quotes (REQ-MD-014, REQ-MD-015)

Added 2026-11-13 (review H01). A 0DTE option can move several ticks in 15 s, so the old
instrument-level 15 s rule is too loose for entries.

| Field | Carries | Rule |
|---|---|---|
| Bid price, bid size | `source_ts_ns`, `recv_ts_ns` | Own age; never inherits the ask's age |
| Ask price, ask size | `source_ts_ns`, `recv_ts_ns` | Own age |
| Greeks, IV | `source_ts_ns`, `recv_ts_ns` | Display and strike selection only; never money math |
| Feed | `epoch` (increments on reconnect or re-subscribe), `seq` | A quote from an old epoch is not qualified |

Merge policy: an update that changes one side keeps the other side's timestamp. A fresh ask is
never combined with a stale bid into a "fresh" quote. Source age uses the venue timestamp when
given; when it is missing, receive age is used and the quote is marked `NO_SOURCE_TS`.

**Execution-qualified** (08 §Quote qualification): both sides present, bid ≤ ask, sizes > 0,
each side's age ≤ `md.exec_quote_max_age_ms` (default 2,000 ms; a lane may set it lower), and
the current epoch. An unchanged quote stays qualified only while the feed confirms liveness for
that subscription (heartbeat, or other contracts on the same connection updating); an unchanged
quote with no liveness evidence is not called stale, it is called `UNCONFIRMED`.

Uses: entry gate, preflight PASS, sizing price, every stop-ladder rung (a rung with no
qualified bid goes to MKT, named, 13 §5). UI render throttling (10/s coalescing) applies only
to display and never to these checks.

## 4. Bars

| Rule | Detail |
|---|---|
| Timeframes | Option bars: 2m, 5m, 15m. Underlying bars: 1m, 2m, 5m, 10m, 15m, 30m, 1h, 1d |
| Separate construction | Each timeframe is built from ticks or vendor candles of that timeframe; never by combining shorter bars (REQ-MD-005) |
| Price basis (R11) | Every bar series is keyed by `(ContractId, timeframe, price_basis)`. Option bars: `MID` = (bid + ask) / 2 from execution-qualified quotes. Underlying bars: `TRADE`. A vendor `MARK` series counts as `MID` only after conformance shows it within one tick of computed mid on recorded sessions; otherwise it is a separate basis |
| Bucketing | Grid-aligned to each session's open; exact 120 / 300 / 900 s buckets; a bar's time is its open time; a bar never spans a session boundary (the last bar of a session is shortened and flagged `partial`); no bar is fabricated for a bucket with no qualified quote |
| Origin precedence | Within one price basis only: `live` (3) > `vendor_hist` (2) > `snapshot` (1); ties replace with the incoming bar (REQ-MD-006). Bars of different bases are never merged, compared or mixed in one indicator, VOG check or backtest |
| Retention | 5 trading sessions of option bars per subscribed contract (≈ 2,500 2m bars with ETH) (REQ-MD-007) |
| Seeding | At boot and on chain load: 5-session vendor history **requested in the series' basis** (IBKR `whatToShow=MIDPOINT` for option mid; DXFeed candles with the matching price attribute). History available only in another basis is stored as that basis and does not count toward the 200-bar VOG minimum. Burst reseed every 2 min 09:25–09:43 ET; top-up every 30 min |
| Completeness | A history fill counts as complete only with ≥ 200 bars for the same contract |
| Gaps | RTH intervals over 10 min with no mark change are reported, not treated as missing (DXLink emits candles only on change) |
| No look-ahead | Indicators read completed bars only; live-price variants are explicit and named (`*_live`) |

## 4a. Option history keeper (REQ-MD-018 … REQ-MD-023, owner rule 2026-11-14, ADR-0017)

The OSS and VOG read each strike's own bars (12). So option data must always be fresh, complete
and from one price basis. The keeper is a task of the MarketHub (the only writer of bars,
REQ-A-003): `market::history` plans fills, the DXFeed adapter requests them, `runtime` runs the
scheduler. It is not a new authority.

**Per-contract state** (08 §Option history): UNFILLED → FILLING → COMPLETE; GAPPED when a hole
or a stale feed is found; LISTED_LATE for a strike the exchange listed recently (scanned once
live bars reach the minimum); VENDOR_UNAVAILABLE when no vendor can supply it. The state is
always recomputed from stored bars, never trusted from memory.

**COMPLETE** means all of:
1. at least the lane's VOG minimum bars (default 200) of the series' own price basis (§4);
2. history reaches back over the retention window (5 sessions, REQ-MD-007) or to the contract's
   listing time when that is later;
3. no unreported gap: a stretch with no bar while the live feed shows the contract's quote
   changing is a gap and is refilled; a stretch with no mark change is not a gap (DXLink emits
   candles only on change, §4);
4. the newest bar is current: the contract's live feed is execution-qualified or confirmed live
   (REQ-MD-014).

**Who fills.** DXFeed owns option history whenever it is connected (REQ-MD-023, REQ-MD-004).
After a drop, reconnect or epoch change it re-subscribes and re-requests only the missing span.
The IBKR fallback is used only when DXFeed is unavailable, is shown in the UI, and counts only
when it returns the same price basis. Token re-authentication goes through the serialized token
store (17b L-21), so a refresh never races a fill.

**When it runs.**

| Trigger | What happens |
|---|---|
| Engine start or restart | Reload stored bars; recompute states; fill in priority order (below); catch-up run at once if the last completed run is older than the interval (REQ-MD-019). Entries stay blocked on an instrument until its readiness is met (REQ-MD-022) |
| Every `md.history.topup_interval_min` (30 min) | Top-up and gap verification for **all enabled instruments**, not only the active one, while their calendars are open, plus once before the open (REQ-MD-020) |
| Open − 5 min to open + 13 min (US: 09:25–09:43 ET) | Burst reseed every 2 minutes (existing, REQ-MD-007). The window is an offset from the market's calendar open, so it follows each market's own session (REQ-GLB-004) |
| Feed reconnect, epoch change, stale-feed recovery | Immediate verification of affected contracts |
| **Instrument switch** | The new instrument's contracts jump to priority 1; every gap is refilled now; entries on it are blocked until readiness is met; the other instruments keep updating. A switch never unloads the instrument it switches to (V1 lesson) (REQ-MD-021) |
| Strike window moves (spot drifts) | New contracts entering the scan window are filled before they are scanned |

**Fill priority** (same classes as the subscription planner, §3): 1 contracts with exposure or
working orders; 2 contracts of shields and enabled strategies; 3 the selected instrument; 4 the
rest of the scanner universe. Vendor pacing limits parallel requests (`md.history.max_parallel`);
a lower class never starves a higher one.

**Failure behavior.** A failed request retries with backoff (`md.history.max_attempts`). After
that the contract is VENDOR_UNAVAILABLE: named on Health, excluded from the OSS and VOG, never
filled with invented or interpolated bars, and retried at the next run or switch. A lane whose
required contract is VENDOR_UNAVAILABLE cannot enter; other lanes and instruments are unaffected.
A missed scheduled run raises `marketdata.history_incomplete` and the REPORT invariant
`history_topup_overdue`.

**100%, stated honestly.** The target is 100% of fillable contracts COMPLETE (the default
entry gate). Contracts the vendor cannot supply are shown by name rather than hidden, so the
number can never look better than the data is.

## 5. Indicator library (one implementation, REQ-MD-009)

| Indicator | Definition |
|---|---|
| EMA(n) | Seed = SMA of first n closes; then `ema = α·close + (1−α)·ema_prev`, α = 2/(n+1) (TOS ExpAverage) |
| SMA(n) | Mean of last n closes |
| Heikin-Ashi | `ha_close = (o+h+l+c)/4`; `ha_open = (ha_open_prev + ha_close_prev)/2`; `ha_high = max(h, ha_open, ha_close)`; `ha_low = min(l, ha_open, ha_close)` |
| Veera Moxy | MACD(12, 26, 9) on closes, normalized by ATR(14): `mom = (ema12 − ema26) / atr14`; `signal = EMA9(mom)`; `hist = mom − signal`. States: **MOM** bull if `mom > signal`; **ACCEL** up if `hist > hist_prev`; **ZERO** above if `mom > 0` |
| HMA(n) | `WMA(2·WMA(n/2) − WMA(n), √n)` |
| RSI(14) | Wilder smoothing |
| MACD(12,26,9) | Standard |
| ADX/DI(14) | Wilder |
| Stochastic(14,3,3) | %K, %D |
| VWAP | Session-anchored, Σ(price·volume)/Σvolume (underlying only) |
| ATR(14) | Wilder true range average |

Every indicator updates in O(1) per new bar or tick and has golden tests against values
captured from V1 on recorded SPX and ES bars (REQ-TEST-003).

## 6. Options intelligence (REQ-MD-010)

| Metric | Definition |
|---|---|
| ATM IV | Mean of the Δ50 call and put IV for the active expiry |
| IV rank | Percentile of ATM IV over 252 sessions |
| HV20 | 20-session annualized close-to-close volatility of the underlying |
| Expected move | `spot × ATM_IV × √(days_to_expiry / 365)`; 0DTE uses remaining session minutes |
| Put/call ratio | Σ put premium ÷ Σ call premium over Δ10–70 strikes |
| GEX profile | Per strike `gamma × open interest × 100 × spot² × 0.01`, calls positive, puts negative; walls = largest positive and negative strikes |
| Strike zones | Highest-gamma strikes above spot (resistance) and below (support) |
| Max pain | Strike minimizing total option intrinsic value at expiry (approximate, OI-based) |
| Moxy aggregate | Moxy computed on the premium-weighted sum of Δ10–70 call (and put) option bars |

### 6b. How the Options page reads these metrics (REQ-UI-055, D-36)
HV20 and IV rank need 20 and 252 sessions. Until the history exists the engine reports the realised volatility it has, with the number of sessions it used, and IV rank as unknown with the
reason; the page never shows a short sample as HV20. Each card leans by one rule, and the signal at the top is the vote of the four that can lean. The price of options (IV) and
gamma do not lean: they say who the price favours (buyers or sellers) and whether the market trends (short gamma) or pins (long gamma).
| Card | Rule | Lean |
|---|---|---|
| Expected move | `z = (spot − prior close) ÷ full-day expected move` | z > 0.5 BULL, z < −0.5 BEAR, else NEUTRAL |
| Put/call | `ratio` | < 0.80 BULL, > 1.25 BEAR, else NEUTRAL |
| Strike zones | `spot − max pain` against a quarter of the full-day expected move | above BEAR, below BULL, else NEUTRAL |
| Moxy aggregate | calls and puts momentum (momentum above its signal line is up) | calls up and puts down BULL; calls down and puts up BEAR; both up or both down NEUTRAL |
| IV regime | `ATM IV ÷ realised volatility` | below 0.95 favours buyers, above 1.05 favours sellers, else fair (not a direction) |
| Gamma | net GEX | below zero short gamma (trending), above zero long gamma (pinned) (not a direction) |
Signal: two more up than down is BULL, two more down than up is BEAR, anything else NEUTRAL; fewer than three indicators with a value is NEUTRAL, labelled as not enough to say. The page shows how the voters split (up, neither, down), never a single percentage.
The expected move is the one-standard-deviation move to the close around the spot. The Moxy aggregate is Moxy of the sum of the bars of the Δ10–70 strikes (the premium-weighted
sum), calls and puts apart, over today's session, **of COMPLETE strikes only** (§4a): a strike in the band whose history is short, holed or stale is left out and counted, so a short history never bends the trend the owner reads. Open interest and traded volume are simulated (repeatable per strike) until the data provider supplies them.
**Option data quality (REQ-MD-022).** The panel recomputes every contract's state from its stored bars (COMPLETE, FILLING, GAPPED, LISTED_LATE, VENDOR_UNAVAILABLE, UNFILLED) and shows readiness as COMPLETE over the fillable contracts. "Full history" is the whole retention window: five sessions, about 975 two-minute bars (about 1,950 minutes) per option, not a bar count that a two-minute series cannot reach. Contracts listed late or unavailable are named and left out of the count, never hidden and never invented. It also shows where the history comes from and when the last and next top-up are.
## 7. Readiness gates

- **Option history:** an instrument's entries are open only when its history readiness (§4a, REQ-MD-022) meets `md.history.entry_gate_coverage_pct`.

- Boot: entries blocked until the active instrument's underlying is fresher than 5 s, the chain
  snapshot for every enabled lane's delta band is complete, and the contract an entry would use
  is execution-qualified (REQ-MD-011, REQ-MD-015).
- Per entry: the selected contract must be execution-qualified at sizing and again at dispatch
  (REQ-API-009).
- VOG-ready strike: ≥ 200 bars, last bar ≤ 10 min old in RTH, ≥ 8 bars from the current
  session (12-signals-oss-vog).
- Instrument switch: conflicts return 409 with the open positions and orders; after
  confirmation, existing protection stays on the original contracts (REQ-MD-012).
