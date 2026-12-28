# 01 — Scope and requirements

Requirements use the EARS style ("WHEN <trigger>, the <component> SHALL <response>").
Each has a stable ID. Other documents reference these IDs; `scripts/check-spec.mjs` fails on
an undefined, duplicated or retired ID.

## 1. Goal

Intellect V2 is a **compact, dependable, installable 0DTE options trading workstation for one
owner**, configured entirely from its own screens. It runs on the owner's machine (macOS,
Windows, Linux) as one desktop app. **Intellect owns every trading decision. The two brokers
are replaceable adapters that only transport orders and report events.**

Goals in priority order. When two goals conflict, the higher one wins, and a conflict always
resolves toward less exposure. Placing no trade is a correct outcome.

| # | Goal | What it means in practice |
|---|---|---|
| 1 | Evidence before exposure | A strategy trades live only with registered out-of-sample and forward evidence and the owner's signed approval (REQ-RSH-006). No model, backtest or assistant can grant it. |
| 2 | Exact rule adherence | One evaluator serves the scanner, validation, preview, replay, backtest, Dry Run, paper and live. An entry or exit happens exactly as configured, and no filter is ever relaxed to produce a trade (REQ-SIG-018). |
| 3 | Safe execution and truthful accounting | Never leave a long position without its protective sell, never oversell, never invent a fill, never act on unknown state. One risk authority sizes on real capital. One append-only ledger is the only source of money truth. |
| 4 | Small, clean, maintainable code | One owner per concept, one operation per job, no speculative machinery; the rules are enforced by the compiler and CI. |

Two things hold at every priority: the ten screens the owner approved stay, and the app installs
on three operating systems from the first milestone. Speed is measured, not assumed: the 35 ms
handoff target of 03 is a number to meet on evidence, and nothing is optimised before a
measurement shows a miss.

**Fidelity promise (owner, 2026-11-14).** A strategy runs exactly as configured, and a selected
wealth plan is tracked dollar for dollar. V2 promises the **fidelity** of the configuration and
the **arithmetic** of the tracker. It never promises profit, an expected return, or that a plan
will be completed (REQ-WM-013, REQ-RSH-008).

**Scope (closed, ADR-0023).**

| Item | In scope | Excluded (ADR-0023) |
|---|---|---|
| Brokers | IBKR through IB Gateway; tastytrade | Schwab, Tradier, FIX or direct exchange access (ADR-0023) |
| Market data | IBKR; tastytrade's DXLink stream. DXFeed is a data provider, never a broker | Any provider whose access and licence are not recorded in 31 |
| Tradeable instruments | SPX (SPXW options), SPY, QQQ | ES, NQ, IWM, futures options and every other instrument (ADR-0023) |
| Analytics-only | VIX: regime and context, never traded | — |
| Markets, users | United States, one owner | Other regions, several users, licensing, content packs |
| Runtime | Rust backend, Tauri 2 shell, React and TypeScript UI | Python, C++ or Zig code of the project's own; cloud hosting |

**First vertical slice:** IBKR + SPX 0DTE options + VIX intelligence, on simulated execution
first (27).

**Not in V2.0:** AI features (postmortem, discovery, Ask-AI), Charts, Live Feed and Labs pages,
the daily system report, session time machine, mobile companion, SMS, an automated spread lane
(D-05), partial targets and a trailing stop (ADR-0035, 32 §7), the 0DTE option flow panel
(ADR-0035). Also not in V2.0, deferred by D-14: scanner fusion and candidate ranking, Strategy
DNA, pattern mining, a strategy drift monitor, a live-track view, the theatre replay and an
integration-test page. Nothing in this list is
added without an ADR and a new freeze.

## 2. Success criteria

| # | Criterion | Proven by |
|---|---|---|
| S1 | Zero seconds of unprotected exposure beyond the fill → protection budget | `unprotected_exposure_seconds_over_budget` invariant plus replay suite |
| S2 | Ledger drift is 0 after every replay | Property test T-ACC-002 and nightly replay |
| S3 | Signal → transport handoff and fill → protective handoff p99.9 ≤ 35 ms measured, durable commit included, at 1×, 10× and 20× the reference quote rate | Benchmarks and stored histograms (T-PERF-001, T-PERF-002, T-PERF-009) |
| S4 | Every refusal has a reason code and names its missing evidence | Reason registry test T-A-018 |
| S5 | Every config field is read by the engine | Schema-coverage test T-CFG-002 |
| S6 | One tag produces installers for macOS, Windows and Linux, each smoke-tested | CI release job T-REL-001, smoke test T-REL-015 |
| S7 | No strategy version sends a live automated entry without registered out-of-sample and forward evidence and the owner's approval | T-RSH-006 |
| S8 | The evaluator passes its truth tables, and a flipped comparison fails them | T-TEST-013 |
| S9 | One recorded session gives identical decisions, trades and P&L through backtest, replay and Dry Run (REQ-RSH-003) | T-TEST-014 |

## 3. Requirements

### G — General

- **REQ-G-001** The system SHALL install and run locally on macOS (arm64), Windows (x64) and Linux (x64), on the owner's own machine, with no cloud dependency for trading.
- **REQ-G-002** The system SHALL serve exactly one owner per install; there are no roles, shared accounts or other users.
- **REQ-G-003** The system SHALL support exactly two execution venues, IBKR through IB Gateway and tastytrade, plus the built-in simulator, and SHALL run with either, both or neither linked (simulator only); DXFeed data received through tastytrade's DXLink stream is market data and SHALL never be an execution venue (ADR-0023).
- **REQ-G-004** The instrument registry SHALL contain exactly SPX (SPXW options), SPY and QQQ as tradeable instruments in that display order, and VIX as an analytics-only instrument that is never traded and never appears in an order (ADR-0023).
- **REQ-G-006** WHEN two goals conflict, the system SHALL resolve them in the priority order of §1 (evidence, rule adherence, safe execution and truthful accounting, clean code), and a conflict SHALL always resolve toward less exposure; placing no trade is a correct outcome.
- **REQ-G-007** Every backend part written for this product SHALL be Rust; the product SHALL ship no Python, C++ or Zig code of its own and no interpreter (third-party libraries compiled into the binary are listed in 02).
- **REQ-G-008** The V2 build, install and runtime SHALL NOT write to, bind the ports of, or read the secrets or databases of the V1 installation (17b §3).
- **REQ-G-009** Each venue SHALL declare the environments it supports: IBKR paper and live; tastytrade live, with its sandbox used for adapter certification only (31). Every tastytrade account linked for trading SHALL belong to the live environment, SHALL be shown as LIVE everywhere, and SHALL start under the live Dry Run rule of REQ-DRY-001.
- **REQ-G-010** The engine SHALL refuse any venue, instrument or option class outside the closed sets of REQ-G-003 and REQ-G-004 with `OUT_OF_SCOPE`; widening either set SHALL require an ADR and a new freeze.
- **REQ-G-011** Implementation SHALL NOT start until the owner has typed `DESIGN_FROZEN` for this specification, and each milestone of 27 SHALL start only after the owner has approved its task list.

### A — Architecture and authority

