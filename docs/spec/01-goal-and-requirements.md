# 01 — Goal and Requirements

Requirements use the EARS style ("WHEN <trigger>, the <component> SHALL <response>").
Each has a stable ID. Other documents reference these IDs; `scripts/check-spec.mjs` fails on
an undefined or duplicated ID.

## 1. Goal

Intellect V2 is a **local, installable options trading workstation with its own autonomous
execution engine**. It runs on the customer's own machine (macOS, Windows, Linux). One
customer owns one install. The owner connects any of four brokers (IBKR, Tastytrade,
Schwab, Tradier); all are optional. **Intellect owns every trading decision. Brokers, and
later exchanges, are replaceable adapters that only transport orders and report events.**

Goals in priority order. When two goals conflict, the higher one wins.

| # | Goal | What it means in practice |
|---|---|---|
| 1 | Safety | Never leave a long position without its protective sell, never oversell, never invent a fill, never act on unknown state. |
| 2 | Truthful accounting | One append-only ledger is the only source of money truth. Positions, P&L, receipts and wealth are calculated from it, so drift cannot occur. |
| 3 | Speed | Intellect's own code is never the bottleneck: validated signal → broker transport handoff and fill → protective order handoff p99.9 ≤ 35 ms on the reference workload, durable journal flush and queue time included (D-12). Microsecond compute budgets are stretch targets. |
| 4 | Clean and maintainable | One owner per concept, one endpoint per job; the rules are enforced by the compiler and CI. |
| 5 | Operator experience | The V1 "Intellect DNA" look, faster and clearer. |
| 6 | Easy distribution | One git tag produces signed installers for three operating systems; updates are staged and reversible. |

**Fidelity promise (owner, 2026-11-14).** A strategy runs exactly as configured, and a selected
wealth plan is tracked dollar for dollar. V2 promises the **fidelity** of the configuration and
the **arithmetic** of the ladder, with every difference between plan and execution recorded and
explained. It never promises profit or that a plan will be completed (REQ-WM-013).

**Non-goals for V2.0:** cloud hosting, several users on one install, Python, multiple UI themes.
**Deferred to V2.1, signed with `DESIGN_FROZEN` (D-14, 29-parity-register):**
research (backtest core, walk-forward, Monte Carlo, drift, pattern mining, replays), AI
features (postmortem, discovery, Ask-AI, strategy DNA), the Options Intelligence, Charts, Live
Feed, Labs and integration-test pages, market-regime classification, scanner fusion, the
automated spread lane, the daily system report, real SMS delivery (the channel ships as a
mock-only adapter, REQ-ALR-009), session time machine, mobile companion. Nothing in this list is
added to V2.0 without a new freeze.

## 2. Success criteria

| # | Criterion | Proven by |
|---|---|---|
| S1 | Zero seconds of unprotected exposure beyond the fill → protection budget | `unprotected_exposure_seconds_over_budget` invariant plus replay suite |
| S2 | Ledger drift is 0 after every replay | Property test T-ACC-002 and nightly replay |
| S3 | Signal → transport handoff and fill → protective handoff p99.9 ≤ 35 ms, durability included, at 1×, 10× and 20× the reference quote rate | criterion benchmarks and HDR gates in CI (T-PERF-001, T-PERF-002, T-PERF-009) |
| S4 | Every refusal has a reason code and names its missing evidence | Reason registry test T-A-018 |
| S5 | Every config field is read by the engine | Schema-coverage test T-CFG-002 |
| S6 | One tag produces signed installers for macOS, Windows and Linux | CI release job T-REL-001 |
| S7 | Shadow-mode decision diff against V1 is within tolerance before any live use | Shadow report T-TEST-008 |

## 3. Requirements

### G — General

- **REQ-G-001** The system SHALL install and run locally on macOS (arm64, x64), Windows (x64) and Linux (x64, arm64), on the owner's own machine, with no cloud dependency for trading.
- **REQ-G-002** The system SHALL serve exactly one owner per install; there are no roles, shared accounts or other users.
- **REQ-G-003** The system SHALL support IBKR, Tastytrade, Schwab and Tradier as execution venues, and SHALL run with any subset of them linked, including none (paper/mock only).
- **REQ-G-004** The instrument registry SHALL ship with SPX (SPXW), SPY, ES, NQ, QQQ and IWM as tradeable instruments in that display order, and VIX as a regime-only, non-tradeable instrument.
- **REQ-G-005** WHEN the owner adds an instrument through config or a signed content pack, the system SHALL trade it without a code change, provided all registry fields are valid.
- **REQ-G-006** WHEN two goals conflict, the system SHALL resolve them in the priority order Safety, Accounting, Speed, Maintainability, Operator experience, Distribution.
- **REQ-G-007** The engine SHALL contain no Python runtime, Python dependency or Python plugin.
- **REQ-G-009** Each venue SHALL declare the environments it supports: IBKR paper and live; Tastytrade, Schwab and Tradier live only (owner statement, 2026-11-14). Every account of a live-only venue SHALL belong to the live environment, SHALL be shown as LIVE everywhere, and SHALL start under the live Dry Run rule of REQ-DRY-001.
- **REQ-G-008** The V2 build, install and runtime SHALL NOT write to, bind the ports of, or read the secrets or databases of the V1 installation (see 23-isolation).

### A — Architecture and authority

- **REQ-A-001** One AccountAuthority per (venue, account, environment) SHALL be the only writer of orders, executions, positions, lots, protection, shield state, trade lifecycle, closure, receipts and ledger postings for that account.
- **REQ-A-002** Only venue adapters SHALL call native broker or exchange APIs, and only the AccountAuthority dispatcher SHALL call venue adapters.
- **REQ-A-003** The MarketHub SHALL be the only writer of quotes, chains, Greeks, bars and feed quality; all readers SHALL receive immutable snapshots.
- **REQ-A-004** The ConfigAuthority SHALL be the only writer of effective configuration.
- **REQ-A-005** The ModeController SHALL be the only writer of environment, Dry Run state, kill switch and global entry gates.
- **REQ-A-006** Scanners, OSS, strategies, VOG, the sizer and shield rules SHALL be pure functions that return decisions or intents and SHALL NOT mutate state or perform I/O.
- **REQ-A-007** The journal SHALL be the only source of truth; every database table SHALL be a projection that can be rebuilt from the journal with byte-identical output.
- **REQ-A-008** Each database file SHALL have exactly one writer thread.
- **REQ-A-009** Every automated exit SHALL be expressed as a change to protection desired-state; shields and the stop ladder SHALL NOT send orders directly.
- **REQ-A-010** The PortfolioGuard SHALL be the only component that grants cross-account risk budget; each AccountAuthority SHALL spend only its granted slice.
- **REQ-A-011** Each concept (indicator math, tick grid, reason registry, terminal-state set, contract identity) SHALL have exactly one implementation.
- **REQ-A-012** WHEN an AccountAuthority receives the same ordered input twice, it SHALL produce the same output and the same journal records.
- **REQ-A-013** WHEN the AccountAuthority places, cancels or replaces an order, it SHALL write no byte to the venue until the journal record of that mutation has completed a durable flush (`seq ≤ durable_seq`, ADR-0011), SHALL carry in that record every native identity the venue needs (REQ-A-028), and SHALL NOT re-send any order after a restart.
- **REQ-A-014** The workspace SHALL contain exactly the eight crates core, market, trading, adapters, storage, research, api and runtime; dependencies SHALL point only downward (core ← market, trading, adapters, storage ← research, api ← runtime), `trading` SHALL NOT depend on `adapters`, and both SHALL be enforced by a CI architecture test.
- **REQ-A-015** An option SHALL be identified only by ContractId `CLASS:UNDERLYING:YYYYMMDD:STRIKE:RIGHT` (05 §1), where CLASS is the listed option class (for example `SPXW` or `SPX`) and UNDERLYING names the exact underlying, including the futures contract month for futures options; series attributes (settlement, exercise style, last trade time, multiplier, deliverable) SHALL come from the option-series registry keyed by (CLASS, expiry); broker identifiers SHALL be stored only as mappings to a ContractId, and a mapping that resolves to two ContractIds SHALL be refused.
- **REQ-A-016** Prices, quantities and money SHALL be fixed-point integers in the engine and decimal strings on the wire; floating point SHALL NOT be used for any of them.
- **REQ-A-017** WHEN a command arrives with an idempotency key already processed, the system SHALL return the original outcome and SHALL NOT apply a second effect.
- **REQ-A-018** WHEN any component refuses an action, it SHALL return a registered reason code together with the evidence that was missing or failed.
- **REQ-A-019** The execution venue SHALL be configured once, for every instrument and lane, and a change SHALL apply to new trades only (ADR-0021). The execution venue and account SHALL be persisted on each trade at creation; WHEN that venue's adapter is unavailable, the system SHALL fail closed and SHALL NOT route to another venue.
- **REQ-A-020** The target percentage resolved at entry SHALL be persisted on the trade; WHEN a persisted target is missing, protection placement SHALL fail closed with `TARGET_PROVENANCE_BROKEN`.
- **REQ-A-021** A trade record SHALL be created only when an order is about to be sent; signal evaluations SHALL be recorded as Decision records, not trades.
- **REQ-A-022** Every runtime invariant SHALL have exactly one tier (HALT, SCOPE, REPORT, HEAL) and the system SHALL apply that tier's response automatically (see 20-invariants).
- **REQ-A-023** WHEN a broker reports a position that no trade owns, the system SHALL import it once as origin EXTERNAL with policy UNRESOLVED, and SHALL NOT manage it automatically until the owner assigns a policy.
- **REQ-A-024** The system SHALL keep broker positions per ExposureKey separately from trade allocations (one row per trade, or per spread leg, on an ExposureKey); protection, P&L and closure SHALL use allocations, and reconciliation SHALL compare the broker quantity with the sum of allocations including any EXTERNAL allocation.
- **REQ-A-025** WHEN an order would create allocations of opposite sign on the same ExposureKey (for example a spread short leg on a contract held long by a single-leg trade), the system SHALL refuse it with `OPPOSING_ALLOCATION_ON_CONTRACT`, because the broker would net the two.
- **REQ-A-026** An UNKNOWN order SHALL stay UNKNOWN, keep its risk reservation and count as able to fill until the venue returns working, filled or terminal evidence, or the venue's certified authoritative lookup and execution history prove it was never accepted; the system SHALL NOT abandon an order because queries found nothing within a time limit; an owner action SHALL only acknowledge the risk or record an off-platform resolution after re-authentication, and an off-platform resolution SHALL keep the ExposureKey quarantined and the worst-case risk reserved in a late-fill watch until the venue's certified lookup reports the order itself CANCELLED, REJECTED or EXPIRED with all its executions in the ledger, or the contract has expired with every lot's outcome reported and a matching position observed after the settlement-report window; an execution history without fills SHALL NOT end a watch, and an execution for the order SHALL be applied and protected whenever it arrives.
- **REQ-A-028** Each order SHALL keep its Intellect OrderId as its only canonical identity and SHALL map to a per-venue NativeOrderIdentity (native order ID, host ID, client reference, connection); a native ID the venue needs before submit SHALL be allocated from a journaled pool and SHALL never be reused or derived by truncating the OrderId, and the UNKNOWN protocol SHALL use only the venue's certified lookup capability.
- **REQ-A-029** AccountRef, ExposureKey, ExecKey, native order identities and exposure reservations SHALL each include venue, environment and account, so that records of different venues, environments or accounts never collide, match or deduplicate each other.
- **REQ-A-030** Option-series records SHALL be append-only and versioned; every order, execution and trade SHALL store the series version it was created under, a deliverable adjustment SHALL be a new option class, and a series change that alters settlement, multiplier or deliverable while exposure is open SHALL be refused.
- **REQ-A-027** PortfolioGuard SHALL grant, renew, return and expire cross-account budget leases only as journaled records, SHALL keep the sum of live leases within the owner budget at every instant, SHALL refuse grants on a broker summary older than `risk.budget_summary_max_age_s`, SHALL release an order's reservation only when the order is terminal with evidence, and SHALL keep `owner_budget − Σ committed risk − Σ unspent active leases ≥ 0`, where committed risk (open allocations, working entry reservations, UNKNOWN orders, late-fill watches) is never returned by lease expiry and is rebuilt from the journal on restart.

