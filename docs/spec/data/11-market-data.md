# 11 — Market Data

## 1. Instrument registry

The registry is data: the configuration section `instruments` (REQ-CFG-006), whose starting
values ship as one file per instrument under `content/instruments/` (REQ-SEC-004). The set is
closed. SPX (SPXW options), SPY and QQQ are tradeable, in that display order. VIX is
analytics-only: it feeds the regime and context figures and never appears in an order
(REQ-G-004). Anything else is refused with `OUT_OF_SCOPE` (REQ-G-010, ADR-0023).

| Field | Type | Example (SPX) |
|---|---|---|
| `symbol` | InstrumentId | `SPX` |
| `name` | text | S&P 500 Index |
| `type` | `index` · `etf` | `index` |
| `exchange` | text | `CBOE` |
| `currency` | ISO code; `USD` only (REQ-A-016) | `USD` |
| `multiplier` | integer | 100 |
| `lot_size` | integer | 1 |
| `exercise_style` | `EUROPEAN` · `AMERICAN` (05 §1) | `EUROPEAN` |
| `strike_step` | Px | 5 |
| `trading_class` | text or null | `SPXW` |
| `session` | `rth` · `eth` | `rth` |
| `exchange_tz` | IANA zone | `America/Chicago` |
| `settlement` | `cash_pm` · `physical` | `cash_pm` |
| `calendar` | exchange calendar ID | `CBOE_INDEX_OPTIONS` |
| `tick_grid` | list of `{below_px, tick}` tiers | see §2 |
| `venue_symbols` | list of versioned `VenueContractRef` mappings (05 §1) | `{ibkr, …, v1}` |
| `fee_schedule` | fee schedule ID, resolved in each broker's file under `content/fees/` (09 §2a) | `US_OPTIONS_STD` |
| `enabled`, `tradeable`, `scannable` | bool | true, true, true |
| `display_order` | integer | 1 |
| `color`, `icon` | display | `#c9a84c`, 🏛️ |

**Seed values:**

| Order | Symbol | Type | Exchange | Mult | Strike step | Trading class | Session | Tradeable |
|---|---|---|---|---|---|---|---|---|
| 1 | SPX | index | CBOE | 100 | 5 | SPXW | rth | yes |
| 2 | SPY | etf | SMART (ARCA) | 100 | 1 | — | eth | yes |
| 3 | QQQ | etf | SMART (NASDAQ) | 100 | 1 | — | eth | yes |
| 4 | VIX | index | CBOE | 100 | 1 | — | rth | no (analytics only) |

**Provider (REQ-MD-004, ADR-0021).** One market-data provider serves every instrument:
`routing.data_venue`. It may be set only to a provider for which every capability cell the
engine depends on is CERTIFIED, or LIMITED with a stated policy, in 31; the requirement names
those cells. When tastytrade's DXLink stream is the provider it owns option quotes, Greeks and option
history, and IBKR is the named fallback, shown in the UI whenever it is in use (REQ-MD-023). The
bars of one series never mix providers (§4). When no provider can supply a contract, **that
contract** is `VENDOR_UNAVAILABLE`, and entries are blocked only where it is required
(REQ-MD-023). A provider that fails for one contract, series or instrument never marks the rest
unavailable. Subscription capacity, entitlements and licence terms are facts of 31 and are not
repeated here.

**Expiry and session times come from exchange calendars, never a hard-coded clock time**
(corrected 2026-11-14, third review; replaces decision D-07). V1 used two different clock times
for one close in two reconcilers; V2 has one source (REQ-MD-017).

- Each instrument names an exchange calendar (data files under `content/calendars/`, versioned
  like the series registry): regular and extended session hours, holidays, early closes, and
  daylight-saving transitions in the exchange time zone.
- Each option series (05 §1, keyed by class and expiry) carries its own `last_trade_time`,
  `settlement_time`, settlement style (PM cash or physical) and exercise style. The engine reads
  the expiry cut-off of the **exact contract**, not of the instrument: SPXW is PM cash-settled;
  SPY and QQQ options are physically settled.