- **REQ-A-001** One AccountAuthority per (venue, account, environment) SHALL be the only writer of orders, executions, positions, lots, protection, shield state, trade lifecycle, closure, receipts and ledger postings for that account; every AccountAuthority SHALL run on the one trading-core thread and SHALL keep its state private to its own module (ADR-0031).
- **REQ-A-002** Only venue adapters SHALL call native broker or exchange APIs, and only the AccountAuthority dispatcher SHALL call venue adapters.
- **REQ-A-003** The MarketHub SHALL be the only writer of quotes, chains, Greeks, bars and feed quality; all readers SHALL receive immutable snapshots.
- **REQ-A-004** The ConfigAuthority SHALL be the only writer of effective configuration.
- **REQ-A-005** The ModeController SHALL be the only writer of environment, Dry Run state, kill switch, safety state and global entry gates.
- **REQ-A-006** Scanners, strategy gates, VOG, strike selection and shield rules SHALL be pure functions that return decisions, proposals or protection changes and SHALL NOT mutate state or perform I/O; one evaluator SHALL serve the scanner, validation, preview, replay, backtest, Dry Run, paper and live paths (ADR-0022).
- **REQ-A-007** The journal SHALL be the only source of truth; every other database table SHALL be a projection that can be rebuilt from the journal with byte-identical output.
- **REQ-A-008** Each database file SHALL have exactly one writer thread.
- **REQ-A-009** Every automated exit SHALL be expressed as a change to protection desired-state; shields and the stop ladder SHALL NOT send orders directly.
- **REQ-A-010** The RiskAuthority SHALL be the only component that sizes an entry, applies the risk rails, reserves risk and approves an entry; no other component SHALL change an approved quantity, price or exit term (ADR-0029).
- **REQ-A-011** Each concept (indicator math, tick grid, reason registry, terminal-state set, contract identity) SHALL have exactly one implementation.
- **REQ-A-012** WHEN an AccountAuthority receives the same ordered input twice, it SHALL produce the same output and the same journal records.
- **REQ-A-013** WHEN the AccountAuthority places, cancels or replaces an order, it SHALL write no byte to the venue until the journal record of that mutation has completed a durable flush (`seq ≤ durable_seq`, ADR-0011) or, only while the journal cannot commit and only for the commands 10 §2 lists, until that record is synced in `emergency.log`; it SHALL carry in that record every native identity the venue needs (REQ-A-028), SHALL release each command at most once, SHALL never release a command it has withdrawn, whatever becomes durable later, and SHALL NOT re-send any order after a restart.
- **REQ-A-014** The workspace SHALL contain exactly the eight engine crates core, market, trading, adapters, storage, research, api and runtime, plus the Tauri shell `desktop` and `xtask`, neither of which holds business logic; dependencies SHALL point only downward (core ← market, trading, adapters, storage ← research, api ← runtime ← desktop), `trading` SHALL NOT depend on `adapters`, and both rules SHALL be enforced by a CI architecture test.
- **REQ-A-015** An option SHALL be identified only by ContractId `CLASS:UNDERLYING:YYYYMMDD:STRIKE:RIGHT` (05 §1), where CLASS is the listed option class (for example `SPXW`) and UNDERLYING names the exact underlying; series attributes (settlement, exercise style, last trade time, multiplier, deliverable) SHALL come from the option-series registry keyed by (CLASS, expiry); broker identifiers SHALL be stored only as mappings to a ContractId, and a mapping that resolves to two ContractIds SHALL be refused.
- **REQ-A-016** Prices, quantities and money SHALL be fixed-point integers in the engine and decimal strings on the UI contract; floating point SHALL NOT be used for any of them; every money amount SHALL carry its currency, and V2.0 SHALL accept USD only.
- **REQ-A-017** WHEN a command arrives with an idempotency key already processed, the system SHALL return the original outcome and SHALL NOT apply a second effect.
- **REQ-A-018** WHEN any component refuses an action, it SHALL return a registered reason code together with the evidence that was missing or failed.
- **REQ-A-019** The execution venue SHALL be configured once, for every instrument and lane, and a change SHALL apply to new trades only (ADR-0021). The execution venue and account SHALL be persisted on each trade at creation; WHEN that venue's adapter is unavailable, the system SHALL fail closed and SHALL NOT route to another venue.
- **REQ-A-020** The target percentage resolved at entry SHALL be persisted on the trade; WHEN a persisted target is missing, protection placement SHALL fail closed with `TARGET_PROVENANCE_BROKEN`.
- **REQ-A-021** A trade record SHALL be created only when an order is about to be sent; signal evaluations SHALL be recorded as Decision records, not trades.
- **REQ-A-022** Every runtime invariant SHALL have exactly one tier (HALT, SCOPE, REPORT, HEAL) and the system SHALL apply that tier's response automatically; a HALT-tier breach SHALL latch the HALTED safety state (REQ-SAF-002, 20).
- **REQ-A-023** WHEN a broker reports a position that no trade owns, the system SHALL import it once as origin EXTERNAL with policy UNRESOLVED, and SHALL NOT manage it automatically until the owner assigns a policy.
- **REQ-A-024** The system SHALL keep broker positions per ExposureKey separately from trade allocations (one row per trade, or per spread leg, on an ExposureKey); protection, P&L and closure SHALL use allocations, and reconciliation SHALL compare the broker quantity with the sum of allocations including any EXTERNAL allocation.
- **REQ-A-025** WHEN an order would create allocations of opposite sign on the same ExposureKey (for example a spread short leg on a contract held long by a single-leg trade), the system SHALL refuse it with `OPPOSING_ALLOCATION_ON_CONTRACT`, because the broker would net the two.
- **REQ-A-026** An UNKNOWN order SHALL stay UNKNOWN, keep its risk reservation and count as able to fill until the venue returns working, filled or terminal evidence, or the venue's certified authoritative lookup and execution history prove it was never accepted; the system SHALL NOT abandon an order because queries found nothing within a time limit; an owner action SHALL only acknowledge the risk or record an off-platform resolution after re-authentication, and an off-platform resolution SHALL keep the ExposureKey quarantined and the worst-case risk reserved in a late-fill watch until the venue's certified lookup reports the order itself FILLED, CANCELLED, REJECTED or EXPIRED with all its executions in the ledger, or the contract has expired with every lot's outcome reported and a matching position observed after the settlement-report window; an execution history without fills SHALL NOT end a watch, and an execution for the order SHALL be applied and protected whenever it arrives.
- **REQ-A-028** Each order SHALL keep its Intellect OrderId as its only canonical identity and SHALL map to a per-venue NativeOrderIdentity (native order ID, host IDs, one per broker replace, client reference, connection); a native ID the venue needs before submit SHALL be allocated from a journaled pool and SHALL never be reused or derived by truncating the OrderId, and the UNKNOWN protocol SHALL use only the venue's certified lookup capability.
- **REQ-A-029** AccountRef, ExposureKey, ExecKey, native order identities and exposure reservations SHALL each include venue, environment and account, so that records of different venues, environments or accounts never collide, match or deduplicate each other.
- **REQ-A-030** Option-series records SHALL be append-only and versioned; every order, execution and trade SHALL store the series version it was created under, a deliverable adjustment SHALL be a new option class, and a series change that alters settlement, multiplier or deliverable while exposure is open SHALL be refused.
- **REQ-A-031** Each venue adapter SHALL declare its capabilities, permissions, authentication needs, pacing limits and order semantics, and the engine SHALL check that declaration before routing; an unsupported action SHALL be refused with a reason and SHALL NOT be emulated silently.
- **REQ-A-032** Every time-of-day rule SHALL name its IANA time zone (the instrument's calendar zone for session rules, `owner.timezone` for owner schedules); no rule SHALL take a zone by inference.
- **REQ-A-033** The Rust code SHALL hold no product code that no requirement needs or that repeats existing code, and no test that proves only what another test proves; a file SHALL hold at most 500 lines of product code and a function at most 80, and the build SHALL refuse what is longer, except the entries of one recorded list, which SHALL only shrink (ADR-0059).

### RSK — Risk authority (ADR-0029, ADR-0024, ADR-0042)

- **REQ-RSK-001** An automated entry SHALL pass through exactly three immutable records: a TradeProposal from the signal pipeline (contract, direction, entry and exit terms, strategy and config versions, market snapshot; no risk claim), an ApprovedIntent from the RiskAuthority (the proposal's terms unchanged, plus quantity, the risk reserved and every rail checked), and an order from the AccountAuthority; an intent whose terms differ from its proposal SHALL be refused with `INTENT_TERMS_CHANGED`.
- **REQ-RSK-002** The RiskAuthority SHALL size every automated entry as `floor(risk_capital × risk.per_trade_risk_pct ÷ loss_per_unit)`, where risk_capital is the execution account's real equity limited by `risk.capital_cap` (30 §3), and loss_per_unit is entry limit × multiplier × the shield's hard-stop fraction for a long option (the full premium when `risk.size_on_full_premium` is on) and the maximum loss per unit for a spread; a strategy MAY lower the risk fraction and SHALL NOT raise it. For an automated entry that is judged with a wealth plan (30 §3a) the approved quantity SHALL be the smaller of the quantity these settings give and `floor(free plan capital ÷ (entry limit × multiplier))` of the trade's wealth plan (30 §3a); every bound and rail that depends on the quantity SHALL be judged on the quantity the risk settings give, so that a plan never lets an entry pass that the risk settings alone would refuse.
- **REQ-RSK-003** Sizing SHALL round down only; WHEN the result is below one contract the entry SHALL end as NO_TRADE with `SIZE_BELOW_ONE_CONTRACT`, and WHEN the order price moves more than one tick after sizing the intent SHALL be void and the proposal SHALL be sized again.
- **REQ-RSK-004** An approved quantity SHALL satisfy, for an automated entry, `qty × loss_per_unit ≤ risk budget` (a manual order is not held to this budget, REQ-RSK-007) and, for every entry, `qty × entry limit × multiplier ≤ risk.max_position_cost_pct × risk_capital` and the broker's buying power after committed reservations; otherwise the entry SHALL be refused with `RISK_BUDGET_EXCEEDED`, `POSITION_COST_EXCEEDED` or `INSUFFICIENT_BUYING_POWER` and the evidence.
- **REQ-RSK-005** Every working entry SHALL hold a journaled risk reservation equal to its worst-case loss, released only when the order is terminal with evidence; the RiskAuthority SHALL keep `risk_capital − Σ committed risk ≥ 0` for each account and each book (the real one and the Dry Run book) by itself, where committed risk (open allocations, working entry reservations, UNKNOWN orders, late-fill watches) is rebuilt from the journal on restart, and SHALL refuse approval on a broker summary older than its venue's limit (`venue.{venue}.account_summary_max_age_s`).
- **REQ-RSK-006** An ApprovedIntent SHALL expire after `risk.intent_ttl_ms`; the AccountAuthority MAY refuse an intent for an operational reason (REQ-API-009) and SHALL NOT change its contract, side, quantity, price or exit terms.
- **REQ-RSK-007** A manual order SHALL pass through the same RiskAuthority: the owner's quantity SHALL be checked against every rail except the per-trade risk budget, which sizes automated entries only and is shown in the ticket as information (30 §6), and SHALL be refused with a reason when it breaks one, never resized.
- **REQ-RSK-008** No risk setting SHALL rise automatically, and raising a risk limit SHALL be an owner command with re-authentication. The engine SHALL NOT size above what the risk settings allow. A loss, a withdrawal, a negative correction, a drawdown or a shortfall against a plan SHALL NOT raise the quantity above what the same proposal would have got immediately before it, with the same positions open. A gain SHALL raise it only through real equity and through a stage the book has reached (30 §3a). The engine SHALL NOT force or hurry a trade.

### SAF — Safety states (ADR-0030)

- **REQ-SAF-001** The platform SHALL be in exactly one safety state, NORMAL, DEGRADED or HALTED, derived by the ModeController from platform mode, scoped blocks and invariants, and every action SHALL be allowed or refused exactly as the table in 16 §7 says, with one test per cell.
- **REQ-SAF-002** HALTED SHALL latch: once a HALT-tier invariant has fired, the platform SHALL stay HALTED after the condition recovers and across restarts until the owner issues a re-authenticated Resume command, which SHALL be refused while any HALT condition is unhealthy.
- **REQ-SAF-003** New exposure SHALL be blocked, in the smallest scope that contains the fault (ExposureKey, instrument, account, venue or platform), WHEN market data for the contract or its underlying is stale, WHEN any order or position state at the broker is uncertain, and WHEN reconciliation finds a mismatch; the block SHALL name its reason and scope.
- **REQ-SAF-004** Risk-reducing actions (a sell within the attributable long quantity, a buy that closes an attributable short spread leg, the cancel of an entry order) SHALL be authorized by their own rule and SHALL stay available in every safety state and every Dry Run setting. The one wait that a missing answer of the broker may add to an exit after a start or a lost link is stated in 08 §Venue connection (ADR-0056).
- **REQ-SAF-005** An order acknowledgement SHALL NOT be treated as a fill: positions, lots, protection obligations, P&L and receipts SHALL change only on execution reports identified by ExecKey.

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
- **REQ-ACC-012** A CLOSED_FINAL trade SHALL NOT be reopened; WHEN a quantity-changing execution arrives after FINAL, the system SHALL open a continuation trade linked to it, obligate protection under the original policy and raise a CRITICAL alert.
- **REQ-ACC-013** Expiry, exercise, assignment and cash settlement SHALL be recorded only from broker-reported events with their own ledger postings; a trade holding a contract at its expiry SHALL stay in EXPIRY_PENDING_SETTLEMENT until every open lot's outcome is reported, a delivered stock position SHALL be imported as EXTERNAL/UNRESOLVED with a CRITICAL alert; every single-leg long with automatic close (13 §6), on a physically settled or a cash-settled class, SHALL be exited inside the configured liquidation window before the contract's calendar close, whether it is held when the window opens or comes into it later, except a long on a cash-settled class whose lane holds to settlement, and except while a limit exit rests that the owner ordered after the window had opened, while the exit waits for a named cause, or after a permanent rejection inside the window, each with the CRITICAL alert `position.exit_not_closed` (13 §5 to §5d); and a position the owner manages SHALL NOT be sold by the window, and the owner SHALL be told so by a CRITICAL alert and on the screen.

### MD — Market data

- **REQ-MD-001** Every quote SHALL carry source timestamp (when the venue provides one), receive timestamp, age and quality (LIVE, STALE, DOWN, WARMING, RECOVERING).
- **REQ-MD-002** WHEN an instrument's feed produces no data for more than 15 s, the MarketHub SHALL mark it STALE, re-subscribe and raise an alert; WHEN for more than 60 s, it SHALL mark it DOWN, and the same alert SHALL stay open (ADR-0060).
- **REQ-MD-003** A quote that is unchanged but confirmed live by the feed SHALL NOT be marked stale.
- **REQ-MD-004** The market-data provider SHALL be configured once, for every instrument (ADR-0021), and SHALL be chosen only from providers for which every capability cell the engine depends on (T-CONF-021 … T-CONF-028, and T-CONF-030 for the DXLink stream) is CERTIFIED, or LIMITED with a stated policy, in 31; WHEN tastytrade's DXLink stream is the provider it SHALL own option quotes, Greeks and option history, with IBKR as the named fallback, and the bars of one series SHALL never mix providers.
- **REQ-MD-005** 2-minute, 5-minute and 15-minute bars SHALL each be built from ticks or vendor candles of their own timeframe; a bar SHALL NOT be assembled from bars of a shorter timeframe.
- **REQ-MD-006** WHEN two bars exist for the same contract, timeframe, price basis and bar time, the bar with the higher origin rank SHALL win (live > vendor history > snapshot); bars of different price bases SHALL NOT be merged or mixed in any indicator, VOG check or backtest.
- **REQ-MD-007** The system SHALL retain 10 trading sessions of regular-hours option bars per subscribed contract, reseed every 2 minutes between 09:25 and 09:43 ET, and top up every 30 minutes.
- **REQ-MD-008** Price rounding SHALL use the instrument registry's tick grid with integer arithmetic, and a price already on a tick SHALL remain unchanged.
- **REQ-MD-009** All indicators (EMA, SMA, Heikin-Ashi, Veera Moxy, HMA, RSI, MACD, ADX/DI, Stochastic, VWAP, ATR) SHALL come from one library, SHALL update incrementally per tick or bar, and SHALL match golden vectors whose provenance is the published definition or an independent reference, never V1 output (REQ-TEST-003).
- **REQ-MD-010** The MarketHub SHALL compute per instrument: ATM IV, IV rank, HV20, expected move, put/call ratio, GEX profile and walls, strike zones, approximate max pain and the Moxy aggregate over Δ10–70.
- **REQ-MD-011** WHEN the engine boots, new entries SHALL stay blocked until the active instrument's underlying is fresher than 5 s, the chain snapshot covering each enabled lane's delta band is complete, and the exact contract an entry would use is execution-qualified (REQ-MD-015).
- **REQ-MD-012** WHEN the owner switches the trading instrument while positions or working orders exist on the current one, the system SHALL return a conflict list and, after confirmation, SHALL keep protection pinned to the original contracts.
- **REQ-MD-013** WHEN the underlying feed lags the option chain, the system SHALL display a put-call-parity implied underlying, marked as implied.
- **REQ-MD-014** Each quote SHALL carry separate source and receive timestamps for bid, ask, sizes and Greeks, plus the feed epoch and sequence; a side SHALL NOT inherit the age of the other side, and a fresh side SHALL NOT be merged with a stale side into one quote.
- **REQ-MD-015** An entry and a preflight PASS SHALL require the exact contract's quote to be execution-qualified: both sides present, bid ≤ ask, sizes above zero, each side's source age within `md.exec_quote_max_age_ms` (or unchanged with feed liveness confirmed for that subscription), and the current feed epoch; every stop-ladder rung SHALL require the same of the bid side alone: present, its size above zero, its source age within `md.exec_quote_max_age_ms` (or unchanged with feed liveness confirmed), and the current feed epoch (ADR-0060); UI render throttling SHALL NOT affect this check.
- **REQ-MD-016** DXFeed data SHALL be used only through a channel whose access and licence terms are recorded as verified in 31 (tastytrade's DXLink stream, or a direct subscription the owner holds); a direct subscription SHALL NOT require a linked tastytrade account.
- **REQ-MD-017** Expiry cut-offs, last trade times, settlement times and session hours SHALL be read from versioned exchange calendars and the option-series registry for the exact contract, including holidays, early closes and DST; every close-relative rule SHALL be an offset from that calendar close, and a contract without a valid calendar or series record SHALL be refused with `CALENDAR_UNKNOWN`.
- **REQ-MD-018** The MarketHub SHALL keep, for every contract in each enabled instrument's scan window, a history state (UNFILLED, FILLING, COMPLETE, GAPPED, LISTED_LATE, VENDOR_UNAVAILABLE) computed from stored bars, where COMPLETE means at least the lane's VOG minimum bars (default 200) of the series' own price basis, history covering the retention window or the contract's listing time, and no unreported gap; the OSS and VOG SHALL evaluate only COMPLETE contracts, and a contract the vendor cannot supply SHALL be named, excluded and never filled with invented, interpolated or other-basis bars.
- **REQ-MD-019** WHEN the engine starts or restarts, it SHALL reload stored bars, recompute every contract's history state from them (never trusting remembered state), and resume filling in priority order (exposure and working orders, shield and strategy contracts, selected instrument, the rest), and SHALL run an immediate catch-up fill when the last completed scheduled run is older than the interval.
- **REQ-MD-020** The engine SHALL run a scheduled history top-up and gap verification for ALL enabled instruments every `md.history.topup_interval_min` (default 30 minutes) while their calendars are open and once before the open, in addition to the 09:25–09:43 ET burst reseed, SHALL run it again after any feed reconnect or epoch change, SHALL persist the time of each completed run, and SHALL raise `marketdata.history_incomplete` when a run does not complete within twice the interval.
- **REQ-MD-021** WHEN the owner switches the active instrument, the engine SHALL at once raise that instrument's contracts to the highest fill priority and refill every gap, SHALL keep every other instrument subscribed, filled and supervised, SHALL block automated and manual entries on the new instrument until its history readiness (REQ-MD-022) is met, and SHALL show the fill progress in the UI.
- **REQ-MD-022** History readiness of an instrument SHALL be the share of fillable contracts in its lane delta bands and selected strike window that are COMPLETE (fillable excludes only LISTED_LATE and VENDOR_UNAVAILABLE contracts, which are listed by name); entries SHALL require `md.history.entry_gate_coverage_pct` (default 100) and the Dashboard SHALL show readiness, the excluded contracts and their reasons.
- **REQ-MD-023** WHEN the DXLink stream is connected it SHALL own option history fills and SHALL repair stale or gapped contracts by re-subscribing and re-requesting only the missing span; WHEN it is unavailable the named IBKR fallback SHALL fill, shown in the UI; WHEN no provider can fill a contract, its state SHALL be VENDOR_UNAVAILABLE and entries SHALL be blocked only where that contract is required.
- **REQ-MD-024** Recorded quotes and stored bars SHALL be kept and reused only under provider terms recorded as verified in 31; WHEN a provider's terms are not recorded, its data SHALL NOT be written to `recordings/`.
- **REQ-MD-025** The system SHALL retain the bars of an instrument's underlying and of the VIX per time frame, for each frame at least as long as the longest history on that frame that any condition of the catalogue needs (its declared `warmup_bars`) or that any figure this specification computes from these bars needs (11 §4); the retention SHALL be computed from these needs and SHALL grow with them, and the retention rule of option bars (REQ-MD-007) SHALL NOT apply to these bars.

### SIG — Signals

- **REQ-SIG-001** Custom scanners SHALL be declarative definitions (the instrument whose options they signal, call or put, cooldown, and conditions in nested ALL / ANY / NOT groups) built only from the versioned condition catalogue in 12, each condition naming what it looks at (an instrument, the VIX or the option strike) and its own time frame (ADR-0022), and SHALL be created, changed and removed through the Scanner and Strategy Studio lifecycle (the STU requirements below).
- **REQ-SIG-002** A scanner with a condition that looks at the option strike SHALL evaluate each strike's own option bars for those conditions and the instruments' bars for the others, through the one evaluator used by strategy gates and VOG (ADR-0022).
- **REQ-SIG-003** WHEN several strikes qualify in one evaluation, the OSS SHALL emit at most one strike per direction, the one nearest the middle of its price band, and SHALL apply its configured `cooldown_seconds` per contract.
- **REQ-SIG-004** A strategy lane SHALL reference its scanners by immutable ScannerId and SHALL define its condition gates, direction, strike selection, VOG settings, shield, target %, the wealth plan its results count toward and whose stage capital bounds its size, trade windows, cooldown and max concurrent positions; it SHALL NOT set position size, except an optional risk fraction lower than the global one (REQ-RSK-002).
- **REQ-SIG-005** Strike selection SHALL target a delta with the tolerance table in 12 (base 0.03, ATM 0.02, and the named instrument and session cases).
- **REQ-SIG-006** Every signal SHALL produce one Decision record whose gates run in this order: session and trade window, signal cooling, strategy conditions, strike selection and VOG (judged by the signal pipeline, ending in a TradeProposal); sizing and risk rails (judged by the RiskAuthority, ending in an ApprovedIntent); mode, quote qualification and venue readiness (judged by the AccountAuthority, ending in an order). Each gate SHALL record PASS, FAIL or SKIP with its values and the component that judged it.
- **REQ-SIG-007** VOG SHALL evaluate the selected strike's own bars with the checks and defaults in 12 (min bars 200, last bar age ≤ 10 min, fresh bars ≥ 8, Moxy, EMA fan, Heikin-Ashi and the optional checks).
- **REQ-SIG-008** WHEN VOG has insufficient data, it SHALL reject the entry; BYPASSED SHALL occur only when bypass is explicitly configured for that lane and SHALL be shown as a badge.
- **REQ-SIG-009** WHEN VOG returns NO_GO, the system SHALL suppress re-evaluation of the same (strategy, strike, direction) for the configured cooldown (default 300 s).
- **REQ-SIG-010** One signal SHALL create at most one trade; duplicate scanner fires SHALL be suppressed by idempotency key.
- **REQ-SIG-012** The RiskAuthority SHALL apply the risk rails (max daily loss, max open positions, max per-contract quantity, max position cost, max orders per second, fat-finger band against the NBBO, broker buying power after committed reservations, kill switch) to every new entry; rails SHALL NOT block protection or exits, and a rail SHALL refuse with a reason and SHALL NOT silently reduce a quantity.
- **REQ-SIG-013** Signal cooling SHALL be keyed by (lane, scanner, symbol, direction) so CALL and PUT cool independently.
- **REQ-SIG-014** Veera rules SHALL be condition groups built from the same condition catalogue as scanners and VOG, offered as editable presets, with one default per sub-option (ADR-0022).
- **REQ-SIG-015** The trend decision gate and VIX regime SHALL be available as Veera rules and SHALL be displayed on the Manual page.
- **REQ-SIG-017** Profit targets SHALL be configurable per strategy lane, per lane and instrument, per lane and VIX bucket, per instrument and for manual orders, resolved at entry in the order in 12 and persisted on the trade with the source that supplied the value; a lane with no resolvable target SHALL NOT be enabled.
- **REQ-SIG-018** The engine SHALL NOT relax, widen, skip or disable any configured condition, filter, window or threshold in order to produce a trade; a scanner or strategy that finds no qualifying setup SHALL produce no trade, and only a new version applied by the owner SHALL change a rule.

### PRT — Protection and shields

- **REQ-PRT-001** WHEN the first entry fill is confirmed, the AccountAuthority SHALL create a protection obligation for the filled quantity and SHALL grow it with every further fill, without waiting for the entry order to complete.
- **REQ-PRT-002** Each open long allocation whose policy asks for protection (13 §6) SHALL have exactly one live protective sell, except while 13 §1, §3, §3a or §5 names why none can rest, and never more than one; a partially filled protective sell SHALL count as live coverage for its remaining quantity.
- **REQ-PRT-003** Required protection for an allocation SHALL equal its open quantity (the sum of its open lots, already net of exits); WHEN working protection exceeds it, the excess SHALL be cancelled and the CRITICAL alert `protection.over` raised.
- **REQ-PRT-004** Changes to working protection SHALL use the venue's certified `replace_mode` (ATOMIC_AMEND, BROKER_CANCEL_REPLACE) and otherwise CANCEL_THEN_PLACE, placing the new sell only after the old one is terminal with evidence (CANCELLED, FILLED, REJECTED or EXPIRED, 08 §Order); a price change within one tick SHALL NOT be sent.
- **REQ-PRT-005** WHEN protection state is unknown, the AccountAuthority SHALL place nothing and SHALL report `PROTECTION_STATE_UNKNOWN` with the missing evidence.
- **REQ-PRT-006** All protection changes for an ExposureKey SHALL be serialized on the trading-core thread through its AccountAuthority; no protection change SHALL proceed unserialized.
- **REQ-PRT-007** Every system-managed position SHALL be protected by exactly one of Rapid Shield or Day Shield (default), resolved once at entry and persisted on the trade.
- **REQ-PRT-008** The hard stop SHALL be armed at every position age and SHALL read the fresh bid (≤ 15 s), then the broker mark, then the stale bid, naming the source used; WHEN the configured level is outside (0, 1), the last valid level SHALL be used, then the code default.
- **REQ-PRT-009** Shield rules SHALL evaluate on every quote for held contracts and on a 100 ms timer, in the order defined in 13.
- **REQ-PRT-010** Shield rule state (time stop fired and branch, profit lock, soft stop, extension, excursion) SHALL be journaled and SHALL be restored before the first evaluation after a restart.
- **REQ-PRT-011** Every stop exit SHALL use the stop ladder: limit at bid minus 2 ticks, repriced from the qualified bid of REQ-MD-015 (bid side only, ADR-0060) every 1 s as many times as `ladder.reprices` says (three by default, ADR-0056), never upward, then market; missing evidence SHALL go straight to market with its reason named. No order of the ladder SHALL be sent while another sell that the system sent for its allocation can still fill, and none SHALL be larger than the quantity left or the room under the sell bounds; WHILE such a sell can still fill, WHILE there is no room, or while the venue, the account or the durable record does not allow an order, the ladder SHALL wait and raise the CRITICAL alert `position.exit_not_closed` with the cause. WHEN a market order ends without closing the position, the ladder SHALL start again after a pause, for the remaining quantity only and only on terminal evidence for every earlier sell, until the position is flat, the contract's session closes, the venue rejects an order with a permanent code (the liquidation window then starts it once more, 13 §5d), or the owner takes over with a limit exit of the owner's own, with USER_MANAGED or by cancelling an order of the ladder (13 §5b, §5c); a stop exit that is decided after the owner's limit exit SHALL replace it; each round that ends without closing the position SHALL raise the CRITICAL alert `position.exit_not_closed`.
- **REQ-PRT-012** Shield hold times SHALL be measured in market time.
- **REQ-PRT-013** USER_MANAGED positions SHALL receive no automatic protection, shield action, repricing or close, except a target sell when the owner enables TRG; WHEN the owner sets PROTECTION_ONLY, shields SHALL apply.
- **REQ-PRT-014** Protection SHALL run from the venue SYNCING state onward; new entries SHALL require the venue READY state. After a start or a lost link, a new protective sell SHALL wait for the venue's list of working orders and its position; an exit SHALL wait for the position, and for the list no longer than 08 §Venue connection states (ADR-0056).
- **REQ-PRT-015** The system SHALL refuse any new or larger sell that would make the executable sell quantity exceed the allocation's open quantity or the ExposureKey sell bound, with `SELL_WOULD_EXCEED_LONG`; the executable sell quantity SHALL be the sum of the remaining quantity of every distinct native sell order in CREATED, SUBMITTING, UNKNOWN, UNKNOWN_OWNER_ACKNOWLEDGED, ACKED, PARTIAL, CANCEL_PENDING or REPLACE_PENDING, or resolved off-platform while its late-fill watch lasts, and only one native order under a pending or unsettled certified in-place amend SHALL count as the larger of its old and new remaining quantity.
- **REQ-PRT-016** WHEN a CANCEL_THEN_PLACE replacement has no terminal confirmation within `protection.replace_gap_max_ms`, the system SHALL place nothing new, mark the old order UNKNOWN, quarantine the ExposureKey and raise the CRITICAL alert `protection.replace_stuck`.
- **REQ-PRT-017** The ExposureKey sell bound SHALL be the execution-confirmed ledger long, limited by the broker long only when that broker position was asked for, or was sent by the venue unasked and came, after the report of the last execution on the key; such a position below the ledger SHALL go on limiting every sell, less what was sold since, and plus only what was surely bought since (13 §1), until an answer that was asked for after the report of the last execution takes its place (ADR-0056); a broker snapshot that came before the report of the newest fill SHALL NOT begin such a limit, and so SHALL NOT block or delay protection.
- **REQ-PRT-018** WHEN the executable sell quantity already exceeds the long, for an allocation or for its ExposureKey, a long of zero included, the system SHALL in every state quarantine the ExposureKey, send no further sell, and cancel every sell it sent, on the allocation when only the allocation's own long is exceeded and on the whole ExposureKey when that one's is, except the oldest acknowledged one, which it SHALL cancel too when an exit runs or when it is not within the long together with every sell it did not send; it SHALL follow each cancel until the sell is dead and raise the CRITICAL alert `protection.sell_overlap`, or `protection.over` when one sell alone is above the long.

### SPR — Spreads

- **REQ-SPR-001** The system SHALL support credit spreads, vertical debit spreads and iron condors (enabled by default) and straddles and strangles (disabled by default).
- **REQ-SPR-002** A spread SHALL be one trade plan with n signed legs, net credit or debit, width, multiplier and maximum loss.
- **REQ-SPR-003** Spreads SHALL be sent only as native venue combo orders; WHEN the venue cannot send the combo natively, the system SHALL refuse with `COMBO_UNSUPPORTED` and SHALL NOT leg in.
- **REQ-SPR-004** Spread exits SHALL support take-profit (default 50%), stop-loss (default 100%), end-of-day close (default 10 minutes before the contract's calendar close), gamma shield (default 30 min before close) and breach shield.
- **REQ-SPR-005** A spread close price SHALL satisfy 0 ≤ price ≤ width + tolerance; otherwise the system SHALL raise `INVALID_SPREAD_CLOSE_PRICE` and keep the plan open.
- **REQ-SPR-006** Spread P&L SHALL be computed only from per-leg executions.
- **REQ-SPR-007** WHEN leg quantities diverge, the plan SHALL enter LEG_EXPOSURE_ALERT, cancel the combo remainder at once, block spread entries on that account, and raise the CRITICAL alert `spread.leg_exposure` repeatedly until acknowledged.
- **REQ-SPR-008** Spread trades SHALL be owned by the Spread Desk lifecycle; single-leg shields, single-leg protection targets, single-leg statistics and the single-leg open-positions rail SHALL NOT act on or include a spread or any of its legs.
- **REQ-SPR-010** A manual spread SHALL use the quantity the owner entered, checked by the RiskAuthority against the rails without being resized (REQ-RSK-007), and SHALL post its net P&L exactly once at CLOSED_FINAL to the wealth plan chosen in the ticket, defaulting to the active plan, once that plan's book is opened in the environment; the plan SHALL NOT change the quantity.
- **REQ-SPR-011** Spread statistics SHALL be computed only from spread receipts and shown only on the Spreads page.
- **REQ-SPR-012** Automatic buyback of an uncovered short leg SHALL be off by default and SHALL run only on a venue and account whose prerequisite conformance cells are CERTIFIED and for which the owner enabled it with an audited, re-authenticated command; WHEN enabled and a LEG_EXPOSURE_ALERT is not answered within `spread.leg_exposure_owner_window_s`, the system SHALL buy back only the uncovered short quantity through the stop ladder and SHALL NOT open, sell or leg into any other position.
- **REQ-SPR-013** Before every automatic buyback order the system SHALL confirm from a broker position observed after the last execution that the leg is still short, SHALL size the buy so it cannot open a long, SHALL require no competing buy on the ExposureKey, the exact series and an execution-qualified quote, and SHALL send nothing and keep alerting when any check fails.

### WM — Wealth tracker (ADR-0024, ADR-0042)

- **REQ-WM-001** The system SHALL provide the plans WM231K ($1,000), WM232K ($2,000), WM235K ($5,000), WM2310K ($10,000) and WM2320K ($20,000), each a weekly ladder held as a data file and each shown as a hypothetical planning objective, never as an expected return.
- **REQ-WM-002** Wealth capital SHALL change only through wealth postings written in the same journal transaction as the trade's CLOSED_FINAL or the owner's audited action.
- **REQ-WM-003** Book capital of a plan in an environment SHALL equal its opening balance plus Σ money postings of that book. The stage capital SHALL be computed only from book capital, the losses not posted yet and the row of the week in use; it SHALL be zero when the result is negative and SHALL otherwise never exceed book capital. There SHALL be no sizing credit or floor credit. The engine SHALL post by itself only the net result of a closed trade of that environment's accounts and its later corrections; every other posting SHALL be an owner command. A paper book is practice and SHALL NOT be called real money (ADR-0042).
- **REQ-WM-005** Trades in the DRY book or produced by a simulated venue SHALL NOT post to wealth.
- **REQ-WM-006** Replaying the journal SHALL apply each wealth posting exactly once.
- **REQ-WM-007** Withdrawals, resets and manual adjustments SHALL be owner commands with a reason, recorded as wealth postings.
- **REQ-WM-008** Every wealth posting SHALL record the trade structure (SINGLE or SPREAD) and the lane, so plan views can separate single-leg and spread results.
- **REQ-WM-010** Ladder notes (for example the V1 text "GUARANTEED WEEK") SHALL be shown as plan-template labels, never as a promise of returns.
- **REQ-WM-011** For every week of a selected plan the system SHALL produce a Plan Statement in which `opening book + Σ net trade P&L (fees included, corrections included) + Σ deposits and adjustments − Σ withdrawals = closing book` to the cent, each term a sum of journal postings, and the week's closing book equal to the next week's opening book.
- **REQ-WM-012** For every plan week the Wealth page SHALL show the plan's target and the actual book side by side with the variance in dollars; a refused, unsized or partly filled entry SHALL be explained by its Decision record (REQ-SIG-006) and SHALL NOT be a plan event.
- **REQ-WM-013** The system SHALL show each plan's journey state (ON_PLAN, AHEAD, BEHIND, BELOW_SEED, RECONCILING, COMPLETE) derived from postings only; COMPLETE SHALL mean that book capital has reached the EndWeek figure of the final week, and the system SHALL NOT state or imply that completion, profit or any week's target is assured.
- **REQ-WM-014** Every rule that turns actual results into the next week's numbers (completion of a week, held amount, stage, planned withdrawal) SHALL be data in the plan's file with a worked example per plan, SHALL use integer micro-dollar arithmetic rounded to the cent with remainders kept in capital, and SHALL be verified against an independently written reference calculator that does not share engine code.
- **REQ-WM-015** The wealth tracker SHALL read the ledger only and SHALL offer one value to the RiskAuthority, the stage capital, which SHALL only lower the quantity the risk settings allow. It SHALL NOT approve, force or hurry a trade, and no milestone the book has not reached, no shortfall, journey state or week grade SHALL be an input to the RiskAuthority, a scanner, a strategy or a shield. WHEN the stage capital is unknown, an automated entry on that plan and environment SHALL end as NO_TRADE with `PLAN_CAPITAL_UNKNOWN`. An automated entry that is judged without a plan (a build without the plan step outside live, a backtest, a preview, the session player) SHALL say so.
- **REQ-WM-016** The Wealth page SHALL show the ladder as a target line labelled hypothetical, and a projection computed from the owner's own closed trades (win rate, average win and loss, costs and largest drawdown, with the sample size shown) that includes losing weeks; WHEN fewer than `wealth.projection_min_trades` closed trades exist it SHALL show "not enough trades" instead of a number.

### DRY — Dry Run and modes

- **REQ-DRY-001** The system SHALL keep one Dry Run switch per environment (paper, live). The paper switch SHALL persist across restarts. WHENEVER the engine starts (boot, restart, update restart or crash recovery) and any live account is linked, it SHALL set live Auto Dry Run ON and the live manual route to SIM, whatever was saved; the owner SHALL leave that state only with an explicit Go Live command (REQ-DRY-010), and the Go Live state SHALL NOT survive a restart.
- **REQ-DRY-002** The Dry Run command SHALL require an explicit `enabled` value with no default; WHEN turning Dry Run off in live, the UI SHALL require a confirmation step.
- **REQ-DRY-003** WHEN Dry Run is ON, automated entries SHALL run the full pipeline and SHALL send the approved intent to the SimBroker, which fills it by the one fill model on live quotes (REQ-RSH-001); the simulated trade SHALL be protected, shielded and closed by the same rules as a real trade, so its result is measured.
- **REQ-DRY-004** Dry Run trades SHALL be journaled in the DRY book, shown in Analytics, Spreads and Trade Story with a 🧪 badge, and SHALL NOT appear in Portfolio, wealth or broker reconciliation.
- **REQ-DRY-005** Auto Dry Run SHALL NOT block owner cancels or modifies, or protection and exits of real broker exposure; manual orders SHALL follow the manual route (REQ-DRY-009), not Auto Dry Run.
- **REQ-DRY-006** WHEN Dry Run is ON in any environment, operational alerts SHALL carry a 🧪 DRY RUN badge.
- **REQ-DRY-008** The system SHALL offer `auto_dry_run_after_live_trade`, default off, which turns Dry Run on after a live trade reaches CLOSED_FINAL.
- **REQ-DRY-009** The system SHALL keep a persisted per-environment manual route, `ACCOUNT` or `SIM`, independent of Auto Dry Run; changing it to `ACCOUNT` in live SHALL require re-authentication, and the first live manual order after install or a route change SHALL be refused with `MANUAL_ROUTE_UNCONFIRMED` until the owner confirms the route.
- **REQ-DRY-010** Go Live SHALL be an owner command that requires re-authentication (password, and TOTP when enabled) and a typed confirmation naming every live broker account it enables; it SHALL be journaled, SHALL apply to the live environment only, and SHALL be refused while the platform is not READY. Turning Dry Run back ON SHALL need no confirmation.

### ALR — Alerts

- **REQ-ALR-001** Alerts SHALL be created only from committed journal events, with one exception: while the journal cannot commit, a CRITICAL alert SHALL be raised at once from the event in memory, by every channel that needs no disk, and its record SHALL be written when the journal commits again.
- **REQ-ALR-002** Alerts SHALL be routed through three lanes (critical, trade, info), each with its own bounded queue and quota.
- **REQ-ALR-003** A slow or failing alert provider SHALL NOT delay any fill handling, protection or journal write; a full queue SHALL record the alert as SUPPRESSED with a reason.
- **REQ-ALR-004** Telegram SHALL be paired to this install's owner with a single-use token, and email destinations SHALL be verified before use.
- **REQ-ALR-005** Messages SHALL be rendered from typed templates with per-channel escaping, and account numbers SHALL be masked in external messages.
- **REQ-ALR-006** Alerts SHALL be rate-limited and deduplicated per (event, channel, recipient), and every delivery attempt SHALL be audited with one of QUEUED, SENDING, SENT_TO_PROVIDER, RETRY_SCHEDULED, FAILED_PERMANENT, SUPPRESSED.
- **REQ-ALR-007** The alert catalogue SHALL contain the event keys listed in 17, each with a fixed default severity.
- **REQ-ALR-008** The owner SHALL be able to enroll several receive-only recipients per channel; each SHALL be verified before use and SHALL have no command authority.

### CFG — Configuration

- **REQ-CFG-001** Every configuration field SHALL be declared once in the config manifest, from which the engine struct, the UI validation schema, the UI form and the reference docs are generated.
- **REQ-CFG-002** Every manifest field SHALL be read by the engine, verified by a schema-coverage test in CI.
- **REQ-CFG-003** Configuration changes SHALL follow draft → validate → apply → effective, producing a new version with an audit record; the owner SHALL be able to roll back to any earlier version. A rollback or import SHALL NOT make an archived scanner or strategy active again (REQ-STU-010).
- **REQ-CFG-004** Each field SHALL declare an activation class: HOT, NEXT_TRADE, NEXT_FLAT or RESTART.
- **REQ-CFG-005** Each trade SHALL store the config version it entered under; a later change SHALL NOT alter an open trade's parameters.
- **REQ-CFG-006** The configuration SHALL contain the sections Brokers & Routing, Instruments, Scanners, Option Strike Scanners, Strategies, Shields, Spreads, Wealth Models, Risk Rails, Alerts, Mode, Updates & Backups and Owner Profile.
- **REQ-CFG-007** Configuration export and import SHALL use one bundle file with a checksum, and an import SHALL be validated as a whole before apply.
- **REQ-CFG-008** Each manifest field SHALL declare a level, basic or advanced; each section SHALL have at most 12 basic fields, and the UI SHALL show basic fields first with advanced fields collapsed.
- **REQ-CFG-009** Every trade SHALL persist a ConfigReceipt written in the same journal record as its entry decision: the config version and hash, the resolved value of every setting that influenced the decision, sizing and exits (lane rules, strike tolerance, VOG settings, shield, target with its source, risk capital, risk fraction, loss per unit, caps, windows, cooldown), and the observed value each gate compared against it. The resolved values SHALL be the values in force at the entry decision, not the body of that version, and the receipt SHALL name every field whose applied value was still waiting to take effect at that moment (18).
- **REQ-CFG-010** WHEN the engine changes a configured value to a legal one (tick snap, rounding a quantity down, a venue increment), it SHALL record an adjustment with the configured value, the applied value and a registered reason; the engine SHALL NOT silently clamp, substitute a default, or ignore a setting, and a missing or invalid value SHALL refuse the action with a named reason.
- **REQ-CFG-011** Every manifest field SHALL have a behavior test that changes the field and observes the specified effect; the UI SHALL show saved, effective and open-trade versions separately and SHALL NOT show a setting as active until the engine has acknowledged it effective.

### STU — Scanner and Strategy Studio (ADR-0020, ADR-0022, ADR-0033). Configuration-driven; a new rule primitive is the only thing that needs code

- **REQ-STU-001** Every scanner and every strategy SHALL have an immutable id assigned at creation and never reused, a display name that may change, immutable definition versions, a lifecycle state (DRAFT, ACTIVE, PAUSED or ARCHIVED) and a definition validated against the rule catalogue.
- **REQ-STU-002** The owner SHALL be able to create, duplicate, rename, edit, validate, preview, activate, pause, resume, archive and restore scanners and strategies entirely from the Configuration UI, with no code change, no restart and no manual database action, whenever the definition is composed from supported rule primitives.
- **REQ-STU-003** A definition SHALL be built only from the versioned rule catalogue: indicator and condition primitives with bounded parameters, timeframes, instruments, and nested ALL / ANY / NOT groups within the configured depth; the UI builder SHALL be generated from the catalogue, and adding a new primitive SHALL be the only change that needs Rust code, a unit test and a golden test.
- **REQ-STU-004** Rule evaluation SHALL use completed bars only, SHALL treat missing, stale or insufficient data as SKIP and never as PASS, SHALL evaluate each relation exactly as written with its result at exact equality fixed in the catalogue, SHALL evaluate groups in a documented deterministic order, and SHALL record every condition result in the Decision (REQ-SIG-006).
- **REQ-STU-005** A strategy SHALL reference scanners by ScannerId as an explicit list stored in the definition version; a later rename SHALL NOT change which scanners a version uses.
- **REQ-STU-006** A definition change SHALL follow draft → validate → preview → apply → effective with an acknowledged version; an invalid or unsupported definition SHALL be rejected with a named reason, and preview SHALL run the draft read-only on recorded bars, placing no order and sending no message.
- **REQ-STU-007** Apply SHALL atomically replace the active evaluation plan with an immutable plan; every TradeProposal SHALL carry its strategy id and version, its scanner id and version and its decision id, and the trading core SHALL refuse a proposal whose strategy or scanner version is not ACTIVE in the plan it holds when the proposal arrives, so no stale evaluation creates a trade after a pause, an edit or an archive.
- **REQ-STU-008** Archiving a scanner SHALL be refused, with the list, while an ACTIVE or PAUSED strategy references it; once archived it SHALL no longer be in the evaluation plan, and every evaluation job, subscription and cooldown SHALL be derived from the active plan, so nothing of an archived definition keeps running.
- **REQ-STU-009** Pausing or archiving a strategy SHALL stop its new entries at once and SHALL NOT abandon any open position, working order, shield or exit: each open trade SHALL continue to closure under the version and ConfigReceipt recorded at its entry (REQ-CFG-005), and the UI SHALL show how many of its trades are still open.
- **REQ-STU-010** An archived definition SHALL NOT become active again after a restart, crash recovery, journal replay, config rollback or config import; it SHALL return only through an explicit restore command that creates a new DRAFT, which must pass validation and apply again.
- **REQ-STU-011** Archiving SHALL alter no history: trades, executions, decisions, ConfigReceipts, journal records and audit history SHALL stay immutable, and every version of every definition SHALL stay readable for ever; nothing is purged.
- **REQ-STU-012** Before archiving, the UI SHALL show what the engine reports as affected (strategies, alert routes, open trades, working orders), and the engine SHALL judge the command against the state it holds when the command is applied, never against what the UI showed.
- **REQ-STU-014** The catalogue SHALL bound the conditions per scanner and the group depth, and activation SHALL be refused with a named reason WHEN the active plan would need more market-data subscriptions than the provider's certified capacity (31).
- **REQ-STU-015** Rename SHALL change only the display name and SHALL NOT change the evaluation plan; duplicate SHALL create a new id with a copied definition as DRAFT and SHALL NOT share cooldown, history or runtime state with its source.
- **REQ-STU-016** The UI SHALL only edit definitions, display validation and preview results returned by the engine, and send lifecycle commands; it SHALL NOT evaluate a rule, hold authoritative lifecycle state or decide whether a strategy may trade.
- **REQ-STU-017** Starter scanners and strategies SHALL be ordinary definitions marked origin TEMPLATE, installed once from `content/templates/`; the owner's edits, pauses and archives of them SHALL persist, and an app update SHALL NOT overwrite or re-add them.
- **REQ-STU-018** The Studio SHALL have automated tests (26 §3e) for create, edit, duplicate, rename, pause, resume, archive, restore, a shared scanner, archive with open trades, crash and restart recovery, rapid changes, rollback and import, and repeated create-archive cycles that leave the plan-derived job and subscription sets unchanged.

### RSH — Research and evidence (ADR-0026, ADR-0027)

- **REQ-RSH-001** The simulator SHALL have exactly one fill model (buy at the ask, sell at the bid, the venue's fee schedule, configurable slippage in ticks, a limit order fills only when the quote reaches it, no fill on a quote that is not execution-qualified), and backtest, replay, Dry Run and simulated manual orders SHALL all use it.
- **REQ-RSH-002** From the first session with live market data the recorder SHALL store, per session date and instrument, what the feed sends of the underlying, of the VIX and of every subscribed contract, as it was sent and in the order in which it came: the listed contracts, bid, ask, last price, sizes, volume and provider timestamps, for each option contract the Greeks, implied volatility and open interest, and the state of the connection; and the earlier bars that the engine held or received of each of them, with the time at which it had them; so that a replay reproduces every input of a decision. A contract that has entered the scan window SHALL stay subscribed until its session ends, as far as the provider's capacity allows. The files are kept under `recordings/` in the data directory with no retention limit other than the owner's.
- **REQ-RSH-003** A backtest SHALL drive the same evaluator, RiskAuthority, AccountAuthority and protection code as live trading through the `sim` and `replay` adapters; one recorded session SHALL produce the same decisions, trades and P&L through backtest, replay and Dry Run when the three are given the same equity and no wealth plan lowers a size or refuses an entry.
- **REQ-RSH-004** Every strategy hypothesis SHALL be registered in `research/registry.md` with its rules, data range, in-sample and out-of-sample split and pass criteria before its first run, and every run SHALL be recorded there whether it passed or failed.
- **REQ-RSH-005** A study report SHALL state the number of variants tried and apply a multiple-testing correction, SHALL report out-of-sample and walk-forward results separately from in-sample results, and SHALL use the fill model of REQ-RSH-001 with fees and slippage at or above measured values.
- **REQ-RSH-006** A strategy version SHALL send live automated entries only while it holds a journaled, re-authenticated owner approval that names its registered study, its out-of-sample report and its forward evidence (REQ-RSH-007), and the version of each scanner it listens to: a new version of one of them SHALL end the approval (ADR-0056); without it the engine SHALL run the version in Dry Run only and refuse live entries with `STRATEGY_NOT_LIVE_APPROVED`, and no backtest, model or assistant SHALL grant the approval.
- **REQ-RSH-007** Before approval a strategy version SHALL have run forward in Dry Run or on a paper account, on live data, for at least `research.forward_min_sessions` sessions and `research.forward_min_trades` trades, and the forward report SHALL be generated by the engine from the journal.
- **REQ-RSH-008** No study, report or screen SHALL state or imply a guaranteed or expected profit; every result SHALL be shown with its sample size and its uncertainty.

### API — UI contract (ADR-0005, ADR-0025)

- **REQ-API-001** Every command SHALL carry `command_id` and `idempotency_key` and SHALL answer either accepted with its `command_id` or refused with `{reason_code, message, evidence}`; outcomes SHALL arrive as events.
- **REQ-API-002** Each command, query and event topic SHALL have exactly one owner component, exactly one responsibility and exactly one contract test.
- **REQ-API-003** Queries SHALL read projections only and SHALL NOT trigger state changes.
- **REQ-API-004** The engine SHALL publish events on named topics; each topic SHALL send a snapshot then sequenced deltas, and WHEN the UI detects a sequence gap it SHALL resync that topic; the UI SHALL NOT poll for data that a topic carries.
- **REQ-API-005** P&L deltas SHALL be coalesced to at most 10 per second per topic.
- **REQ-API-006** WHEN an order is placed without Quick mode, it SHALL require a single-use preflight token, valid for at most `manual.preflight_token_ttl_s`, bound to venue, account, environment, contract, side, quantity, type, limit, the quote snapshot, the config version and the values in force (18 §Activation), and the mode version.
- **REQ-API-007** WHEN a quit or restart of the app is requested between 45 minutes before the earliest regular session open and 15 minutes after the latest calendar close of the enabled instruments (08:45–16:15 ET on a normal day, REQ-MD-017), the system SHALL refuse it unless the request confirms the engine's current list of open positions and orders, which names what rests at the broker and what stops with the engine; no setting SHALL turn this confirmation off.
- **REQ-API-008** The command, query and event types SHALL be defined once, in the `api` crate; the UI types SHALL be generated from them, CI SHALL fail when the generated types differ from the committed ones, and no second contract SHALL exist.
- **REQ-API-009** Immediately before dispatch, the AccountAuthority SHALL re-check every operational gate (quote qualification, price band against the current quote, venue capability and readiness, mode, management policy, plan version, and an unexpired ApprovedIntent whose reservation is held) for every order, Quick mode included, and SHALL refuse without altering the order's terms; Quick mode SHALL skip only the confirmation step and the token.
- **REQ-API-010** The same contract SHALL be served to the desktop shell, as Tauri commands and events, and to the headless binary used for replay, backtest and CI; neither SHALL contain business logic.

### SEC — Security

- **REQ-SEC-001** The owner login SHALL use an Argon2id password hash with optional TOTP. The owner SHALL be able to change the password with re-authentication. A recovery code, shown once when it is made and kept only as an Argon2id hash, SHALL be the only way to set a new password without the old one; it SHALL switch TOTP off and SHALL serve for no other command. A code SHALL work from the owner's confirmation until the confirmation of the next one; WHEN no code is confirmed or the code was used, each sign-in SHALL offer a new one.
- **REQ-SEC-002** The engine SHALL open no listening network socket; the UI SHALL reach it only through the desktop shell's in-process bridge, limited by an allowlist to the app's own window and the operations of 19.
- **REQ-SEC-003** Broker credentials, tokens, the Telegram bot token and the SMTP password SHALL be stored only in the OS keychain, and logs SHALL be redacted automatically.
- **REQ-SEC-004** No release SHALL ship a database; templates, calendars, fee schedules and wealth plans SHALL ship as plain versioned data files inside the app.
- **REQ-SEC-005** Installers and updates SHALL be signed (ed25519 update manifest, Apple notarization, Windows Authenticode) and SHALL be verified before install; an unsigned build SHALL be marked OWNER BUILD and SHALL NOT be offered by the updater.
- **REQ-SEC-006** At most one engine SHALL trade a given broker account at a time; a second engine SHALL detect the fence and refuse to trade that account.
- **REQ-SEC-007** The app SHALL send no telemetry and no crash report to any host; crash details SHALL stay in the local logs and in the owner's support bundle (REQ-REL-007).

### REL — Install, update, release

- **REQ-REL-001** WHEN a version tag is pushed, CI SHALL build, test, sign and publish installers for macOS arm64, Windows x64 and Linux x64, and update the release manifest.
- **REQ-REL-002** Releases SHALL use one channel; an update SHALL be offered to the owner and SHALL install only when the owner starts it.
- **REQ-REL-003** An update SHALL apply only when every account is flat or the market is closed, SHALL back up data first, migrate, run a health check, and WHEN the health check fails SHALL roll back automatically, but SHALL never put the backup back over newer records. WHEN the owner installs a build by hand, keeping to flat or market closed is the owner's step; the app SHALL back up, migrate and check the data before any venue connects, and WHEN that fails SHALL send nothing, and SHALL either put the data back and name the build to install again, which the owner installs, or, WHEN putting it back could lose records, keep both files and say so.
- **REQ-REL-004** The engine SHALL run inside the desktop app (ADR-0025); closing the window SHALL hide it and SHALL NOT stop the engine, and quitting while any position or working order exists SHALL require a confirmation that names what rests at the broker and what stops with the engine.
- **REQ-REL-005** A first-run wizard SHALL create the owner, start in paper, and optionally link brokers, pair alerts and install the starter templates; WHEN it ends with no paper account linked, paper Auto Dry Run SHALL be ON and the paper manual route SIM, and neither SHALL be turned back while no paper account is READY.
- **REQ-REL-007** The owner SHALL be able to create a redacted support bundle (logs, config, journal extract, Doctor report) in one action.
- **REQ-REL-008** The system SHALL make an encrypted backup daily (keeping 14) and before every update, and SHALL restore one in a single action.
- **REQ-REL-009** Doctor SHALL check clock drift, disk space, broker reachability, data entitlements, token expiry and the OS keychain, and report each as PASS, WARN or FAIL.
- **REQ-REL-010** The UI SHALL show release notes for the installed version ("What's new").
- **REQ-REL-012** Database migrations SHALL be forward-only and SHALL run only after a successful backup.
- **REQ-REL-013** The engine SHALL run in ATTENDED mode (default) or UNATTENDED_ALWAYS_ON mode, which requires AC power and inhibits OS sleep; in every mode the UI SHALL state which protection is engine-side (stops, shields) and stops when the machine sleeps or loses power, and which rests at the broker.
- **REQ-REL-014** Review and distribution bundles SHALL be produced from version control (`git archive`) and SHALL NOT contain dependency folders, build output, test results, tool caches or OS metadata.
- **REQ-REL-015** From the first milestone, CI SHALL build the installer for each of the three targets on every change to main and SHALL run a smoke test on each that installs, starts the app, checks the simulated-data banner, saves a setting, restarts and reads it back.
- **REQ-REL-016** At most one instance of the app SHALL run per data directory; a second start SHALL bring the running window to the front.

### UI — User interface

Pages and ownership are defined in 28. The running UI in `ui/` is the reference layout.

Shell and global rules

- **REQ-UI-001** The UI SHALL keep V1's visual language as implemented in `ui/` (ADR-0013), with one gold `#c9a84c`; V2 additions SHALL use the same tokens.
- **REQ-UI-002** The sidebar SHALL list Dashboard, Options, Trade Story, Portfolio, Positions, Wealth, Analytics, Manual, Spreads and Config in that order (28 §1), and the landing page after login SHALL be the Dashboard.
- **REQ-UI-003** The SystemControlBar SHALL show, on every page, the environment pill (`PAPER` or `LIVE`), the Auto Dry Run chip (`AUTO: DRY RUN`, `AUTO: PAPER ORDERS`, `AUTO: REAL ORDERS`), the manual route badge (16 §6), engine online state, the kill switch, the Dry Run toggle, Restart, Shutdown and Sign out; the kill switch SHALL engage at once without a question, and releasing it SHALL need one confirmation (16 §4).
- **REQ-UI-004** Every page SHALL show its title and page-specific chips only; brand, environment, engine link, Dry Run, alerts, clock and session controls SHALL appear once, in the global top bar, in the tones neutral, live, warn and offline.
- **REQ-UI-005** WHEN the engine runs on simulated or replayed data, the UI SHALL show the permanent banner `SIMULATED DATA — NO LIVE TRADING / NO MESSAGES SENT`.
- **REQ-UI-006** Visited pages SHALL stay mounted and hidden, and a cached page switch SHALL render within 100 ms.
- **REQ-UI-007** WHEN the UI stops receiving engine events, it SHALL show a banner stating the time since data froze and that it is the engine link, not the broker, and SHALL disable every command control.
- **REQ-UI-008** Each object list (positions, spreads, working orders, closed trades, decisions, accounts, settings) SHALL be shown as a full table on exactly one owning page; other pages SHALL show at most a count or a short summary that links to the owning page.
- **REQ-UI-009** Open spreads, spread orders and spread history SHALL be listed only on the Spreads page; the Manual page carries a one-line spread summary linking to Spreads and MAY also offer V1's spread ticket (V2 offers it on the Spreads page as Quick spread, REQ-UI-028); spreads SHALL NOT appear on Positions, in Analytics trade history or in single-leg statistics, and Spreads SHALL NOT show single-leg trades.

Login

- **REQ-UI-010** The Login page SHALL ask for the password and, WHEN enabled, a TOTP code, and for no username; after 5 failed attempts it SHALL delay further attempts by 30 s and say so; it SHALL offer the recovery code (REQ-SEC-001), SHALL say that stops and exits run without a sign-in only while they do run, and SHALL name each linked broker that is not connected. On first install it SHALL ask for a new password, show the recovery code once, and then show the first-run set-up list (sample day, starter templates, brokers, alerts) before the Dashboard, at every start until the owner dismisses it.

Dashboard

- **REQ-UI-011** The Dashboard readiness strip SHALL show engine mode, each linked broker, the feed of each tradeable instrument, option-history readiness, Dry Run and the kill switch; WHEN automated entries are blocked it SHALL state the blocking reason and its scope.
- **REQ-UI-012** The Dashboard SHALL show today's net P&L (realized plus open), daily loss used versus the daily loss limit, open positions, open spreads, working orders and active-plan week progress, each linking to its owning page.
- **REQ-UI-013** The Dashboard SHALL show a live event feed filterable by type, the last 5 closed trades and the alerts that need acknowledgement.
- **REQ-UI-014** The Dashboard SHALL open a Diagnostics drawer with invariants, latency per stage, alert delivery, storage and the Doctor report.

Manual (Scalper Grade)

- **REQ-UI-015** The Manual page SHALL contain instrument tabs (SPX, SPY, QQQ), the underlying chart, the option chain, the order ticket and a strip of working orders and positions for the selected instrument only; it MAY offer V1's spread ticket (REQ-UI-009).
- **REQ-UI-016** The option chain SHALL show calls (Δ, bid, ask), strike and puts (bid, ask, Δ) with ATM marker, Moxy marker, spread width pill (T/M/W), chart button, position and order markers, chain health and re-center; clicking a row side SHALL load that strike and right into the ticket.
- **REQ-UI-017** The ticket SHALL provide CALL/PUT with flip, delta presets 0.10–0.50 with the configured default preselected, a strike card with tick age, BID → ENTRY → TARGET, discount presets, capital with cost bar, quantity AUTO/MAN, target presets and TRG. An entry SHALL be a limit order; the ticket SHALL offer no market order for it (ADR-0056).
- **REQ-UI-018** The ticket SHALL run preflight on every ticket or quote change (debounced at most 150 ms) and show each check inline; BUY SHALL be enabled only when every check passes, and otherwise its label SHALL name the first failing check.
- **REQ-UI-019** BUY SHALL require one confirmation step (V1's confirm, or the two-press arm) that shows the full order summary and the manual route destination (REQ-UI-050), in red with `REAL ORDER` when it is a live account; WHEN the bid moves more than one tick between confirmation and send, the UI SHALL NOT send at the old price and SHALL show the new one. WHEN Quick mode is on, the confirmation step SHALL be skipped but the engine's dispatch-time gates SHALL still run (REQ-API-009). Quick mode SHALL NOT be available on a live account: every real order is confirmed.
- **REQ-UI-020** From a BUY press to the command leaving the UI SHALL take at most 50 ms at p99; a quote change SHALL refresh the ticket within 100 ms; the result SHALL show the measured press-to-ack time, then the fill price and the protection state.
- **REQ-UI-021** The Manual page SHALL support the keys `1`–`5` (delta preset), `C`/`P` (right), `↑`/`↓` (strike), `B` (arm), `Enter` (send), `Esc` (disarm or close), `X` (exit the selected position, with confirm), `Shift+X` (cancel all), `Shift+F` (flatten all), `←`/`→` (instrument) and `?` (legend), all disabled while typing in an input.
- **REQ-UI-022** WHEN an instrument switch conflicts with open exposure, the UI SHALL show the conflict dialog listing it; during a switch it SHALL show a non-blocking switching banner.
- **REQ-UI-023** The underlying chart SHALL offer 2m, 5m, 10m and 15m with EMA21, EMA100, VWAP, Heikin-Ashi and a Moxy panel with MOM, ACCEL and ZERO badges.
- **REQ-UI-024** The option chart modal SHALL show 2-minute Heikin-Ashi candles, EMA 8/21/50, SMA18, Moxy, bid/ask/mid, OHLC and bar count with a VOG-readiness badge.
- **REQ-UI-025** The Modify dialog SHALL offer Bid/Mid/Ask fill, price step on the tick grid, quantity and a live target preview, and SHALL submit only when a value changed.

Positions

- **REQ-UI-026** The Positions page SHALL show a hero strip (net P&L, positions, working orders, if-targets-fill, time to close), then a Working Orders panel of its own that lists every working single-leg order, also an entry that has not filled and so has no position, each with Modify and Cancel, and Cancel All with confirm; and below it one table of single-leg positions with protection badge (covered, partial n/m, none with reason), shield with next rule and ETA, policy menu, Limit and Market exit, and Flatten All with confirm.

Spreads

- **REQ-UI-027** The Spreads page SHALL show working spread orders, open spreads and spread history (V1's Spread Command Center sections) with spread statistics. Working spread orders SHALL be listed on the page from the first screen, one line each, with the price as a control in the line (type it, step it by ticks, or take the live mid or natural net price), Apply and Cancel. The page SHALL read as V1's did: four headline cards (open spreads and whether each has exit rules, unrealized P/L, closed today, working orders), a row for the session left, the day's total and the streak, then working orders, open spreads, and the closed spreads with the account beside them. Each open spread SHALL be one flat line, with a plain header over each figure: legs with live bid and ask, quantity, entry, now, P/L, percent of maximum, cushion to the nearest short strike, maximum profit and loss, time held, the exit rules, Manage and Close, so that five or more spreads and their working orders are read without opening anything; opening a line (Manage) SHALL show the legs' fill, result and distance from spot, and SHALL offer Adjust exits (take-profit and stop-loss percentages with the engine's trigger prices and the result at each, recorded on the trade's ConfigReceipt as an adjustment), Close at price (a combo order that waits in working orders until reachable and can be changed or cancelled) and Close now. The page SHALL offer one tile per structure for placing a spread, a structure turned off in Config shown disabled with the reason.
- **REQ-UI-028** The spread ticket SHALL open from a Quick spread button on the Spreads page, in a side drawer that keeps the SIMULATED DATA banner and the Review button in view and closes after a spread is sent (D-39; it was on the page at all times until then), and SHALL offer the structures enabled in config, side, short-strike delta, width presets and a strike-by-strike nudge, a legs preview with live quotes, NATURAL / MID / custom net price with tick steps, a size chosen as the dollars the owner is willing to lose (the quantity rounded down to fit), or a typed number of spreads, the quantity and what it risks, maximum loss, maximum profit, breakevens, the result at expiry across the price of the underlying drawn as a curve, and the wealth plan the result will count toward; it SHALL show `COMBO_UNSUPPORTED` before submit for a venue without native combos, and submit with the two-press confirm.
- **REQ-UI-029** The open-spreads section SHALL show per spread the net entry, net now, P&L, percent of maximum profit, maximum loss, distance from each short strike to spot in points and in expected moves, each exit rule with its trigger level and armed state (never `NO EXIT` while engine exit rules are armed), breakevens, a Close Combo action and a leg drawer.
- **REQ-UI-030** The Spreads page SHALL show the spread statistics in 28 §5 and a Spreads account (booked-P&L curve, win rate, profit factor, expectancy, average win and loss, best, worst, maximum drawdown, streak, average hold, trades, with splits by direction, structure, exit and width) over a range the owner chooses (D-38), computed by the engine; spread decisions SHALL appear in the Trade Story decision log filtered to spreads.
- **REQ-UI-031** The spread history section SHALL list closed spreads with legs, per-leg fills, net P&L, exit reason and receipt status, and open the Trade Story for a row; it SHALL be filterable by symbol, direction, exit and result, paged, and exportable as CSV and as an HTML page (D-38).

Portfolio

- **REQ-UI-032** The Portfolio page SHALL show one card per broker account with net liquidation, cash, buying power, today's P&L, positions and day trades left, and a "not linked" state.
- **REQ-UI-033** The Wealth page SHALL reproduce the V1 Wealth Milestone Tracker: hero strip (book capital, stage and ladder, next target, week grade, overall ring), stage progress bar with T1/T2/T3 markers, the Wealth Growth Plan table with V1 columns, colours and milestone glyphs, week P&L tracker, phase breakdown, plan summary, wealth curve and stats strip, plus the wealth journal with single-leg and spread postings marked and a withdrawal action; Portfolio SHALL show only a plan summary that links to it; the page SHALL show book capital and broker buying power as separate numbers, SHALL label the ladder and the projection as hypothetical (REQ-WM-016), and SHALL show the stage capital, what of it is in use and what is free, each labelled as an upper bound under the risk settings.

Trade Story and Analytics

- **REQ-UI-034** The Trade Story page SHALL show the scanner board (scanner × instrument with state, last fire and cooldown), each scanner linking to its Config entry.
- **REQ-UI-035** The Trade Story page SHALL show the signal tape and the decision log with outcome, the failing gate and its named reasons, and open a decision drawer with every gate's PASS, FAIL or SKIP and values.
- **REQ-UI-036** The market context SHALL be shown on the Options page (REQ-UI-055) and in a strip on the Decisions tab of Trade Story (VIX regime, expected move, Moxy aggregate for calls and for puts, option-data readiness), and not on the Dashboard, which SHALL show option-data readiness (REQ-UI-053) with one link to the Options page; and the option chart SHALL shade bars by origin.
- **REQ-UI-037** The Analytics page SHALL show the actionable statistics in 28 §5 for a chosen date range and book, each with the decision it informs.

- **REQ-UI-038** The Analytics page SHALL NOT repeat the trade list (owner decision 2026-11-15: it is statistics only; a second list of the same trades is clutter). Closed single-leg trade history lives in Portfolio (trade log with paging and CSV export) and in the Trade Story Trade List (filters, each trade opening its story); every closed trade shows its receipt status PROVISIONAL, FINAL, REVISED or VOID. Analytics SHALL still say how many provisional receipts it has not counted yet.
- **REQ-UI-039** Every trade SHALL open a Trade Story drawer listing in order its decision gates, scanner, greeks at entry, orders, fills, fees, protection and shield events, exit reason, receipt revisions and config version, each with an ET timestamp.

Configuration

- **REQ-UI-040** The Config page SHALL group sections under Connect, Trading and System, and SHALL show each setting once, in one place: a setting that is set by another action (a broker's enabled flag, environment and port, which Connect sets; the active wealth plan, which the Wealth page sets) or that is not edited at all (the instrument registry values, Dry Run, the environment, the live manual route and consent states, and structured settings) SHALL NOT be listed as a field. Each field shows a plain-English name, a one-line explanation, its limits in the units shown and when it takes effect; only the important settings of a section are shown, and every other setting sits behind one Advanced control in that section, each with a plain name and explanation; settings that repeat for each instrument, shield, broker or structure are laid out as one table with a row per setting and a column per item. The page offers search, collects edits into one Review & save step that the engine checks as a whole and saves as one new version or none, explains refusals in plain words, and keeps History (versions, restore), export and import. After a save it SHALL show a receipt, confirmed by the engine, that groups each changed setting by when it takes effect (in force now, from the next new trade, when no position is open, after a restart); a change that takes effect only after a restart SHALL be shown as saved but not yet in force and nothing SHALL be called active before the engine says so (REQ-CFG-011).
- **REQ-UI-041** The Connect section SHALL let the owner connect each broker from one card with one button, asking only what that broker needs (IBKR: a port choice that defaults to finding it; tastytrade: the sign-in its API requires), with the account type chosen in the dialog and a plain warning for a live account; every connect attempt SHALL report the stage it reached (reach, authenticate, entitlements, accounts found) and the exact reason for a failure. Secrets SHALL go to the OS keychain only. The engine SHALL refuse a disconnect while a trade is open or working at that broker, a paper account with trades on record becoming live, and a route to a broker that is not connected, each in words. Telegram SHALL pair with the one-time code of 17 §4 (an Open Telegram link carrying the code, a countdown, and detection by polling) and email with an address and a six-digit code; a channel receives alerts only once paired or verified, connecting switches its alerts on, and its on/off switch lives only under Alerts. The Alerts section SHALL show the routing matrix (which alert goes to which channel and whether that channel is on), a per-channel message preview that follows the privacy settings, and Test Send, which says whether the channel is not connected or switched off.

Values, access and mock

- **REQ-UI-042** The UI SHALL display absent, null, stale and zero values distinctly; only a confirmed zero SHALL display as 0.
- **REQ-UI-043** Fonts and assets SHALL be bundled locally; the UI SHALL make no request to any network host, and its only data path SHALL be the app bridge (REQ-SEC-002).
- **REQ-UI-044** Every interactive control SHALL be keyboard reachable, labelled for assistive technology, and pass axe checks with no serious violations.
- **REQ-UI-045** The UI SHALL use the instrument registry tick grid for every price input and display, never a hard-coded grid.
- **REQ-UI-046** In simulator mode the UI SHALL provide a session player (choose a recorded or synthetic session, play, pause, step) and an events drawer showing the event stream.
- **REQ-UI-047** Status SHALL never be shown by colour alone; every coloured state SHALL also carry text or an icon, and every time SHALL be shown in ET, with one exception: a field that sets a time of day in another zone (an owner schedule in `owner.timezone`, a trading window in its own zone) SHALL show its value in that zone with the name of the zone beside it.
- **REQ-UI-051** WHEN the engine is in live with Dry Run ON because it just started, the top bar SHALL show `LIVE · AUTO: DRY RUN · STARTED SAFE` with a Go Live button that opens the confirmation of REQ-DRY-010 listing each live account; the UI SHALL NOT offer Go Live in the paper environment.
- **REQ-UI-052** Trade Story SHALL show each trade's ConfigReceipt and a configured-versus-executed comparison with every adjustment; the Wealth page SHALL show the Plan Statement per week, the plan-versus-actual variance in dollars per ladder row and the journey state.
- **REQ-UI-053** The Dashboard SHALL show, per enabled instrument, option-history readiness (REQ-MD-022), the number of contracts filling, gapped, listed late and vendor-unavailable with their names, the history source (DXFeed or fallback), the last and next scheduled top-up and the oldest incomplete contract; the Manual page SHALL show fill progress and the blocking reason after an instrument switch.
- **REQ-UI-054** A closed single-leg trade SHALL offer a study that shows how it was taken: what started it, what checked it, how it was protected and how it ended, the instrument on 15-minute Heikin-Ashi candles with the Hull moving average (21) drawn in two colours by direction, and the option on 2-minute candles with the Manual page's standard lines, with every fill drawn at its exact time and price on both charts. The study SHALL be computed when it is opened, from the stored fills, decision and raw bars; no indicator, transformed candle or image SHALL be stored. At CLOSED_FINAL the engine SHALL copy only the raw bars of the study window into the trade's `trade_windows` record, once and never updated, so a study still opens after the market store's retention has passed (10 §3c).
- **REQ-UI-055** The Options page (D-36) SHALL show, for one instrument at a time chosen from the instruments being watched, what the engine worked out from its option chain under REQ-MD-010: today's signal as the vote of the indicators that can lean (and how many of them voted), IV regime, expected move to the close, put/call premium ratio, gamma exposure with its walls, strike zones with max pain, the Moxy aggregate of the calls and of the puts over Δ10–70, and option data quality from REQ-MD-022 (the same figures as the Dashboard readiness strip). Each card SHALL say what it leans by one stated rule; price (IV) and gamma SHALL NOT be presented as a direction; a figure the engine cannot yet work out SHALL be shown as "—" with the reason, never as zero; a failed refresh SHALL keep the last figures and mark them STALE; and the page SHALL send no order and carry no order control.
- **REQ-UI-050** The Manual ticket and every order row SHALL show the manual route destination (account, masked number, broker, LIVE in red) next to BUY and SELL, the Dry Run chip SHALL read `AUTO: …` to state that it covers automated entries only, and a live-account order confirmation SHALL be red and begin with `REAL ORDER`.
- **REQ-UI-048** The UI SHALL show an order as SENT until the venue acknowledges it, as WORKING (with the venue's status text) after the ack, and as FILLED only on execution evidence; it SHALL NOT say "placed" before the ack, and every order SHALL open its OrderTrace.
- **REQ-UI-049** Every V2 addition of 28 §1b SHALL be built whole and verified by end-to-end tests that assert each of its parts, before the milestone that 28 §1b names for that part is done. `UI_PROTOTYPE_APPROVED` is the owner's approval of the look and the layout of the pages as they are; it SHALL NOT count as proof of an addition.

- **REQ-UI-056** The UI SHALL contain no rule evaluation, sizing, ledger, protection or fill logic; a lint SHALL fail on such code under `ui/` (ADR-0028).
- **REQ-UI-057** UI tests in the browser SHALL run on contract fixtures recorded from the Rust engine and replayed by a provider that holds no logic.
- **REQ-UI-058** The global top bar SHALL show the safety state: nothing extra in NORMAL, `DEGRADED` with its scope and reason, or `HALTED` with the cause and a Resume control that asks for re-authentication (REQ-SAF-002).
- **REQ-UI-059** The Studio SHALL show for every strategy version whether it is approved for live entries, and SHALL label a version without approval `DRY RUN ONLY`; the approval dialog SHALL list the registered study, the out-of-sample report and the forward report it names (REQ-RSH-006).
- **REQ-UI-060** WHEN a page has nothing to show because something is not set up yet (no broker linked, no definition, no session played), it SHALL say so and SHALL name and link the next step; a broker that was never linked SHALL be shown as not linked, never as a fault (REQ-G-003, ADR-0045).
- **REQ-UI-061** The app SHALL keep every in-app alert in one inbox. A CRITICAL alert SHALL be counted in the top bar on every page until the owner acknowledges it, also when its cause has gone, and acknowledging SHALL change nothing but the alert. While the app is locked it SHALL show how many alerts wait and nothing of what they say (17 §1a).

### PERF — Performance

- **REQ-PERF-001** Validated signal → broker transport handoff SHALL be p99.9 ≤ 35 ms on the reference workload, counting queue residence, the durable journal flush, encoding and the socket or SDK write; each stage SHALL also be reported with its own histogram (03 §3).
- **REQ-PERF-002** Fill event received → protective order transport handoff SHALL be p99.9 ≤ 35 ms on the reference workload, durable flush included.
- **REQ-PERF-003** A committed event SHALL render in the local UI within p99 50 ms and p99.9 100 ms.
- **REQ-PERF-004** A HOT configuration change SHALL be acknowledged effective within 1 s (p99).
- **REQ-PERF-005** Every decision and order SHALL carry a PipelineTrace of monotonic nanosecond stamps per stage, aggregated into HDR histograms per stage and venue.
- **REQ-PERF-006** CI SHALL fail when an internal p99 regresses by more than 10% against the stored baseline.
- **REQ-PERF-007** The system SHALL measure and display, per broker, signal → acknowledgement and acknowledgement → fill times as measured values; no fill time SHALL be promised.
- **REQ-PERF-009** The latency budgets SHALL also be measured under bursts of 10× and 20× the reference quote rate for 60 s, under venue reconnect, and with the durable commit on each supported OS; a measured miss SHALL be decided by the owner (optimise, or change the target), and nothing SHALL be optimised ahead of a measurement.

### TEST — Testing

- **REQ-TEST-001** Every state machine transition, shield rule, ladder step, tick rounding rule and posting rule SHALL have a unit test.
- **REQ-TEST-002** Property tests SHALL prove: balanced ledger, no oversell, at most one protective order per allocation, and the sells of an ExposureKey never above its long, duplicate fill has no effect, at most one trade per signal, spread leg conservation and deterministic replay.
- **REQ-TEST-003** Indicators, the evaluator, VOG and sizing SHALL have golden tests whose every vector records its provenance (the published definition worked by hand, or a named independent reference); CI SHALL reject a vector whose provenance is V1.
- **REQ-TEST-004** Every V1 incident in 17b SHALL be a permanent replay fixture.
- **REQ-TEST-005** Each venue adapter SHALL be certified per capability with status CERTIFIED, LIMITED, UNSUPPORTED or NOT_TESTED; every cell SHALL start NOT_TESTED, and UNSUPPORTED or CERTIFIED SHALL be set only with official API documentation and evidence from the IBKR paper account or the tastytrade sandbox, and from owner-approved smallest-size live orders only for what those cannot show; a data-only session on the owner's live tastytrade account, one that sends no order and no account-changing request, SHALL also count as evidence for the market-data rows T-CONF-021 … T-CONF-030 of the DXLink stream.
- **REQ-TEST-006** Fault injection SHALL cover crash before and after journal append, crash during an unacknowledged send, disk full, venue disconnect, feed stall and alert provider down.
- **REQ-TEST-007** CI SHALL contain no skipped or quarantined tests; a confirmed defect SHALL add a permanent test before its fix merges.
- **REQ-TEST-009** Certification SHALL proceed in the order IBKR then tastytrade, and SPX, SPY, QQQ.
- **REQ-TEST-010** The UI SHALL have component tests, end-to-end tests for every control and scenario, visual baselines at 1440 and 1280 px, accessibility checks and a render budget test.
- **REQ-TEST-011** Every pull request SHALL answer the review checklist in 20.
- **REQ-TEST-012** The marketable-BUY no-fill catalogue in 17b (L-26) SHALL be a permanent replay and venue-conformance suite, and every order SHALL carry an OrderTrace from the displayed quote to the final UI state.
- **REQ-TEST-013** The one evaluator and every exit rule SHALL have a truth-table suite: for every relation of every catalogue primitive the cases true, false, exactly equal, missing data, stale data and the inverse relation, each mirrored for calls and puts, and a sign test for every exit rule (target, hard stop, soft stop, time stop, profit lock, spread take-profit and stop-loss); a mutation that flips any comparison SHALL fail the suite.
- **REQ-TEST-014** One recorded session SHALL be replayed in CI through backtest, replay and Dry Run, and the three SHALL produce identical decisions, trades and P&L (REQ-RSH-003).

## 4. Retired requirement ids

These ids are never reused. A retired id may appear only in this section and in `docs/adr/`;
`scripts/check-spec.mjs` fails on one anywhere else in `docs/spec/`.

| Retired id | Why | Replaced by |
|---|---|---|
| RETIRED REQ-A-027 | Budget leases and the PortfolioGuard are removed; one thread owns every account (ADR-0031) | REQ-RSK-005 |
| RETIRED REQ-ALR-009 | SMS is removed (ADR-0032) | — |
| RETIRED REQ-DRY-007 | The automated spread lane is not in V2.0 (D-05, ADR-0035) | — |
| RETIRED REQ-G-005 | The instrument set is closed (ADR-0023) | REQ-G-010 |
| RETIRED REQ-GLB-001 | Single-owner, United States only (ADR-0032) | — |
| RETIRED REQ-GLB-002 | Single-owner, United States only (ADR-0032) | REQ-A-015 |
| RETIRED REQ-GLB-003 | Single-owner, United States only (ADR-0032) | REQ-A-016 |
| RETIRED REQ-GLB-004 | Single-owner, United States only (ADR-0032) | REQ-A-032 |
| RETIRED REQ-GLB-005 | Single-owner, United States only (ADR-0032) | REQ-A-031 |
| RETIRED REQ-GLB-006 | Single-owner, United States only (ADR-0032) | — |
| RETIRED REQ-GLB-007 | Single-owner, United States only (ADR-0032) | REQ-MD-004 |
| RETIRED REQ-GLB-008 | Single-owner, United States only (ADR-0032) | REQ-G-002 |
| RETIRED REQ-GLB-009 | Single-owner, United States only (ADR-0032) | REQ-UI-056 |
| RETIRED REQ-GLB-010 | Single-owner, United States only (ADR-0032) | — |
| RETIRED REQ-MOCK-001 | The TypeScript mock engine is retired (ADR-0028) | REQ-UI-043 |
| RETIRED REQ-MOCK-002 | The TypeScript mock engine is retired (ADR-0028) | REQ-API-008 |
| RETIRED REQ-MOCK-003 | The TypeScript mock engine is retired (ADR-0028) | REQ-A-012 |
| RETIRED REQ-MOCK-004 | The TypeScript mock engine is retired (ADR-0028) | REQ-API-004 |
| RETIRED REQ-MOCK-005 | The TypeScript mock engine is retired (ADR-0028) | REQ-UI-057 |
| RETIRED REQ-MOCK-006 | The TypeScript mock engine is retired (ADR-0028) | REQ-UI-056 |
| RETIRED REQ-MOCK-007 | The start gates moved | REQ-G-011 |
| RETIRED REQ-PERF-008 | Hot-path rules are not set before a measurement shows a miss (ADR-0031) | REQ-PERF-009 |
| RETIRED REQ-REL-006 | Content packs are removed; templates ship inside the app (ADR-0032) | REQ-STU-017 |
| RETIRED REQ-REL-011 | Licensing is removed (ADR-0032) | — |
| RETIRED REQ-SIG-011 | The wealth plan no longer sizes a trade (ADR-0024) | REQ-RSK-002 |
| RETIRED REQ-SIG-016 | After-hours routing to ES; ES is excluded (ADR-0023) | — |
| RETIRED REQ-SPR-009 | The automated spread lane is not in V2.0 (D-05, ADR-0035); every spread is entered by the owner | REQ-SPR-010 |
| RETIRED REQ-STU-013 | The resource ledger is removed; jobs and subscriptions are derived from the active plan (ADR-0033) | REQ-STU-008 |
| RETIRED REQ-STU-019 | Successor versions on scanner delete are removed; archiving a referenced scanner is refused (ADR-0033) | REQ-STU-008 |
| RETIRED REQ-STU-020 | Plan barriers, compare-and-swap revoke and three acknowledgements are removed; one thread orders plan swaps and proposals (ADR-0033) | REQ-STU-007 |
| RETIRED REQ-STU-021 | The cleanup reconciliation is removed with the resource ledger (ADR-0033) | REQ-STU-008 |
| RETIRED REQ-STU-022 | The Preview stub is removed; Preview always runs on the Rust replay engine (ADR-0028) | REQ-STU-006 |
| RETIRED REQ-TEST-008 | V1 is not the oracle; the shadow gate is replaced by forward evidence (ADR-0026) | REQ-RSH-007 |
| RETIRED REQ-WM-004 | The seed floor credit existed only to keep plan-driven sizing level (ADR-0024) | REQ-WM-003 |
| RETIRED REQ-WM-009 | Sizing credit is gone; the buying-power check belongs to the RiskAuthority | REQ-RSK-004 |