### ACC — Accounting and ledger

- **REQ-ACC-001** Every execution, commission, fee, correction, deposit and withdrawal SHALL be recorded as an immutable journal event; duplicate executions SHALL be discarded by ExecKey (venue, environment, account, native execution ID, correction sequence), never by the native execution ID alone.
- **REQ-ACC-002** Every ledger entry SHALL be double-entry with Σ debit = Σ credit; an unbalanced entry SHALL be rejected and SHALL raise the HALT invariant `ledger_unbalanced_entries`.
- **REQ-ACC-003** Lots SHALL be opened and closed FIFO per (account, contract, trade); partial entries and exits SHALL be independent signed executions.
- **REQ-ACC-004** Net P&L SHALL equal realized P&L minus allocated fees; every percentage SHALL be named by its denominator: long options, straddles, strangles and debit spreads SHALL report `return_on_premium_pct` (net ÷ premium paid), credit spreads and iron condors SHALL report `return_on_risk_pct` (net ÷ defined maximum loss at entry) and `credit_captured_pct`, and denominators SHALL be fixed from entry executions and stored on the receipt.
- **REQ-ACC-005** Receipts SHALL move PROVISIONAL → FINAL → REVISED(n); a revision SHALL create a new record and SHALL NOT modify an earlier one.
- **REQ-ACC-006** A trade SHALL reach CLOSED_FINAL only when the ledger quantity of its allocations is 0, a fresh broker query confirms the quantity for its ExposureKeys, every order of the trade is terminal with evidence, and fees are final or the fee timeout has elapsed; absence of a position in a broker snapshot alone SHALL NOT close a trade.
- **REQ-ACC-007** The AccountAuthority SHALL reconcile broker positions against ledger positions every 5 s and on every reconnect; WHEN they differ, it SHALL place that ExposureKey in RECONCILING, block new entries on it and raise an alert.
- **REQ-ACC-008** WHEN executions are missing, the system SHALL recover them from the broker's execution history and SHALL NOT infer fills from position changes.
- **REQ-ACC-009** Hold time SHALL be reported per lot and per trade cycle (first entry fill to last exit fill), to the second, measured in market time.
- **REQ-ACC-010** Ledger tables SHALL be append-only, enforced by database triggers that reject UPDATE and DELETE.
- **REQ-ACC-011** WHEN a trade's position is flat while one of its entry orders can still fill, the trade SHALL be in FLAT_ENTRY_WORKING, SHALL have no receipt and no wealth posting, and SHALL return to OPEN with protection on any further fill.
- **REQ-ACC-013** Expiry, exercise, assignment and cash settlement SHALL be recorded only from broker-reported events with their own ledger postings; a trade holding a contract at its expiry SHALL stay in EXPIRY_PENDING_SETTLEMENT until every open lot's outcome is reported, a delivered stock or futures position SHALL be imported as EXTERNAL/UNRESOLVED with a CRITICAL alert, and system-managed positions on physically settled classes SHALL be exited inside the configured liquidation window before the contract's calendar close.
- **REQ-ACC-012** A CLOSED_FINAL trade SHALL NOT be reopened; WHEN a quantity-changing execution arrives after FINAL, the system SHALL open a continuation trade linked to it, obligate protection under the original policy and raise a CRITICAL alert.

### MD — Market data

- **REQ-MD-001** Every quote SHALL carry source timestamp (when the venue provides one), receive timestamp, age and quality (LIVE, STALE, DOWN, WARMING, RECOVERING).
- **REQ-MD-002** WHEN an instrument's feed produces no data for more than 15 s, the MarketHub SHALL mark it STALE and re-subscribe; WHEN for more than 60 s, it SHALL mark it DOWN and raise an alert.
- **REQ-MD-003** A quote that is unchanged but confirmed live by the feed SHALL NOT be marked stale.
- **REQ-MD-004** The data venue SHALL be configured once, for every instrument (ADR-0021); WHEN Tastytrade is linked, DXFeed SHALL own option quotes, Greeks and option history, with IBKR as a named fallback.
- **REQ-MD-005** 2-minute, 5-minute and 15-minute bars SHALL each be built from ticks or vendor candles of their own timeframe; a bar SHALL NOT be assembled from bars of a shorter timeframe.
- **REQ-MD-006** WHEN two bars exist for the same contract, timeframe, price basis and bar time, the bar with the higher origin rank SHALL win (live > vendor history > snapshot); bars of different price bases SHALL NOT be merged or mixed in any indicator, VOG check or backtest.
- **REQ-MD-007** The system SHALL retain 5 trading sessions of option bars per subscribed contract, reseed every 2 minutes between 09:25 and 09:43 ET, and top up every 30 minutes.
- **REQ-MD-008** Price rounding SHALL use the instrument registry's tick grid with integer arithmetic, and a price already on a tick SHALL remain unchanged.
- **REQ-MD-009** All indicators (EMA, SMA, Heikin-Ashi, Veera Moxy, HMA, RSI, MACD, ADX/DI, Stochastic, VWAP, ATR) SHALL come from one library, SHALL update incrementally per tick or bar, and SHALL match golden values captured from V1.
- **REQ-MD-010** The MarketHub SHALL compute per instrument: ATM IV, IV rank, HV20, expected move, put/call ratio, GEX profile and walls, strike zones, approximate max pain and the Moxy aggregate over Δ10–70.
- **REQ-MD-011** WHEN the engine boots, new entries SHALL stay blocked until the active instrument's underlying is fresher than 5 s, the chain snapshot covering each enabled lane's delta band is complete, and the exact contract an entry would use is execution-qualified (REQ-MD-015).
- **REQ-MD-012** WHEN the owner switches the trading instrument while positions or working orders exist on the current one, the system SHALL return a conflict list (HTTP 409) and, after confirmation, SHALL keep protection pinned to the original contracts.
- **REQ-MD-013** WHEN the underlying feed lags the option chain, the system SHALL display a put-call-parity implied underlying, marked as implied.
- **REQ-MD-014** Each quote SHALL carry separate source and receive timestamps for bid, ask, sizes and Greeks, plus the feed epoch and sequence; a side SHALL NOT inherit the age of the other side, and a fresh side SHALL NOT be merged with a stale side into one quote.
- **REQ-MD-015** An entry, a preflight PASS and every stop-ladder rung SHALL require the exact contract's quote to be execution-qualified: both sides present, bid ≤ ask, sizes above zero, each side's source age within `md.exec_quote_max_age_ms` (or unchanged with feed liveness confirmed for that subscription), and the current feed epoch; UI render throttling SHALL NOT affect this check.
- **REQ-MD-017** Expiry cut-offs, last trade times, settlement times and session hours SHALL be read from versioned exchange calendars and the option-series registry for the exact contract, including holidays, early closes and DST; every close-relative rule SHALL be an offset from that calendar close, and a contract without a valid calendar or series record SHALL be refused with `CALENDAR_UNKNOWN`.
- **REQ-MD-016** WHEN the owner holds a direct DXFeed subscription, DXFeed SHALL be usable as a data venue without a linked Tastytrade account.
- **REQ-MD-018** The MarketHub SHALL keep, for every contract in each enabled instrument's scan window, a history state (UNFILLED, FILLING, COMPLETE, GAPPED, LISTED_LATE, VENDOR_UNAVAILABLE) computed from stored bars, where COMPLETE means at least the lane's VOG minimum bars (default 200) of the series' own price basis, history covering the retention window or the contract's listing time, and no unreported gap; the OSS and VOG SHALL evaluate only COMPLETE contracts, and a contract the vendor cannot supply SHALL be named, excluded and never filled with invented, interpolated or other-basis bars.
- **REQ-MD-019** WHEN the engine starts or restarts, it SHALL reload stored bars, recompute every contract's history state from them (never trusting remembered state), and resume filling in priority order (exposure and working orders, shield and strategy contracts, selected instrument, the rest), and SHALL run an immediate catch-up fill when the last completed scheduled run is older than the interval.
- **REQ-MD-020** The engine SHALL run a scheduled history top-up and gap verification for ALL enabled instruments every `md.history.topup_interval_min` (default 30 minutes) while their calendars are open and once before the open, in addition to the 09:25–09:43 ET burst reseed, SHALL run it again after any feed reconnect or epoch change, SHALL persist the time of each completed run, and SHALL raise `marketdata.history_incomplete` when a run does not complete within twice the interval.
- **REQ-MD-021** WHEN the owner switches the active instrument, the engine SHALL at once raise that instrument's contracts to the highest fill priority and refill every gap, SHALL keep every other instrument subscribed, filled and supervised, SHALL block automated and manual entries on the new instrument until its history readiness (REQ-MD-022) is met, and SHALL show the fill progress in the UI.
- **REQ-MD-022** History readiness of an instrument SHALL be the share of fillable contracts in its lane delta bands and selected strike window that are COMPLETE (fillable excludes only LISTED_LATE and VENDOR_UNAVAILABLE contracts, which are listed by name); entries SHALL require `md.history.entry_gate_coverage_pct` (default 100) and the Health page SHALL show readiness, the excluded contracts and their reasons.
- **REQ-MD-023** WHEN DXFeed is connected it SHALL own option history fills for the US markets (the certified provider of each market is selected by REQ-GLB-007) and SHALL repair stale or gapped contracts by re-subscribing and re-requesting only the missing span; WHEN DXFeed is unavailable the named IBKR fallback SHALL fill, shown in the UI; WHEN no vendor can fill a contract, its state SHALL be VENDOR_UNAVAILABLE and entries SHALL be blocked only where that contract is required.