- Every time-of-day rule that refers to the close — spread EOD close, 0DTE liquidation window,
  gamma shield, the window in which a stop of the app asks for a confirmation (REQ-API-007), fee timeout
  start — is configured as an **offset from the
  contract's calendar close** (for example `close − 10 min`), so an early-close day moves it
  automatically. The rule's zone is the calendar's zone, by name (REQ-A-032).
- A contract whose calendar or series record is missing, expired or ambiguous is not tradeable
  (`CALENDAR_UNKNOWN`), and the Dashboard names it.

## 2. Tick grid

Tick grids are registry data. Rounding is integer arithmetic on micro-dollars; an on-tick
price never changes (REQ-MD-008, T-MD-008 includes 2.40 → 2.40).

| Instrument | Option tick tiers |
|---|---|
| SPX / SPXW | 0.05 below $3.00; 0.10 at $3.00 and above |
| SPY, QQQ | 0.01 |

Rounding direction: entry limits round **down**, target sells round **up**, stop ladder rungs
round **down** — always onto the tier that applies to the rounded price.

## 3. Feeds and sources

- One provider serves every instrument (§1, REQ-MD-004). With tastytrade linked, its DXLink
  stream owns option quotes, Greeks and option history. DXFeed data is used only through a
  channel whose access and licence terms are recorded as verified in 31: tastytrade's DXLink
  stream, or a direct subscription the owner holds, which needs no linked tastytrade account
  (REQ-MD-016). IBKR is the named fallback; a fallback in use is shown in the UI.
- The VIX is subscribed as an index quote for the regime and context figures only. It has no
  option chain in V2 and is never part of an order (REQ-G-004).
- Every quote carries `source_ts_ns` (when provided), `recv_ts_ns`, `age_ms` and `quality`
  (REQ-MD-001).
- Liveness of a **subscription** (the connection is healthy): no data for 15 s → STALE,
  re-subscribe and alert; 60 s → DOWN, the alert stays open (REQ-MD-002, ADR-0060). A keepalive or unchanged quote confirmed by
  the feed counts as data (REQ-MD-003). Subscription liveness is a health signal, not
  permission to trade; trading uses §3a.
- Subscription priority when capacity is limited: (1) contracts with exposure or working
  orders, (2) contracts watched by shields and strategies, (3) the Manual page's selected
  contract, (4) visible charts, (5) the scanner universe, (6) contracts that have left the scan window,
  for the recorder alone (§4b). Cold subscriptions show WARMING. The
  capacity itself is a certified figure in 31; a plan that needs more is refused at activation
  (REQ-STU-014).
- **The watched chain (ADR-0040).** For each instrument the engine watches the chain of the series
  that expires on the instrument's current session date: the series the lanes trade (12 §4). At
  the session end of the instrument's calendar the session date moves to the next session, and
  the watched chain moves with it; the date comes from the calendar (§1), never from a clock time
  written in a rule. The session end meant here is the end of the **regular** session, early closes
  included, also for an instrument whose registry session is `eth`. When no series expires on the
  session date there is no watched chain, and a lane on that instrument ends as NO_TRADE with
  `NO_SERIES_TODAY`. A contract with exposure or a
  working order stays subscribed whatever the watched chain is (priority 1 above).
- Parity-implied underlying: when the underlying feed lags the chain by more than 2 s, the
  UI shows `K + C − P` from the ATM pair, marked ⚠ implied (REQ-MD-013).

## 3a. Per-field freshness and execution-qualified quotes (REQ-MD-014, REQ-MD-015)

Added 2026-11-13 (review H01). A 0DTE option can move several ticks in 15 s, so the old
instrument-level 15 s rule is too loose for entries.

| Field | Carries | Rule |
|---|---|---|
| Bid price, bid size | `source_ts_ns`, `recv_ts_ns` | Own age; never inherits the ask's age |
| Ask price, ask size | `source_ts_ns`, `recv_ts_ns` | Own age |
| Greeks, IV | `source_ts_ns`, `recv_ts_ns` | Display and strike selection only; never money math. A strike is selected only on Greeks no older than `md.greeks_max_age_ms`; older ones refuse the selection with `GREEKS_STALE` (12 §2, §4) |
| Feed | `epoch` (increments on reconnect or re-subscribe), `seq` | A quote from an old epoch is not qualified |

Merge policy: an update that changes one side keeps the other side's timestamp. A fresh ask is
never combined with a stale bid into a "fresh" quote. Source age uses the venue timestamp when
given; when it is missing, receive age is used and the quote is marked `NO_SOURCE_TS`. The age
of the Greeks is measured the same way, from their own time and never from the time of a side of
the quote. The limit has no figure yet: it follows the update rate of the provider's Greeks,
which M1b measures (T-CONF-023; 18 §Open figures).

**Execution-qualified** (08 §Quote qualification): both sides present, bid ≤ ask, sizes > 0,
each side's age ≤ `md.exec_quote_max_age_ms` (default 2,000 ms; a lane may set it lower), and
the current epoch. An unchanged quote stays qualified only while the feed confirms liveness for
that subscription (heartbeat, or other contracts on the same connection updating); an unchanged
quote with no liveness evidence is not called stale, it is called `UNCONFIRMED`.

Uses: entry gate, preflight PASS, sizing price, every stop-ladder rung, of which only the bid side is judged (a rung with no
qualified bid goes to MKT, named, 13 §5, ADR-0060). UI render throttling (10/s coalescing) applies only
to display and never to these checks.

## 4. Bars

| Rule | Detail |
|---|---|
| Timeframes | Option bars: 2m, 5m, 15m. Underlying bars: 1m, 2m, 5m, 10m, 15m, 30m, 1h, 1d |
| Separate construction | Each timeframe is built from ticks or vendor candles of that timeframe; never by combining shorter bars (REQ-MD-005) |
| Price basis (R11) | Every bar series is keyed by `(ContractId, timeframe, price_basis, provider)`. Option bars: `MID` = (bid + ask) / 2 from execution-qualified quotes. Underlying bars: `TRADE`. A vendor `MARK` series counts as `MID` only after conformance shows it within one tick of computed mid on recorded sessions; otherwise it is a separate basis |
| Bucketing | Grid-aligned to each session's open; exact 120 / 300 / 900 s buckets; a bar's time is its open time; a bar never spans a session boundary (the last bar of a session is shortened and flagged `partial`); no bar is fabricated for a bucket with no qualified quote. **Which hours (ADR-0051):** an option has bars of the regular session only. An underlying has bars of its registry `session`, so SPY and QQQ of the extended hours too; the hours before, in and after the regular session have a grid of their own each, and no bar spans the regular open or close. A `1d` bar is the regular session. **Live or not:** a bucket gives a live bar only when the feed was LIVE without a break through all of it; otherwise the provider's bar stands there. For an option contract the bucket has also to begin after its first quote of this connection. A price whose own time, as the provider names it, lies before the bar opens is no price of that bar |
| Origin precedence | Within one series only: `live` (3) > `vendor_hist` (2) > `snapshot` (1); ties replace with the incoming bar (REQ-MD-006). Bars of different bases, or of different providers, are never merged, compared or mixed in one indicator, VOG check or backtest (REQ-MD-004, REQ-MD-006) |
| Retention, option bars | 10 trading sessions per subscribed contract (`market.option_bar_sessions`), regular hours only: about 1,950 two-minute bars, and about 260 on the 15-minute frame (REQ-MD-007). Overnight option quotes are thin and wide and would distort the indicators, so no bar outside regular hours is requested, built or kept in an option series. This is the bar cache (10 §8). The recorder keeps its own files and has no such limit (§4b) |
| Retention, underlying and VIX bars | Per frame, at least the longest history a condition or a figure needs on that frame (REQ-MD-025). For each frame the engine takes the larger of two needs: over every primitive the catalogue offers on it, the largest `warmup_bars` at the largest parameter values inside the bounds (12 §9.2); and the largest need of the figures in the table below. It keeps as many completed trading sessions as hold that many bars of the regular session, beside today's session. The retention is computed and is written nowhere by hand: a catalogue that allows a longer warm-up, or a figure that needs more, keeps a longer history |
| Seeding | At boot and on chain load: vendor history of the whole retention window (10 regular-hours sessions for an option), **requested in the series' basis** (IBKR `whatToShow=MIDPOINT` for option mid; DXLink candles with the matching price attribute). History available only in another basis is stored as that basis and does not count toward the VOG minimum. Burst reseed every 2 min 09:25–09:43 ET; top-up every 30 min |
| Completeness | A history fill counts as complete only with at least the lane's VOG minimum of bars for the same contract (`lane.{lane}.vog.min_bars`, default 200). The default is carried over as a registered hypothesis under test (32, ADR-0027 §8); it is not an established fact |
| Gaps | RTH intervals over 10 min with no mark change are reported, not treated as missing (DXLink emits candles only on change) |
| No look-ahead | Indicators read completed bars only; live-price variants are explicit and named (`*_live`) |
| Current for evaluation | At an evaluation at time T a series is current only when its newest completed bar is the bar of the latest bucket that ended at or before T on the instrument's calendar. When that bucket has no bar, because no qualified quote arrived or the feed stopped, every condition on the series is SKIP (12 §10). No number of frames is tolerated: an older bar is never read as the current one |