### SIG — Signals

- **REQ-SIG-001** Custom scanners SHALL be declarative definitions (the instrument whose options they signal, call or put, cooldown, and conditions in nested ALL / ANY / NOT groups) built only from the versioned condition catalogue in 12-signals-oss-vog, each condition naming what it looks at (an instrument, the VIX or the option strike) and its own time frame (ADR-0022), and SHALL be created, changed and removed through the Scanner and Strategy Studio lifecycle (REQ-STU-001 … 018).
- **REQ-SIG-002** A scanner with a condition that looks at the option strike SHALL evaluate each strike's own option bars for those conditions and the instruments' bars for the others, through the one evaluator used by strategy gates and VOG (ADR-0022).
- **REQ-SIG-003** WHEN several strikes qualify in one evaluation, the OSS SHALL emit at most one strike per direction, the one nearest the middle of its price band, and SHALL apply its configured `cooldown_seconds` per contract.
- **REQ-SIG-004** A strategy lane SHALL reference its scanners by immutable ScannerId (a name-pattern selector is resolved to explicit ids when validated, REQ-STU-005), and SHALL define Veera rules, direction, strike selection, VOG settings, shield, target %, wealth plan, trade windows, cooldown, max concurrent positions and execution venue.
- **REQ-SIG-005** Strike selection SHALL target a delta with the tolerance table in 12-signals-oss-vog (base 0.03, ATM 0.02, and the named instrument and session cases).
- **REQ-SIG-006** Every signal SHALL produce one Decision record that evaluates gates in this order: session and trade window, signal cooling, strategy rules, strike selection, VOG, sizing, risk rails, mode; each gate SHALL record PASS, FAIL or SKIP with its values.
- **REQ-SIG-007** VOG SHALL evaluate the selected strike's own bars with the checks and defaults in 12-signals-oss-vog (min bars 200, last bar age ≤ 10 min, fresh bars ≥ 8, Moxy, EMA fan, Heikin-Ashi and the optional checks).
- **REQ-SIG-008** WHEN VOG has insufficient data, it SHALL reject the entry; BYPASSED SHALL occur only when bypass is explicitly configured for that lane and SHALL be shown as a badge.
- **REQ-SIG-009** WHEN VOG returns NO_GO, the system SHALL suppress re-evaluation of the same (strategy, strike, direction) for the configured cooldown (default 300 s).
- **REQ-SIG-010** One signal SHALL create at most one trade; duplicate scanner fires SHALL be suppressed by idempotency key.
- **REQ-SIG-011** The sizer SHALL compute quantity from the wealth plan's capital level, allocation %, live option price and multiplier with the configured rounding; WHEN the order price moves more than one tick after sizing, the system SHALL size again.
- **REQ-SIG-012** Risk rails (max daily loss, max open positions, max per-contract quantity, max orders per second, fat-finger band against the NBBO, broker buying power after committed reservations, kill switch) SHALL gate new entries and SHALL NOT block protection or exits; a rail SHALL refuse with a reason and SHALL NOT silently reduce the quantity the wealth model chose.
- **REQ-SIG-013** Signal cooling SHALL be keyed by (lane, scanner, symbol, direction) so CALL and PUT cool independently.
- **REQ-SIG-014** Veera rules SHALL be condition groups built from the same condition catalogue as scanners and VOG, offered as editable presets, with one default per sub-option (ADR-0022).
- **REQ-SIG-015** The trend decision gate and VIX regime SHALL be available as Veera rules and SHALL be displayed on the Manual page.
- **REQ-SIG-017** Profit targets SHALL be configurable per strategy lane, per lane and instrument, per lane and VIX bucket, per instrument and for manual orders, resolved at entry in the order in 12-signals-oss-vog and persisted on the trade with the source that supplied the value; a lane with no resolvable target SHALL NOT be enabled.
- **REQ-SIG-016** WHEN a lane enables after-hours ES-only routing, entries outside RTH SHALL route to ES and the UI SHALL show the redirect.

### PRT — Protection and shields

- **REQ-PRT-001** WHEN the first entry fill is confirmed, the AccountAuthority SHALL create a protection obligation for the filled quantity and SHALL grow it with every further fill, without waiting for the entry order to complete.
- **REQ-PRT-002** Each open long ExposureKey SHALL have exactly one live protective sell; a partially filled protective sell SHALL count as live coverage for its remaining quantity.
- **REQ-PRT-003** Required protection for an allocation SHALL equal its open quantity (the sum of its open lots, already net of exits); WHEN working protection exceeds it, the excess SHALL be cancelled and the CRITICAL alert `protection.over` raised.
- **REQ-PRT-004** Changes to working protection SHALL use the venue's certified `replace_mode` (ATOMIC_AMEND, BROKER_CANCEL_REPLACE) and otherwise CANCEL_THEN_PLACE, placing the new sell only after the old one is confirmed CANCELLED or FILLED; a price change within one tick SHALL NOT be sent.
- **REQ-PRT-005** WHEN protection state is unknown, the AccountAuthority SHALL place nothing and SHALL report `PROTECTION_STATE_UNKNOWN` with the missing evidence.
- **REQ-PRT-006** All protection changes for an ExposureKey SHALL be serialized on its AccountAuthority thread; no protection change SHALL proceed unserialized.
- **REQ-PRT-007** Every system-managed position SHALL be protected by exactly one of Rapid Shield or Day Shield (default), resolved once at entry and persisted on the trade.
- **REQ-PRT-008** The hard stop SHALL be armed at every position age and SHALL read the fresh bid (≤ 15 s), then the broker mark, then the stale bid, naming the source used; WHEN the configured level is outside (0, 1), the last valid level SHALL be used, then the code default.
- **REQ-PRT-009** Shield rules SHALL evaluate on every quote for held contracts and on a 100 ms timer, in the order defined in 13-protection-shields.
- **REQ-PRT-010** Shield rule state (time stop fired and branch, profit lock, soft stop, extension, excursion) SHALL be journaled and SHALL be restored before the first evaluation after a restart.
- **REQ-PRT-011** Every stop exit SHALL use the stop ladder: limit at bid minus 2 ticks, repriced from the fresh bid every 1 s three times, never upward, then market; missing evidence SHALL go straight to market with its reason named.
- **REQ-PRT-012** Shield hold times SHALL be measured in market time.
- **REQ-PRT-013** USER_MANAGED positions SHALL receive no automatic protection, shield action, repricing or close, except a target sell when the owner enables TRG; WHEN the owner sets PROTECTION_ONLY, shields SHALL apply.
- **REQ-PRT-014** Protection SHALL run from the venue SYNCING state onward; new entries SHALL require the venue READY state.
- **REQ-PRT-015** The system SHALL refuse any new or larger sell that would make the executable sell quantity exceed the allocation's open quantity or the ExposureKey sell bound, with `SELL_WOULD_EXCEED_LONG`; the executable sell quantity SHALL be the sum of the remaining quantity of every distinct native sell order in SUBMITTING, UNKNOWN, ACKED, PARTIAL, CANCEL_PENDING or REPLACE_PENDING, and only one native order under a pending certified in-place amend SHALL count as the larger of its old and new remaining quantity.
- **REQ-PRT-017** The ExposureKey sell bound SHALL be the execution-confirmed ledger long, limited by the broker long only when that broker position was observed after the last execution on the key; a broker snapshot older than the newest fill SHALL NOT block or delay protection.
- **REQ-PRT-018** WHEN the executable sell quantity already exceeds the long, the system SHALL enter OVERLAP_DETECTED: quarantine the ExposureKey, send no further sell, cancel every sell except the oldest acknowledged one, and raise the CRITICAL alert `protection.sell_overlap`.
- **REQ-PRT-016** WHEN a CANCEL_THEN_PLACE replacement has no terminal confirmation within `protection.replace_gap_max_ms`, the system SHALL place nothing new, mark the old order UNKNOWN, quarantine the ExposureKey and raise the CRITICAL alert `protection.replace_stuck`.