**Figures that read the underlying and VIX bars and are not conditions of the catalogue
(REQ-MD-025, ADR-0040).** A new figure of this kind adds its row here.

| Figure | Frame | History it needs |
|---|---|---|
| HV20 (§6), and the realised volatility of the IV regime card (§6b) | 1d | 21 completed daily bars: 20 moves from close to close |
| Prior close: the expected move card (§6b), and the day change beside a price | 1d | 1 completed daily bar |
| EMA 100, the longest line of the underlying charts (REQ-UI-023, and the chart of the Manual page) | 1m, 2m, 5m, 10m, 15m | 100 completed bars before today's session |
| Instrument chart of the trade study (REQ-UI-054, 10 §3c) | 15m | For every trade whose `TradeWindowCaptured` record is not committed yet: from 14 bars before its first fill |

These do not read them: IV rank reads the ATM IV of 252 sessions, the Moxy aggregate reads option
bars (REQ-MD-007), and a backtest reads recordings (§4b).

## 4a. Option history keeper (REQ-MD-018 … REQ-MD-023, owner rule 2026-11-14, ADR-0017)

The OSS and VOG read each strike's own bars (12). So option data must always be fresh, complete,
from one price basis and from one provider. The keeper is a task of the MarketHub (the only
writer of bars, REQ-A-003): `market::history` plans fills, the tastytrade adapter's DXLink client
requests them (the IBKR adapter when it is the fallback), `runtime` runs the scheduler. It is not
a new authority.

**Per-contract state** (08 §Option history): UNFILLED → FILLING → COMPLETE; GAPPED when a hole
or a stale feed is found; LISTED_LATE for a strike the exchange listed recently (scanned once
live bars reach the minimum); VENDOR_UNAVAILABLE when no vendor can supply it. The state is
always recomputed from stored bars, never trusted from memory.

**COMPLETE** means all of:
1. at least the lane's VOG minimum bars (default 200, §4) of the series' own price basis and
   provider, counted on the 2-minute frame;
2. history reaches back over the retention window (10 regular-hours sessions, REQ-MD-007) or to
   the contract's listing time when that is later;
3. no unreported gap: a stretch with no bar while the live feed shows the contract's quote
   changing is a gap and is refilled; a stretch with no mark change is not a gap (DXLink emits
   candles only on change, §4). This is asked of the 2-, the 5- and the 15-minute frame;
4. the newest bar is current: the contract's live feed is execution-qualified or confirmed live
   (REQ-MD-014).

**Who fills.** The DXLink stream owns option history whenever it is connected (REQ-MD-023,
REQ-MD-004). After a drop, reconnect or epoch change it re-subscribes and re-requests only the
missing span. The IBKR fallback is used only when DXLink is unavailable and is shown in the UI.
Its bars form their own series: they count only in the series' own price basis and are never
joined to DXLink bars (§4). A contract's state is computed on the series of the provider in use
and is recomputed after a change of provider. Token re-authentication goes through the
serialized token store (17b L-21), so a refresh never races a fill.

**When it runs.**

| Trigger | What happens |
|---|---|
| Engine start or restart | Reload stored bars; recompute states; fill in priority order (below); catch-up run at once if the last completed run is older than the interval (REQ-MD-019). Entries stay blocked on an instrument until its readiness is met (REQ-MD-022) |
| Every `md.history.topup_interval_min` (30 min) | Top-up and gap verification for **all enabled instruments**, not only the active one, while their calendars are open, plus once before the open (REQ-MD-020) |
| Open − 5 min to open + 13 min (09:25–09:43 ET) | Burst reseed every 2 minutes (REQ-MD-007). The window is an offset from the calendar open, in the calendar's own zone, so an unusual session moves it (REQ-MD-017, REQ-A-032) |
| Feed reconnect, epoch change, stale-feed recovery | Immediate verification of affected contracts |
| **Instrument switch** | The new instrument's contracts jump to priority 1; every gap is refilled now; entries on it are blocked until readiness is met; the other instruments keep updating. A switch never unloads the instrument it switches to (V1 lesson) (REQ-MD-021) |
| Strike window moves (spot drifts) | New contracts entering the scan window are filled before they are scanned |

**Fill priority** (same classes as the subscription planner, §3): 1 contracts with exposure or
working orders; 2 contracts of shields and enabled strategies; 3 the selected instrument; 4 the
rest of the scanner universe. Vendor pacing limits parallel requests (`md.history.max_parallel`);
a lower class never starves a higher one.

**Failure behavior.** A failed request retries with backoff (`md.history.max_attempts`). After
that the contract is VENDOR_UNAVAILABLE: named on the Dashboard, excluded from the OSS and VOG,
never filled with invented or interpolated bars, and retried at the next run or switch. A lane
whose required contract is VENDOR_UNAVAILABLE cannot enter; other lanes and instruments are
unaffected. A missed scheduled run raises `marketdata.history_incomplete` and the REPORT
invariant `history_topup_overdue`.

**100%, stated honestly.** The target is 100% of fillable contracts COMPLETE (the default
entry gate). Contracts the vendor cannot supply are shown by name rather than hidden, so the
number can never look better than the data is.

## 4b. Recorder (REQ-RSH-002, REQ-MD-024, ADR-0027)

The bar cache keeps ten sessions of option bars. That is too little to test a strategy, and a 0DTE
chain cannot be fetched again after it has expired. So the engine records what it sees.

| Rule | Detail |
|---|---|
| What | Every value that the feed sends of the underlying, of the VIX and of each subscribed contract, as it was sent: bid, ask, last price, their sizes, the day's volume and the provider's timestamps. For each option contract also the Greeks, implied volatility and open interest: strike selection reads the provider's delta, so a replay without them could not reproduce a decision (T-TEST-014). And the contracts that the provider lists for the session date, and the events of the connection, because the age of a quote is judged with them (§3a) |
| Which contracts (ADR-0049) | One that has entered the scan window stays subscribed until its session ends, so that a replay can follow a position in it to its exit. When the provider's capacity is limited it is given up first (§3), and no plan is refused for its sake |
| Earlier bars (ADR-0049) | The bars that the engine holds of each of them when its recording begins, and the bars that a provider sends later. The Confirm gate and the scanners that look at the strike read them (12 §2, §6), and of an expired contract they cannot be fetched again either |
| From when | The first session with live market data |
| Where | One SQLite file per session date and instrument under `recordings/` (10 §9) |
| How long | No retention limit other than the owner's |
| How often | The sampling rate and the file size are set from a measurement in the first live-data milestone (27). No figure is assumed before it |
| Allowed when | The provider's terms are recorded as verified in 31. Without that record nothing is written (REQ-MD-024) |
| Writer | The recorder, on the market-store writer thread (10 §6). The MarketHub feeds it. It is never on the trading path (04 §2): the market thread never waits for it, and a sample it cannot take is dropped and counted in the file (10 §9) |
| Used by | Replay, backtest and studies (32, 33). The recorder feeds no live decision; live rules read the MarketHub only |

Provider capacity, entitlements and licence facts are in 31 and are not repeated here.
Test: T-RSH-002.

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