### SPR — Spreads

- **REQ-SPR-001** The system SHALL support credit spreads, vertical debit spreads and iron condors (enabled by default) and straddles and strangles (disabled by default).
- **REQ-SPR-002** A spread SHALL be one trade plan with n signed legs, net credit or debit, width, multiplier and maximum loss.
- **REQ-SPR-003** Spreads SHALL be sent only as native venue combo orders; WHEN the venue cannot send the combo natively, the system SHALL refuse with `COMBO_UNSUPPORTED` and SHALL NOT leg in.
- **REQ-SPR-004** Spread exits SHALL support take-profit (default 50%), stop-loss (default 100%), end-of-day close (default 10 minutes before the contract's calendar close), gamma shield (default 30 min before close) and breach shield.
- **REQ-SPR-005** A spread close price SHALL satisfy 0 ≤ price ≤ width + tolerance; otherwise the system SHALL raise `INVALID_SPREAD_CLOSE_PRICE` and keep the plan open.
- **REQ-SPR-006** Spread P&L SHALL be computed only from per-leg executions.
- **REQ-SPR-007** WHEN leg quantities diverge, the plan SHALL enter LEG_EXPOSURE_ALERT, cancel the combo remainder at once, block spread entries on that account, and raise the CRITICAL alert `spread.leg_exposure` repeatedly until acknowledged.
- **REQ-SPR-008** Spread trades SHALL be owned by the Spread Desk lifecycle; single-leg shields, single-leg protection targets, single-leg statistics and the single-leg open-positions rail SHALL NOT act on or include a spread or any of its legs.
- **REQ-SPR-009** WHEN a spread strategy lane names a wealth plan, the system SHALL size the spread from that plan's sizing capital and allocation divided by the combo's maximum loss per unit (credit: (width − credit) × multiplier; debit: debit × multiplier), and SHALL post the spread's net P&L to that plan exactly once at CLOSED_FINAL.
- **REQ-SPR-010** A manual spread SHALL post its net P&L to the wealth plan chosen in the ticket, defaulting to the active plan, and SHALL use the quantity the owner entered.
- **REQ-SPR-011** Spread statistics SHALL be computed only from spread receipts and shown only on the Spreads page.
- **REQ-SPR-013** Before every automatic buyback order the system SHALL confirm from a broker position observed after the last execution that the leg is still short, SHALL size the buy so it cannot open a long, SHALL require no competing buy on the ExposureKey, the exact series and an execution-qualified quote, and SHALL send nothing and keep alerting when any check fails.
- **REQ-SPR-012** Automatic buyback of an uncovered short leg SHALL be off by default and SHALL run only on a venue and account whose prerequisite conformance cells are CERTIFIED and for which the owner enabled it with an audited, re-authenticated command; WHEN enabled and a LEG_EXPOSURE_ALERT is not answered within `spread.leg_exposure_owner_window_s`, the system SHALL buy back only the uncovered short quantity through the stop ladder and SHALL NOT open, sell or leg into any other position.

### WM — Wealth models

- **REQ-WM-001** The system SHALL provide the plans WM231K ($1,000), WM232K ($2,000), WM235K ($5,000), WM2310K ($10,000) and WM2320K ($20,000), each with a weekly ladder.
- **REQ-WM-002** Wealth capital SHALL change only through wealth postings written in the same journal transaction as the trade's CLOSED_FINAL or the owner's audited action.
- **REQ-WM-003** Book capital SHALL equal opening balance plus Σ money postings; sizing capital SHALL equal book capital plus sizing credit.
- **REQ-WM-004** WHEN a loss would take working capital below the week-1 seed, the full loss SHALL be posted and the shortfall SHALL be posted as PLAN_FLOOR_CREDIT.
- **REQ-WM-005** Trades in the DRY book or produced by a simulated venue SHALL NOT post to wealth.
- **REQ-WM-006** Replaying the journal SHALL apply each wealth posting exactly once.
- **REQ-WM-007** Withdrawals, resets and manual adjustments SHALL be owner commands with a reason, recorded as wealth postings.
- **REQ-WM-008** Every wealth posting SHALL record the trade structure (SINGLE or SPREAD) and the lane, so plan views can separate single-leg and spread results.
- **REQ-WM-009** Plan-floor credit and sizing credit SHALL NOT count as buying power; an entry sized above the broker's buying power after committed reservations SHALL be refused with `INSUFFICIENT_BUYING_POWER`, and the UI SHALL show book capital, sizing credit and broker buying power as separate numbers.
- **REQ-WM-011** For every week of a selected plan the system SHALL produce a Plan Statement in which `opening book + Σ net trade P&L (fees included, corrections included) + Σ deposits and adjustments − Σ withdrawals = closing book` to the cent, each term a sum of journal postings, the week's closing book equal to the next week's opening book, and sizing credit shown apart from book capital.
- **REQ-WM-012** WHEN a trade or entry differs from what the strategy or plan specified (refused by a risk rail, refused for buying power, partly filled, tick-snapped, quantity rounded, target changed by a shield), the system SHALL record a PLAN_DEVIATION with its kind, the planned and executed quantities and dollars and its reason, and the Wealth page SHALL show planned and executed side by side.
- **REQ-WM-013** The system SHALL show each plan's journey state (ON_PLAN, AHEAD, BEHIND, FLOOR_ENGAGED, RECONCILING, COMPLETE) derived from postings only; COMPLETE SHALL mean the final week's roll was posted, and the system SHALL NOT state or imply that completion, profit or any week's target is assured.
- **REQ-WM-014** Every rule that turns actual results into the next week's numbers (advance, held, withdrawal, roll) SHALL be data in the plan's content pack with a worked example per plan, SHALL use integer micro-dollar arithmetic rounded to the cent with remainders kept in capital, and SHALL be verified against an independently written reference calculator that does not share engine code.
- **REQ-WM-010** Ladder notes (for example the V1 text "GUARANTEED WEEK") SHALL be shown as plan-template labels, never as a promise of returns.

### DRY — Dry Run and modes

- **REQ-DRY-001** The system SHALL keep one Dry Run switch per environment (paper, live). The paper switch SHALL persist across restarts. WHENEVER the engine starts (boot, restart, update restart or crash recovery) and any live account is linked, it SHALL set live Auto Dry Run ON and the live manual route to SIM, whatever was saved; the owner SHALL leave that state only with an explicit Go Live command (REQ-DRY-010), and the Go Live state SHALL NOT survive a restart.
- **REQ-DRY-002** The Dry Run command SHALL require an explicit `enabled` value with no default; WHEN turning Dry Run off in live, the UI SHALL require a confirmation step.
- **REQ-DRY-003** WHEN Dry Run is ON, automated entries SHALL run the full pipeline and SHALL send the entry intent to the SimBroker, which fills at the intent limit; the simulated trade SHALL close at its entry price.
- **REQ-DRY-004** Dry Run trades SHALL be journaled in the DRY book, shown in Analytics, Spreads and Trade Story with a 🧪 badge, and SHALL NOT appear in Portfolio, wealth or broker reconciliation.
- **REQ-DRY-005** Auto Dry Run SHALL NOT block owner cancels or modifies, or protection and exits of real broker exposure; manual orders SHALL follow the manual route (REQ-DRY-009), not Auto Dry Run.
- **REQ-DRY-006** WHEN Dry Run is ON in any environment, operational alerts SHALL carry a 🧪 DRY RUN badge.
- **REQ-DRY-007** WHEN Dry Run is ON, automated spreads SHALL be simulated through the SimBroker as combos.
- **REQ-DRY-010** Go Live SHALL be an owner command that requires re-authentication (password, and TOTP when enabled) and a typed confirmation naming every live broker account it enables; it SHALL be journaled, SHALL apply to the live environment only, and SHALL be refused while the platform is not READY. Turning Dry Run back ON SHALL need no confirmation.
- **REQ-DRY-009** The system SHALL keep a persisted per-environment manual route, `ACCOUNT` or `SIM`, independent of Auto Dry Run; changing it to `ACCOUNT` in live SHALL require re-authentication, and the first live manual order after install or a route change SHALL be refused with `MANUAL_ROUTE_UNCONFIRMED` until the owner confirms the route.
- **REQ-DRY-008** The system SHALL offer `auto_dry_run_after_live_trade`, default off, which turns Dry Run on after a live trade reaches CLOSED_FINAL.

### ALR — Alerts

- **REQ-ALR-001** Alerts SHALL be created only from committed journal events.
- **REQ-ALR-002** Alerts SHALL be routed through three lanes (critical, trade, info), each with its own bounded queue and quota.
- **REQ-ALR-003** A slow or failing alert provider SHALL NOT delay any fill handling, protection or journal write; a full queue SHALL record the alert as SUPPRESSED with a reason.
- **REQ-ALR-004** Telegram SHALL be paired to this install's owner with a single-use token, and email destinations SHALL be verified before use.
- **REQ-ALR-005** Messages SHALL be rendered from typed templates with per-channel escaping, and account numbers SHALL be masked in external messages.
- **REQ-ALR-006** Alerts SHALL be rate-limited and deduplicated per (event, channel), and every delivery attempt SHALL be audited with one of QUEUED, SENDING, SENT_TO_PROVIDER, RETRY_SCHEDULED, FAILED_PERMANENT, SUPPRESSED.
- **REQ-ALR-007** The alert catalogue SHALL contain the event keys listed in 17-alerts, each with a fixed default severity.
- **REQ-ALR-008** The owner SHALL be able to enroll several receive-only recipients per channel; each SHALL be verified before use and SHALL have no command authority.
- **REQ-ALR-009** SMS SHALL exist as a channel interface with a mock-only adapter in V2.0; no SMS SHALL be sent until consent, opt-out and a certified provider are in place.

### CFG — Configuration

- **REQ-CFG-001** Every configuration field SHALL be declared once in the config manifest, from which the engine struct, the UI validation schema, the UI form and the reference docs are generated.
- **REQ-CFG-002** Every manifest field SHALL be read by the engine, verified by a schema-coverage test in CI.
- **REQ-CFG-003** Configuration changes SHALL follow draft → validate → apply → effective, producing a new version with an audit record; the owner SHALL be able to roll back to any earlier version. A rollback, import or content-pack update SHALL NOT resurrect a retired or archived scanner or strategy (REQ-STU-010).
- **REQ-CFG-004** Each field SHALL declare an activation class: HOT, NEXT_TRADE, NEXT_FLAT or RESTART.
- **REQ-CFG-005** Each trade SHALL store the config version it entered under; a later change SHALL NOT alter an open trade's parameters.
- **REQ-CFG-009** Every trade SHALL persist a ConfigReceipt written in the same journal record as its entry decision: the config version and hash, the resolved value of every setting that influenced the decision, sizing and exits (lane rules, strike tolerance, VOG settings, shield, target with its source, wealth level, allocation %, rounding mode, caps, windows, cooldown), and the observed value each gate compared against it.
- **REQ-CFG-010** WHEN the engine changes a configured value to a legal one (tick snap, quantity rounding, a configured cap, a venue increment), it SHALL record an adjustment with the configured value, the applied value and a registered reason; the engine SHALL NOT silently clamp, substitute a default, or ignore a setting, and a missing or invalid value SHALL refuse the action with a named reason.
- **REQ-CFG-011** Every manifest field SHALL have a behavior test that changes the field and observes the specified effect; the UI SHALL show saved, effective and open-trade versions separately and SHALL NOT show a setting as active until the engine has acknowledged it effective.
- **REQ-CFG-006** The configuration SHALL contain the sections Brokers & Routing, Instruments, Scanners, Option Strike Scanners, Strategies, Shields, Spreads, Wealth Models, Risk Rails, Alerts, Mode, Updates & Backups and Owner Profile.
- **REQ-CFG-007** Configuration export and import SHALL use a signed bundle, and import SHALL be validated before apply.
- **REQ-CFG-008** Each manifest field SHALL declare a level, basic or advanced; each section SHALL have at most 12 basic fields, and the UI SHALL show basic fields first with advanced fields collapsed.

### STU — Scanner and Strategy Studio (P0; ADR-0020, D-33). Fully configuration-driven; a new rule primitive is the only thing that needs code
- **REQ-STU-001** Every scanner and every strategy SHALL have an immutable id assigned at creation and never reused (a deleted id stays reserved), a display name that may change, a definition version, an owner (PrincipalId), a lifecycle state and a definition validated against the rule catalogue.
- **REQ-STU-002** The owner SHALL be able to create, duplicate, rename, edit, validate, preview, activate, pause, resume, delete and restore scanners and strategies entirely from the Configuration UI, with no code change, no engine restart and no manual database action, whenever the definition is composed from supported rule primitives.
- **REQ-STU-003** A definition SHALL be built only from the versioned rule catalogue: indicator and condition primitives with bounded parameters, timeframes, instruments, and nested ALL / ANY / NOT groups within the configured depth; the UI builder SHALL be generated from the catalogue, and adding a new primitive SHALL be the only change that needs Rust code, a unit test and a golden test.
- **REQ-STU-004** Rule evaluation SHALL use completed bars only, SHALL treat missing or insufficient data as SKIP and never as PASS, SHALL evaluate groups in a documented deterministic order, and SHALL record every condition result in the Decision (REQ-SIG-006).
- **REQ-STU-005** A strategy SHALL reference scanners by ScannerId; an optional name-pattern selector SHALL be resolved to an explicit id list when the draft is validated, the resolved list SHALL be stored in the definition version, and a later rename or deletion SHALL NOT change which scanners a version uses without a new validated version.
- **REQ-STU-006** A definition change SHALL follow draft → validate → preview → apply → effective with an acknowledged version; an invalid or unsupported definition SHALL be rejected with a named reason, and preview SHALL run the draft read-only on recorded bars, placing no order and sending no message.
- **REQ-STU-007** Apply SHALL atomically replace the active evaluation plan with an immutable plan carrying a plan epoch; every signal and EntryIntent SHALL carry its strategy id and version, its originating scanner id and version, its decision id and the plan epoch, and the AccountAuthority SHALL refuse an EntryIntent whose strategy or scanner is not ACTIVE at the version in the current plan, so no stale evaluation or pending signal creates a trade after deactivation or edit.
- **REQ-STU-008** Deleting a scanner SHALL stop its evaluation jobs, release its market-data subscriptions (a subscription needed by another active consumer SHALL remain), invalidate its pending signals, clear its cooldown state, caches and temporary state, remove it from strategies and alert routes, and remove it from the active lists and effective configuration.
- **REQ-STU-009** Deleting a strategy SHALL stop new entries at once and SHALL NOT abandon any open position, working order, Shield or exit: each open trade SHALL continue under the config version and ConfigReceipt recorded at its entry (REQ-CFG-005), and the strategy SHALL stay RETIRING while any obligation exists, including a PLANNED trade, an entry order that is unsent-and-claimed, working, cancel-pending or UNKNOWN, a trade not yet CLOSED_FINAL and a receipt not FINAL, and SHALL become ARCHIVED only on evidence and never on a timer.
- **REQ-STU-010** A retired, archived or purged definition SHALL NOT become active again after an application restart, crash recovery, journal replay, config rollback, config import or content-pack update; it SHALL return only through an explicit, authenticated restore command that creates a new DRAFT which passes validation and apply again.
- **REQ-STU-011** Deletion SHALL remove operational residue only: trades, executions, decisions, ConfigReceipts, journal records and audit history SHALL be kept immutable, the archived definition SHALL stay readable at each version referenced by a record, and a definition that was ever applied SHALL be kept as a read-only tombstone with every version for ever; a definition MAY be purged only when it was never applied and the single canonical purge predicate (10 §3b) finds no reference in state, configuration, plans or the journal, leaving its id reserved.
- **REQ-STU-012** Before deleting, the UI SHALL show the dependency inspection: the scanners, strategies, alert routes, open trades, working orders, Shields and subscriptions affected; the delete command SHALL carry the token of that inspection, whose structural part SHALL be re-checked inside the serialized ConfigAuthority step that journals the change and SHALL be refused with DEPENDENCIES_CHANGED when it has changed, while obligations SHALL be recomputed at the account barrier and SHALL NOT be taken from the inspection.
- **REQ-STU-013** Every evaluation job, subscription, timer and cache owned by a scanner or strategy SHALL be registered in a resource ledger under its id; after retirement the ledger SHALL hold nothing for that id, claims SHALL be sets so that releasing a claim twice has no further effect, obligation holders SHALL own their own claims, and an invariant SHALL report and repair any orphan once cleanup has completed or its deadline has passed.
- **REQ-STU-014** The number of definitions, active scanners, conditions per scanner, group depth and preview sessions SHALL be bounded by configurable quotas, and a creation or activation beyond a quota or beyond the market-data slot capacity SHALL be refused with a named reason.
- **REQ-STU-015** Rename SHALL change only the display name and SHALL NOT change the evaluation plan; duplicate SHALL create a new id with a copied definition as DRAFT and SHALL NOT share cooldown, history or runtime state with its source.
- **REQ-STU-016** The UI SHALL only edit definitions, display validation and preview results returned by the engine, and send lifecycle commands; it SHALL NOT evaluate a rule, hold authoritative lifecycle state or decide whether a strategy may trade.
- **REQ-STU-017** Starter scanners and strategies SHALL be ordinary definitions marked origin TEMPLATE; the owner's edits, pauses and deletions of them SHALL persist, and a content-pack update SHALL NOT overwrite or re-add them.
- **REQ-STU-018** The Studio SHALL have automated tests (T-STU-001 … 048 in 26 §3e) for create, edit, duplicate, rename, pause, resume, delete, shared dependencies, active-trade retirement, crash and restart recovery, rapid changes, rollback, import and repeated create-delete cycles without leaked tasks or subscriptions, and SHALL report a test that ran against the Preview stub as PASSED_ON_STUB and SHALL NOT count it toward certification.
- **REQ-STU-019** Deleting a scanner SHALL NOT edit, remove or re-point any existing definition version, ConfigReceipt or reference; it SHALL write one successor version of each affected strategy in the same plan epoch, with its cause and origin recorded, so that every historical version remains exactly as it was approved and can be replayed.
- **REQ-STU-020** Each lifecycle command SHALL have one linearization point, the journaled activation of its plan epoch, after which an account SHALL judge every EntryIntent under the new plan in the order of its own input ring; unsent entry commands of a deactivated or superseded definition SHALL be revoked by one compare-and-swap against the dispatcher's claim so that a command is never both sent and revoked, commands already claimed SHALL follow the order state machine, and the command SHALL report ACCEPTED, ENTRIES_STOPPED and CLEANUP_COMPLETE as separate acknowledgements.
- **REQ-STU-021** Cleanup SHALL be a reconciliation of the resource ledger to the effective plan and the open obligations that can run repeatedly and be interrupted at any step with the same final result, SHALL record its phase and attempts durably for audit without depending on that record for correctness, and SHALL retry with backoff and report when a step is stuck.
- **REQ-STU-022** A Preview result SHALL state the engine that produced it, REPLAY or STUB; a STUB result SHALL be labelled NOT_EVALUATED and SIMULATED and SHALL NOT satisfy the preview requirement outside the test profile or for activation against a live-environment account.
### API — API and contract

- **REQ-API-001** Every command SHALL carry `command_id` and `idempotency_key` and SHALL answer `202 {command_id}` or `4xx {reason_code, message, evidence}`; outcomes SHALL arrive on the WebSocket.
- **REQ-API-002** Each endpoint SHALL have exactly one owner component, exactly one responsibility and exactly one contract test.
- **REQ-API-003** Query endpoints SHALL read projections only and SHALL NOT trigger state changes.
- **REQ-API-004** The system SHALL expose one WebSocket `/v1/live` with topic subscriptions; each topic SHALL send a snapshot then sequenced deltas, and WHEN a client detects a sequence gap it SHALL resync that topic.
- **REQ-API-005** P&L deltas SHALL be coalesced to at most 10 per second per topic.
- **REQ-API-006** WHEN an order is placed without Quick mode, it SHALL require a single-use preflight token, valid for at most `manual.preflight_token_ttl_s`, bound to venue, account, environment, contract, side, quantity, type, limit, the quote snapshot, the config version and the mode version.
- **REQ-API-007** WHEN a restart is requested between 45 minutes before the earliest regular session open and 15 minutes after the latest calendar close of the enabled instruments (08:45–16:15 ET on a normal day, REQ-MD-017), the system SHALL refuse it unless the request confirms open positions.
- **REQ-API-008** UI types SHALL be generated from the engine's contract types, and CI SHALL fail when they differ.
- **REQ-API-009** Immediately before dispatch, the AccountAuthority SHALL re-check every mandatory gate (risk rails, capacity, price band against the current quote, quote qualification, venue capability and readiness, mode and management policy) for every order, Quick mode included; Quick mode SHALL skip only the confirmation step and the token.

### SEC — Security

- **REQ-SEC-001** The owner login SHALL use an Argon2id password hash with optional TOTP.
- **REQ-SEC-002** The API SHALL bind to 127.0.0.1 only, use an HttpOnly session cookie and enforce CSRF protection on commands.
- **REQ-SEC-003** Broker credentials, tokens, the Telegram bot token and the SMTP password SHALL be stored only in the OS keychain, and logs SHALL be redacted automatically.
- **REQ-SEC-004** No release SHALL ship a database; templates SHALL ship as signed content packs.
- **REQ-SEC-005** Installers, updates and content packs SHALL be signed (ed25519 manifest, Apple notarization, Windows Authenticode) and SHALL be verified before install.
- **REQ-SEC-006** At most one engine SHALL trade a given broker account at a time; a second engine SHALL detect the fence and refuse to trade that account.
- **REQ-SEC-007** Crash reports and telemetry SHALL be opt-in, anonymous, and SHALL NOT contain account numbers or prices.

### REL — Install, update, release

- **REQ-REL-001** WHEN a version tag is pushed, CI SHALL build, test, sign and publish installers for every supported OS and architecture, and update the release manifest.
- **REQ-REL-002** Releases SHALL be published on stable, beta and nightly channels with staged rollout (10% → 50% → 100%) that can be paused.
- **REQ-REL-003** An update SHALL apply only when every account is flat or the market is closed, SHALL back up data first, migrate, run a health check, and WHEN the health check fails SHALL roll back automatically.
- **REQ-REL-004** The engine SHALL run as an OS service (launchd, systemd, Windows Service); closing the UI window SHALL NOT stop protection.
- **REQ-REL-005** A first-run wizard SHALL create the owner, default to paper, and optionally link brokers, pair alerts and import a starter content pack.
- **REQ-REL-006** Content packs SHALL be versioned and installable without an app update, and SHALL NOT overwrite the owner's edits.
- **REQ-REL-007** The owner SHALL be able to create a redacted support bundle (logs, config, journal extract, Doctor report) in one action.
- **REQ-REL-008** The system SHALL make an encrypted backup daily (keeping 14) and before every update, and SHALL restore one in a single action.
- **REQ-REL-009** Doctor SHALL check clock drift, disk space, broker reachability, data entitlements and token expiry, and report each as PASS, WARN or FAIL.
- **REQ-REL-010** The UI SHALL show release notes for the installed version ("What's new").
- **REQ-REL-011** Licensing SHALL sit behind one interface that is disabled in V2.0.
- **REQ-REL-012** Database migrations SHALL be forward-only and SHALL run only after a successful backup.
- **REQ-REL-013** The engine SHALL run in ATTENDED mode (default) or UNATTENDED_ALWAYS_ON mode, which requires AC power and inhibits OS sleep; in every mode the UI SHALL state which protection is engine-side (stops, shields) and stops when the machine sleeps or loses power, and which rests at the broker.
- **REQ-REL-014** Review and distribution bundles SHALL be produced from version control (`git archive`) and SHALL NOT contain dependency folders, build output, test results, tool caches or OS metadata.

### UI — User interface

Pages and ownership are defined in 28-product-and-pages. The running UI in `ui/` is the reference layout.

Shell and global rules

- **REQ-UI-001** The UI SHALL keep V1's visual language as implemented in `ui/` (ADR-0013), with one gold `#c9a84c`; V2 additions SHALL use the same tokens.
- **REQ-UI-002** The sidebar SHALL list Health, Trade Story, Portfolio, Positions, Wealth, Analytics, Manual, Spreads and Config in that order (28 §1), the landing page after login SHALL be Health, and pages deferred by D-14 SHALL NOT appear.
- **REQ-UI-003** The SystemControlBar SHALL show the environment pill (`PAPER` or `LIVE`), the Auto Dry Run chip (`AUTO: DRY RUN`, `AUTO: PAPER ORDERS`, `AUTO: REAL ORDERS`), the manual route badge (16 §6), engine online state, the Dry Run toggle, Restart, Shutdown and Sign out.
- **REQ-UI-004** Every page SHALL show its title and page-specific chips only; brand, environment, engine link, Dry Run, alerts, clock and session controls SHALL appear once, in the global top bar, in the tones neutral, live, warn and offline.
- **REQ-UI-005** WHEN the UI runs on fixture or mock data, it SHALL show the permanent banner `SIMULATED DATA — NO LIVE TRADING / NO MESSAGES SENT`.
- **REQ-UI-006** Visited pages SHALL stay mounted and hidden, and a cached page switch SHALL render within 100 ms.
- **REQ-UI-007** WHEN the UI loses its engine connection, it SHALL show a banner stating the time since data froze and that it is the engine link, not the broker, and SHALL disable every command control.
- **REQ-UI-008** Each object list (positions, spreads, working orders, closed trades, decisions, accounts, settings) SHALL be shown as a full table on exactly one owning page; other pages SHALL show at most a count or a short summary that links to the owning page.
- **REQ-UI-009** Open spreads, spread orders and spread history SHALL be listed only on the Spreads page; the Manual page carries a one-line spread summary linking to Spreads and MAY also offer V1's spread ticket (V2 offers it on the Spreads page as Quick spread, REQ-UI-028); spreads SHALL NOT appear on Positions, in Analytics trade history or in single-leg statistics, and Spreads SHALL NOT show single-leg trades.

Login

- **REQ-UI-010** The Login page SHALL ask for username, password and, WHEN enabled, a TOTP code; after 5 failed attempts it SHALL delay further attempts by 30 s and say so; on first install it SHALL run the first-run wizard once (owner, mode, brokers, alerts, starter pack).

Health

- **REQ-UI-011** The Health readiness strip SHALL show engine mode, each linked broker, the feed of each tradeable instrument, option-history readiness, Dry Run and the kill switch; WHEN automated entries are blocked it SHALL state the blocking reason and its scope.
- **REQ-UI-012** The Health page SHALL show today's net P&L (realized plus open), daily loss used versus the daily loss limit, open positions, open spreads, working orders and active-plan week progress, each linking to its owning page.
- **REQ-UI-013** The Health page SHALL show a live event feed filterable by type, the last 5 closed trades and the alerts that need acknowledgement.
- **REQ-UI-014** The Health page SHALL open a Diagnostics drawer with invariants, latency per stage, alert delivery, storage and the Doctor report.

Manual (Scalper Grade)

- **REQ-UI-015** The Manual page SHALL contain instrument tabs (SPX, SPY, ES, NQ, QQQ, IWM), the underlying chart, the option chain, the order ticket and a strip of working orders and positions for the selected instrument only; it MAY offer V1's spread ticket (REQ-UI-009).
- **REQ-UI-016** The option chain SHALL show calls (Δ, bid, ask), strike and puts (bid, ask, Δ) with ATM marker, Moxy marker, spread width pill (T/M/W), chart button, position and order markers, chain health and re-center; clicking a row side SHALL load that strike and right into the ticket.
- **REQ-UI-017** The ticket SHALL provide CALL/PUT with flip, delta presets 0.10–0.50 with the configured default preselected, a strike card with tick age, BID → ENTRY → TARGET, discount presets, capital with cost bar, quantity AUTO/MAN, target presets, TRG and LMT/MKT.
- **REQ-UI-018** The ticket SHALL run preflight on every ticket or quote change (debounced at most 150 ms) and show each check inline; BUY SHALL be enabled only when every check passes, and otherwise its label SHALL name the first failing check.
- **REQ-UI-019** BUY SHALL require one confirmation step (V1's confirm, or the two-press arm) that shows the full order summary and the manual route destination (REQ-UI-050), in red with `REAL ORDER` when it is a live account; WHEN the bid moves more than one tick between confirmation and send, the UI SHALL NOT send at the old price and SHALL show the new one. WHEN Quick mode is on, the confirmation step SHALL be skipped but the engine's dispatch-time gates SHALL still run (REQ-API-009). Quick mode SHALL NOT be available on a live account: every real order is confirmed.
- **REQ-UI-020** From a BUY press to the command leaving the UI SHALL take at most 50 ms at p99; a quote change SHALL refresh the ticket within 100 ms; the result SHALL show the measured press-to-ack time, then the fill price and the protection state.
- **REQ-UI-021** The Manual page SHALL support the keys `1`–`5` (delta preset), `C`/`P` (right), `↑`/`↓` (strike), `B` (arm), `Enter` (send), `Esc` (disarm or close), `X` (exit the selected position, with confirm), `Shift+X` (cancel all), `Shift+F` (flatten all), `←`/`→` (instrument) and `?` (legend), all disabled while typing in an input.
- **REQ-UI-022** WHEN an instrument switch conflicts with open exposure, the UI SHALL show the conflict dialog listing it; during a switch it SHALL show a non-blocking switching banner.
- **REQ-UI-023** The underlying chart SHALL offer 2m, 5m, 10m and 15m with EMA21, EMA100, VWAP, Heikin-Ashi and a Moxy panel with MOM, ACCEL and ZERO badges.
- **REQ-UI-024** The option chart modal SHALL show 2-minute Heikin-Ashi candles, EMA 8/21/50, SMA18, Moxy, bid/ask/mid, OHLC and bar count with a VOG-readiness badge.
- **REQ-UI-025** The Modify dialog SHALL offer Bid/Mid/Ask fill, price step on the tick grid, quantity and a live target preview, and SHALL submit only when a value changed.

Positions

- **REQ-UI-026** The Positions page SHALL show a hero strip (net P&L, positions, working orders, if-targets-fill, time to close) and one table of single-leg positions with their working orders nested under each, protection badge (covered, partial n/m, none with reason), shield with next rule and ETA, policy menu, Limit and Market exit, Modify and Cancel, plus Cancel All and Flatten All with confirm.

Spreads

- **REQ-UI-027** The Spreads page SHALL show working spread orders, open spreads and spread history (V1's Spread Command Center sections) with spread statistics. Working spread orders SHALL be listed on the page from the first screen, one line each, with the price as a control in the line (type it, step it by ticks, or take the live mid or natural net price), Apply and Cancel. Each open spread SHALL be one line that shows every leg's live bid and ask, so that five or more spreads and their working orders fit on one screen together with the ticket; opening a line (Manage) SHALL show the legs' fill, result and distance from spot, and SHALL offer Adjust exits (take-profit and stop-loss percentages with the engine's trigger prices and the result at each, recorded on the trade's ConfigReceipt as an adjustment), Close at price (a combo order that waits in working orders until reachable and can be changed or cancelled) and Close now. The page SHALL offer one tile per structure for placing a spread, a structure turned off in Config shown disabled with the reason.
- **REQ-UI-028** The spread ticket SHALL be on the Spreads page at all times (not a dialog) and SHALL offer the structures enabled in config, side, short-strike delta, width presets and a strike-by-strike nudge, a legs preview with live quotes, NATURAL / MID / custom net price with tick steps, a size chosen as the dollars the owner is willing to lose (the quantity rounded down to fit), a typed number of spreads, or a wealth plan's sizing capital, the quantity and what it risks, maximum loss, maximum profit, breakevens, the result at expiry across the price of the underlying drawn as a curve, and the wealth plan the result will count toward; it SHALL show `COMBO_UNSUPPORTED` before submit for a venue without native combos, and submit with the two-press confirm.
- **REQ-UI-029** The open-spreads section SHALL show per spread the net entry, net now, P&L, percent of maximum profit, maximum loss, distance from each short strike to spot in points and in expected moves, each exit rule with its trigger level and armed state (never `NO EXIT` while engine exit rules are armed), breakevens, a Close Combo action and a leg drawer.
- **REQ-UI-030** The Spreads page SHALL show the spread statistics in 28-product-and-pages §5; spread decisions SHALL appear in the Trade Story decision log filtered to spread lanes.
- **REQ-UI-031** The spread history section SHALL list closed spreads with legs, per-leg fills, net P&L, exit reason and receipt status, and open the Trade Story for a row.

Portfolio

- **REQ-UI-032** The Portfolio page SHALL show one card per broker account with net liquidation, cash, buying power, today's P&L, positions and day trades left, and a "not linked" state.
- **REQ-UI-033** The Wealth page SHALL reproduce the V1 Wealth Milestone Tracker: hero strip (sizing capital, stage and ladder, book capital, next target, week grade, overall ring), stage progress bar with T1/T2/T3 markers, the Wealth Growth Plan table with V1 columns, colours and milestone glyphs, week P&L tracker, phase breakdown, plan summary, wealth curve and stats strip, plus the wealth journal with single-leg and spread postings marked and a withdrawal action; Portfolio SHALL show only a plan summary that links to it; the page SHALL show book capital, sizing credit and broker buying power as separate numbers (REQ-WM-009).

Trade Story and Analytics

- **REQ-UI-034** The Trade Story page SHALL show the scanner board (scanner × instrument with state, last fire and cooldown), each scanner linking to its Config entry.
- **REQ-UI-035** The Trade Story page SHALL show the signal tape and the decision log with outcome, the failing gate and its named reasons, and open a decision drawer with every gate's PASS, FAIL or SKIP and values.
- **REQ-UI-036** The Health page SHALL show a market-context strip (VIX regime, expected move, ATM IV and IV rank, GEX walls, approximate max pain, Moxy aggregate, option-data readiness), and the option chart SHALL shade bars by origin.
- **REQ-UI-037** The Analytics page SHALL show the actionable statistics in 28-product-and-pages §5 for a chosen date range and book, each with the decision it informs.

- **REQ-UI-038** The Analytics page SHALL NOT repeat the trade list (owner decision 2026-11-15: it is statistics only; a second list of the same trades is clutter). Closed single-leg trade history lives in Portfolio (trade log with paging and CSV export) and in the Trade Story Trade List (filters, each trade opening its story); every closed trade shows its receipt status PROVISIONAL, FINAL, REVISED or VOID. Analytics SHALL still say how many provisional receipts it has not counted yet.
- **REQ-UI-039** Every trade SHALL open a Trade Story drawer listing in order its decision gates, scanner, greeks at entry, orders, fills, fees, protection and shield events, exit reason, receipt revisions and config version, each with an ET timestamp.

Configuration

- **REQ-UI-040** The Config page SHALL group sections under Connect, Trading and System, and SHALL show each setting once, in one place: a setting that is set by another action (a broker's enabled flag, environment and port, which Connect sets; the active wealth plan, which the Wealth page sets) or that is not edited at all (the instrument registry values, Dry Run, the environment, the live manual route and consent states, and structured settings) SHALL NOT be listed as a field. Each field shows a plain-English name, a one-line explanation, its limits in the units shown and when it takes effect; only the important settings of a section are shown, and every other setting sits behind one Advanced control in that section, each with a plain name and explanation; settings that repeat for each instrument, shield, broker or structure are laid out as one table with a row per setting and a column per item. The page offers search, collects edits into one Review & save step that the engine checks as a whole and saves as one new version or none, explains refusals in plain words, and keeps History (versions, restore), export and import. After a save it SHALL show a receipt, confirmed by the engine, that groups each changed setting by when it takes effect (in force now, from the next new trade, when no position is open, after a restart); a change that takes effect only after a restart SHALL be shown as saved but not yet in force and nothing SHALL be called active before the engine says so (REQ-CFG-011).
- **REQ-UI-041** The Connect section SHALL let the owner connect each broker from one card with one button, asking only what that broker needs (IBKR: a port choice that defaults to finding it; Tastytrade: user name and password; Tradier: an access token; Schwab: approval on the broker's own page), with the account type chosen in the dialog and a plain warning for a live account. Secrets SHALL go to the OS keychain only. The engine SHALL refuse a disconnect while a trade is open or working at that broker, a paper account with trades on record becoming live, and a route to a broker that is not connected, each in words. Telegram SHALL pair with the one-time code of 17-alerts §4 (an Open Telegram link carrying the code, a countdown, and detection by polling) and email with an address and a six-digit code; a channel receives alerts only once paired or verified, connecting switches its alerts on, and its on/off switch lives only under Alerts. The Alerts section SHALL show the routing matrix (which alert goes to which channel and whether that channel is on), a per-channel message preview that follows the privacy settings, and Test Send, which says whether the channel is not connected or switched off.

Values, access and mock

- **REQ-UI-042** The UI SHALL display absent, null, stale and zero values distinctly; only a confirmed zero SHALL display as 0.
- **REQ-UI-043** Fonts and assets SHALL be bundled locally; the UI SHALL make no request to any host other than the local engine.
- **REQ-UI-044** Every interactive control SHALL be keyboard reachable, labelled for assistive technology, and pass axe checks with no serious violations.
- **REQ-UI-045** The UI SHALL use the instrument registry tick grid for every price input and display, never a hard-coded grid.
- **REQ-UI-046** In mock mode the UI SHALL provide a scenario player and an events drawer showing the event stream.
- **REQ-UI-047** Status SHALL never be shown by colour alone; every coloured state SHALL also carry text or an icon, and every time SHALL be shown in ET.
- **REQ-UI-051** WHEN the engine is in live with Dry Run ON because it just started, the top bar SHALL show `LIVE · AUTO: DRY RUN · STARTED SAFE` with a Go Live button that opens the confirmation of REQ-DRY-010 listing each live account; the UI SHALL NOT offer Go Live in the paper environment.
- **REQ-UI-052** Trade Story SHALL show each trade's ConfigReceipt and a configured-versus-executed comparison with every adjustment; the Wealth page SHALL show the Plan Statement per week, the plan-versus-actual variance in dollars per ladder row, the journey state and every PLAN_DEVIATION.
- **REQ-UI-053** The Health page SHALL show, per enabled instrument, option-history readiness (REQ-MD-022), the number of contracts filling, gapped, listed late and vendor-unavailable with their names, the history source (DXFeed or fallback), the last and next scheduled top-up and the oldest incomplete contract; the Manual page SHALL show fill progress and the blocking reason after an instrument switch.
- **REQ-UI-054** A closed single-leg trade SHALL offer a study that shows how it was taken: what started it, what checked it, how it was protected and how it ended, the instrument on 15-minute Heikin-Ashi candles with the Hull moving average (21) drawn in two colours by direction, and the option on 2-minute candles with the Manual page's standard lines, with every fill drawn at its exact time and price on both charts. The study SHALL be computed when it is opened, from the stored fills, decision and raw bars; no indicator, transformed candle or image SHALL be stored. At CLOSED_FINAL the engine SHALL copy only the raw bars of the study window into the trade's `trade_windows` record, once and never updated, so a study still opens after the market store's retention has passed (10 §3c).
- **REQ-UI-055** The Options page (D-36) SHALL show, for one instrument at a time chosen from the instruments being watched, what the engine worked out from its option chain under REQ-MD-010: today's signal as the vote of the indicators that can lean (and how many of them voted), IV regime, expected move to the close, put/call premium ratio, gamma exposure with its walls, strike zones with max pain, the Moxy aggregate of the calls and of the puts over Δ10–70, and option data quality from REQ-MD-022 (the same figures as the Dashboard readiness strip). Each card SHALL say what it leans by one stated rule; price (IV) and gamma SHALL NOT be presented as a direction; a figure the engine cannot yet work out SHALL be shown as "—" with the reason, never as zero; a failed refresh SHALL keep the last figures and mark them STALE; and the page SHALL send no order and carry no order control.
- **REQ-UI-050** The Manual ticket and every order row SHALL show the manual route destination (account, masked number, broker, LIVE in red) next to BUY and SELL, the Dry Run chip SHALL read `AUTO: …` to state that it covers automated entries only, and a live-account order confirmation SHALL be red and begin with `REAL ORDER`.
- **REQ-UI-048** The UI SHALL show an order as SENT until the venue acknowledges it, as WORKING (with the venue's status text) after the ack, and as FILLED only on execution evidence; it SHALL NOT say "placed" before the ack, and every order SHALL open its OrderTrace.
- **REQ-UI-049** Before `UI_PROTOTYPE_APPROVED`, `ui/` SHALL contain every V2 addition A1–A17 in 28 §1b, verified by an end-to-end test per addition.

### MOCK — Phase 1 prototype

- **REQ-MOCK-001** The Phase 1 UI SHALL make no network request except to its local dev server, enforced by a network guard and an end-to-end test.
- **REQ-MOCK-002** All UI data access SHALL go through the `IntellectClient` interface, with implementations `fixture`, `mock` and `live` selected by `VITE_DATA_SOURCE`.
- **REQ-MOCK-003** The mock engine SHALL be deterministic: the same seed and scenario SHALL produce the same event stream.
- **REQ-MOCK-004** The mock engine SHALL speak the `/v1/live` envelope (topic, seq, snapshot, delta).
- **REQ-MOCK-005** The mock SHALL provide every scenario in 26-testing, built SPX first, then SPY, ES, NQ, QQQ, IWM.
- **REQ-MOCK-006** The mock AccountAuthority SHALL apply the same ledger, protection, shield and Dry Run rules as this specification.
- **REQ-MOCK-007** Phase 2 SHALL NOT start until the owner types `DESIGN_FROZEN`; slice S4 and every later slice that connects the UI to the engine SHALL NOT start until the owner types `UI_PROTOTYPE_APPROVED`.

### GLB — Global-market seams (ADR-0019, D-32). Design boundaries only; V2.0 ships the US markets and no other region
- **REQ-GLB-001** The domain model SHALL keep broker (venue), market (MIC), exchange, instrument and account as separate types; none SHALL be derived from or stand in for another.
- **REQ-GLB-002** A canonical instrument definition SHALL carry its market (MIC), currency, expiry, trading class, lot size, tick schedule, multiplier, exercise style, settlement style and a versioned mapping to each broker's symbols; a broker symbol SHALL be a mapping and SHALL NOT be an identity, and a contract's identity (typed key including its listing market) SHALL NOT change when another market or routing venue is added.
- **REQ-GLB-003** Every money amount SHALL carry its ISO 4217 currency; the ledger SHALL keep balances per currency with every entry balanced inside its own currency, SHALL record each conversion as two separately balanced currency legs linked by one conversion id through per-currency clearing accounts, with the effective rate and its source kept as evidence, and SHALL apply the fee schedule of the instrument's market.
- **REQ-GLB-004** Trading calendars, session hours, expiry cut-offs and history coverage SHALL be selected by the instrument's market calendar; no engine rule SHALL assume a US time zone, and every time-of-day value SHALL name its IANA zone explicitly (market zone for session rules, the setting's own zone for owner schedules, `owner.timezone` for owner-facing schedules), SHALL NOT take a zone from an instrument by inference, and SHALL reject a clock-time schedule that names none.
- **REQ-GLB-005** Each broker adapter SHALL declare its capabilities, permissions, authentication requirements, pacing limits, order semantics and operational restrictions, and the engine SHALL check that declaration before routing; an unsupported action SHALL be rejected with a reason and SHALL NOT be emulated silently.
- **REQ-GLB-006** Regional regulatory and broker requirements SHALL be expressed as explicit MarketPolicy implementations evaluated before an order is created; WHEN a required authorization or registration is missing the policy SHALL fail closed and entries SHALL be blocked with the reason named.
- **REQ-GLB-007** The history supervisor (REQ-MD-018 … REQ-MD-023) SHALL fill and verify history through the certified provider selected for each contract (series override, then instrument, then market default, validated against entitlements and coverage), SHALL accept any provider that passes certification, SHALL mark only the affected contracts VENDOR_UNAVAILABLE when none qualifies, and SHALL NOT assume one provider for every market.
- **REQ-GLB-008** V2.0 SHALL serve exactly one owner (REQ-G-002), and every account, configuration version and command SHALL carry a PrincipalId so that more than one principal can be added later without changing account authority.
- **REQ-GLB-009** The UI data provider used for prototype testing (`IntellectClient` implementation `mock`, called MockEngineProvider) and the simulated trading venue (`ExecutionVenue` implementation `sim`, called SimBroker) SHALL be separate components with separate interfaces, and neither SHALL import the other.
- **REQ-GLB-010** Design-level tests SHALL show that a second market and currency can be modelled by adding instrument definitions, a calendar, a fee schedule and a MarketPolicy, with no change to the OMS, shield, ledger or strategy code.
### PERF — Performance

- **REQ-PERF-001** Validated signal → broker transport handoff SHALL be p99.9 ≤ 35 ms on the reference workload, counting queue residence, the durable journal flush, encoding and the socket or SDK write; compute stages SHALL also be reported against the stretch targets in 03-latency.
- **REQ-PERF-002** Fill event received → protective order transport handoff SHALL be p99.9 ≤ 35 ms on the reference workload, durable flush included.
- **REQ-PERF-003** A committed event SHALL render in the local UI within p99 50 ms and p99.9 100 ms.
- **REQ-PERF-004** A HOT configuration change SHALL be acknowledged effective within 1 s (p99).
- **REQ-PERF-005** Every decision and order SHALL carry a PipelineTrace of monotonic nanosecond stamps per stage, aggregated into HDR histograms per stage and venue.
- **REQ-PERF-006** CI SHALL fail when an internal p99 regresses by more than 10% against the stored baseline.
- **REQ-PERF-007** The system SHALL measure and display venue class A (broker API) latency per broker, and SHALL report class B (FIX/DMA) and class C (co-located exchange) signal → fill times as observed, conditional benchmarks for marketable orders; no fill time SHALL be guaranteed for any venue class.
- **REQ-PERF-008** Hot-path threads SHALL perform no heap allocation, lock acquisition or system call other than the venue socket write; the durable flush SHALL run on the journal writer thread.
- **REQ-PERF-009** The latency budgets SHALL also be measured under bursts of 10× and 20× the reference quote rate for 60 s, under venue reconnect, and with the durable flush on each supported OS, before the targets are frozen.

### TEST — Testing

- **REQ-TEST-001** Every state machine transition, shield rule, ladder step, tick rounding rule and posting rule SHALL have a unit test.
- **REQ-TEST-002** Property tests SHALL prove: balanced ledger, no oversell, at most one protective order per ExposureKey, duplicate fill has no effect, at most one trade per signal, spread leg conservation and deterministic replay.
- **REQ-TEST-003** Indicators, VOG and the sizer SHALL have golden tests against values captured from V1.
- **REQ-TEST-004** Every V1 incident in 17b-v1-lessons SHALL be a permanent replay fixture.
- **REQ-TEST-005** Each venue adapter SHALL be certified per capability with status CERTIFIED, LIMITED, UNSUPPORTED or NOT_TESTED; every cell SHALL start NOT_TESTED, and UNSUPPORTED or CERTIFIED SHALL be set only with official API documentation and paper-account evidence (IBKR) or owner-approved smallest-size live-order evidence (live-only venues, REQ-G-009).
- **REQ-TEST-006** Fault injection SHALL cover crash before and after journal append, crash during an unacknowledged send, disk full, venue disconnect, feed stall and alert provider down.
- **REQ-TEST-007** CI SHALL contain no skipped or quarantined tests; a confirmed defect SHALL add a permanent test before its fix merges.
- **REQ-TEST-008** Before any live use, V2 SHALL run in shadow mode beside V1 and produce a decision diff report within the agreed tolerance.
- **REQ-TEST-009** Broker and instrument certification SHALL proceed in the order SPX, SPY, ES, NQ, QQQ, IWM.
- **REQ-TEST-010** The UI SHALL have component tests, end-to-end tests for every control and scenario, visual baselines at 1440 and 1280 px, accessibility checks and a render budget test.
- **REQ-TEST-011** Every pull request SHALL answer the 15-question review checklist in 20-invariants.
- **REQ-TEST-012** The marketable-BUY no-fill catalogue in 17b (L-26) SHALL be a permanent replay and venue-conformance suite, and every order SHALL carry an OrderTrace from the displayed quote to the final UI state.