Every indicator updates in O(1) per new bar or tick and has golden tests. Each golden vector
records its provenance: the published definition worked by hand, or a named independent
reference. CI rejects a vector whose provenance is V1 output (REQ-MD-009, REQ-TEST-003).

### 5a. Numbers: carried in trillionths, read in millionths (ADR-0046)

One rule holds for every value of §5 and for HV20, the realised volatility of a shorter sample (§6b) and
the expected move (§6). Two people who follow it get the same last digit.

1. **Two scales.** Every value named in the table below is **carried** as a whole number of trillionths
   (1e-12) in an i128. It is **read** as a whole number of millionths (1e-6) in an i64 (05 §2): it is rounded
   once more when it leaves the library, for a condition, a screen or a record. What enters another fraction
   is always the carried value. A price is in the unit of the price, an oscillator on its own scale (an RSI
   of 70 reads `70.000000`). No float is used.
2. **When.** Each named value is **one fraction**. Numerator and denominator are computed exactly in i128,
   from inputs and from carried values. Then it is divided once and rounded to a trillionth. Nothing else is
   rounded: sums, differences, products, the highest and the lowest are exact.
3. **Which way.** To the nearest. Exactly half goes away from zero, as in 09 §3, so a value and its mirror
   image keep the same digits. Both roundings follow this.
4. **A root** is taken in whole numbers, of the whole fraction N ÷ D at once:
   `root(N, D) = (isqrt((4 × N) div D) + 1) div 2`. `isqrt` is the largest whole number whose square is not
   above its argument, and `div` drops the rest. The result is the root rounded by point 3.
5. **No value.** When a divisor is zero, an input has no value, or there are fewer bars than the definition
   needs, the indicator has no value on that bar, and a condition on it is SKIP (12 §10). **VWAP needs every bar of
   its frame since the open (ADR-0052):** it is a sum over the day, and nobody can tell a hole from a quiet minute. When one is
   missing it has no value from there on, until the bar is filled in. **A divisor that
   would read as zero millionths counts as zero:** the ATR under Moxy, ±DI and `atr_expansion`,
   the sum of the two averages under RSI and DX. A market in which nothing moves has no momentum. An average
   that feeds on its own last value starts again from its seed after a bar without an input.
6. **Overflow.** When a step does not fit an i128 or a value that is read does not fit an i64, there is no
   value either, and the log names it as a defect. Nothing wraps round and nothing is cut to the largest
   number. The largest number on the way is `4 × N` of the expected move: 5.2e36 at spot 10,000, an IV of 3
   and 1,440 minutes, where an i128 holds 1.7e38. Every other step stays below 1e31.
7. **Where a series starts.** An average is seeded on the oldest bar that the retention window of the
   current session holds (§4) and runs forward from there. The window moves only between sessions. When a
   bar behind the newest one is filled in or replaced, the values are computed again from that oldest bar.
   So a value depends on the stored bars alone, and a restart gives the same digits.

`S` is 1,000,000,000,000. `x` is the newest input and `prev` the last value of the same average. Every price
enters in trillionths, which is exact.

| Named value | Its one fraction, in trillionths |
|---|---|
| SMA(n), and the seed of every average | `Σ x ÷ n` over the last n inputs |
| EMA(n) | `(2 × x + (n − 1) × prev) ÷ (n + 1)` |
| Wilder average (n) of RSI, ATR and ADX/DI | `((n − 1) × prev + x) ÷ n` |
| WMA(k) | `Σ (i × x_i) ÷ (k × (k + 1) ÷ 2)`, with i = k for the newest and 1 for the oldest |
| HMA(n) | WMA(√n) of `2 × WMA(n/2) − WMA(n)`; the periods n/2 and √n are rounded down |
| Heikin-Ashi | `(o + h + l + c) ÷ 4` for the close, `(ha_open_prev + ha_close_prev) ÷ 2` for the open; the first open is `(o + c) ÷ 2` |
| True range (exact) | The highest of `h − l`, `abs(h − c_prev)` and `abs(l − c_prev)`; the first bar of a series has none |
| Moxy `mom` | `(ema12 − ema26) × S ÷ atr14`; its signal is the EMA(9) of `mom` |
| RSI(14) | `100 × S × gain ÷ (gain + loss)`, with the Wilder averages of the rises and of the falls |
| Directional movement +DM, −DM (exact) | With `up = h − h_prev` and `down = l_prev − l`: +DM is `up` when `up > down` and `up > 0`, else 0; −DM is `down` when `down > up` and `down > 0`, else 0. A tie gives 0 for both; the first bar of a series has none |
| +DI, −DI | `100 × S × dm ÷ atr14`, with the Wilder average of that directional movement |
| DX; ADX(14) | `100 × S × abs(a − b) ÷ (a + b)`, with a and b the carried Wilder averages of +DM and −DM: the ATR cancels out; the Wilder average of DX |
| Stochastic(14,3,3) | `100 × S × (c − lowest low) ÷ (highest high − lowest low)`; %K is its SMA(3) and %D the SMA(3) of %K |
| VWAP | `Σ ((h + l + c) × volume) ÷ (3 × Σ volume)` over the bars since the open of the regular session, also for SPY and QQQ, whose registry session is `eth`; bars of the frame that the condition or the chart reads |
| `ema_distance` (12 §9.2) | `100 × S × abs(c − ema) ÷ ema`, in percent like its parameter |
| `rvol`, `atr_expansion` (12 §9.2) | `n × volume × S ÷ Σ volume` and `(h − l) × S ÷ atr`. The sum and the ATR end with the bar before the one that is judged |
| ROC(n), n bars back (`trend_decision`, 12 §3) | `100 × S × (c − c_n) ÷ c_n` |
| Move from close to close, r | `(close − close_prev) × S ÷ close_prev` |
| HV(n), n moves, at least two | `root(252 × (n × Σr² − (Σr)²), n × (n − 1))` |
| ATM IV | `(iv_call + iv_put) ÷ 2`, each figure of the provider rounded once to a millionth when it comes in |
| Move of a year | `spot × atm_iv ÷ S` |
| Expected move, 0DTE | `root(year_move² × m, 365 × 1440)`, with m the minutes left in the regular session, a started minute counted (T-INTEL-001). The full-day expected move of §6b takes all minutes of that session |

MACD, its histogram and the histogram of Moxy are differences of carried values and so are exact; the signal
of MACD is the EMA(9) of MACD. A condition compares the values as read, and equal is equal (12 §10).

**Four worked examples** (tests use them as golden vectors, provenance: this section by hand):

1. **EMA(3)** over the closes 4.00, 4.05, 4.15, 4.10, 4.00. The seed `12.20 ÷ 3` is carried as
   4.066666666667 and reads 4.066667. Then `(2 × 4.10 + 2 × 4.066666666667) ÷ 4` = 4.0833333333335, a half,
   so 4.083333333334 is carried and 4.083333 is read. Then 4.041666666667, read 4.041667.
2. **Moxy** with ema12 4.0215, ema26 4.10 and atr14 0.12: `−0.0785 ÷ 0.12` is carried as −0.654166666667
   and reads −0.654167.
3. **Expected move** with spot 6000.00 and ATM IV 0.15: the move of a year is 900. With all 390 minutes of a
   session left `root(900² × 390, 525,600)` is carried as 24.515860116673 and reads 24.515860; with 97 left
   it is 12.226459069161, read 12.226459.
4. **Moxy with a very small ATR,** ema12 − ema26 = 0.000004. With atr14 0.000000500000, exactly half a
   millionth, the ATR reads 0.000001, so it counts, and `mom` is 8.000000. With atr14 0.000000499999 it
   reads 0.000000, and `mom` has no value.

A vector worked by hand is equal to the last digit. A vector from an independent reference that computes in
floating point states its tolerance. This rounding alone moves a carried EMA(n) by at most (n + 1) ÷ 4
trillionths and a Wilder average by at most n ÷ 2; reading adds at most half a millionth. A quotient is at
its worst when its ATR or its sum is just above the zero of point 5: there `mom` is off by less than 0.00003
plus 0.002 % of itself, and ±DI, RSI, DX and ADX by less than 0.006.

## 6. Options intelligence (REQ-MD-010)

| Metric | Definition |
|---|---|
| ATM IV | Mean of the Δ50 call and put IV for the active expiry. Δ50 is, on each side, the strike whose delta is nearest to 0.50 among the neighbouring strikes that have it between them; of two as near, the lower strike. The distance has no limit (ADR-0052) |
| IV rank | Percentile of ATM IV over 252 sessions |
| HV20 | 20-session annualized close-to-close volatility of the underlying; computed as §5a says |
| Expected move | `spot × ATM_IV × √(days_to_expiry / 365)`; 0DTE uses remaining session minutes; computed as §5a says |
| Put/call ratio | Σ put premium ÷ Σ call premium over Δ10–70 strikes. The premium of a contract is `day volume × last traded price × multiplier` (ADR-0052) |
| GEX profile | Per strike `gamma × open interest × 100 × spot² × 0.01`, calls positive, puts negative. The call wall is the largest call exposure at or above the spot, the put wall the largest put exposure at or below it. With a net exposure of exactly zero the regime is unknown, and the walls stand (ADR-0052) |
| Strike zones | Highest-gamma strikes above spot (resistance, the gammas of the calls) and below (support, those of the puts) |
| Max pain | Strike minimizing total option intrinsic value at expiry (approximate, OI-based) |
| Moxy aggregate | Moxy computed on the premium-weighted sum of Δ10–70 call (and put) option bars |

**Only figures of today, and no part of a sum (ADR-0052).** The books keep the last value of a contract however old it is, and an
old one must not look like a new one. Greeks count from the regular open on; before the open, from the close of the session before. A
traded volume counts with a trade of today; a volume of zero counts when it was received since the last close. The implied price of the
underlying (REQ-MD-013) comes only from two option quotes that pass the quote check at this moment (§3a). The change of a price is counted
against the close before its day, and until midnight, exchange time, its day is still the one that is over. When a strike that a figure needs lacks its
delta, its gamma, its open interest or its volume, the figure is unknown and says how many strikes are missing: a sum over the rest would look
exact and be wrong. Only the Moxy aggregate leaves a strike out and counts it.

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
sum), calls and puts apart, over today's session, **of COMPLETE strikes only** (§4a): a strike in the band whose history is short, holed or stale is left out and counted, so a short history never bends the trend the owner reads. A strike whose mark did not change has no bar for that stretch and no gap (§4a): in the sum it goes on with its last close of today and no volume (ADR-0052). While a COMPLETE strike has no bar of today yet, there is no such close, and the aggregate of its side has no value (ADR-0053). Open interest and traded volume come from the data provider (31); where it does not supply them, the metrics that need them are reported as unknown with the reason, and no value is made up.
**Option data quality (REQ-MD-022).** The panel recomputes every contract's state from its stored bars (COMPLETE, FILLING, GAPPED, LISTED_LATE, VENDOR_UNAVAILABLE, UNFILLED) and shows readiness as COMPLETE over the fillable contracts. "Full history" is the whole retention window: ten regular-hours sessions, about 1,950 two-minute bars (about 3,900 minutes) per option, and about 260 bars on the 15-minute frame. It is a window of sessions, not a fixed bar count. Contracts listed late or unavailable are named and left out of the count, never hidden and never invented. It also shows where the history comes from and when the last and next top-up are.
## 7. Readiness gates

- **Option history:** an instrument's entries are open only when its history readiness (§4a, REQ-MD-022) meets `md.history.entry_gate_coverage_pct`.

- Boot: entries blocked until the active instrument's underlying is fresher than 5 s, the chain
  snapshot for every enabled lane's delta band is complete, and the contract an entry would use
  is execution-qualified (REQ-MD-011, REQ-MD-015).
- Per entry: the selected contract must be execution-qualified at sizing and again at dispatch
  (REQ-API-009).
- VOG-ready strike: at least the lane's VOG minimum of bars (default 200, a registered hypothesis
  under test, §4), last bar ≤ 10 min old in RTH, ≥ 8 bars from the current session (12).
- Instrument switch: conflicts return the list of open positions and working orders; after
  confirmation, existing protection stays on the original contracts (REQ-MD-012).
