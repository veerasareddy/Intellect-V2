# 26 — Testing

Regression safety is designed in: every rule in this spec has a planned test ID, every V1
incident is a replay fixture, and the engine is deterministic so any recorded session can be
replayed bit-for-bit. Correctness is judged against independent oracles, never against V1
output (ADR-0026). This file is the test catalogue: the layers (§1), venue conformance (§2), the
scenarios and suites (§3), the id rules (§4) and the requirement tests that have no table in
their own spec (§5).

## 1. Layers

| # | Layer | What it proves | Tooling | Requirement |
|---|---|---|---|---|
| 1 | Unit | Every FSM transition (the T-FSM ids of 08), shield rule, ladder step, tick rounding, posting rule | `cargo test` | REQ-TEST-001 |
| 2 | Property | Balanced ledger; no oversell; ≤ 1 protective order per allocation, and the sells of an ExposureKey never above its long; duplicate fill has no effect; ≤ 1 trade per signal; spread leg conservation; deterministic replay | `proptest` | REQ-TEST-002 |
| 3 | Risk authority properties | T-RSK-002 … T-RSK-008: an automated quantity never exceeds the risk budget nor, once a plan is connected, the plan's free capital (30 §3a), and no approved quantity exceeds the cost cap or buying power; rounding is down and a result below one contract is NO_TRADE; committed risk never exceeds risk capital; an intent's terms are never altered; a manual quantity is refused, never resized; no risk setting rises by itself (30 §8) | `proptest`, replay | REQ-RSK-002, REQ-RSK-003, REQ-RSK-004, REQ-RSK-005, REQ-RSK-006, REQ-RSK-007, REQ-RSK-008 |
| 4 | Golden vectors | Indicators, the evaluator, VOG and sizing equal vectors that each record their provenance: the published definition worked by hand, or a named independent reference with its version. CI rejects a vector with no provenance or with provenance V1 (T-TEST-003) | `insta`, provenance check in CI | REQ-TEST-003, REQ-MD-009 |
| 5 | Truth tables and mutation run | T-TEST-013: for every relation of every catalogue primitive the cases true, false, exactly equal, missing data, stale data and the inverse relation, each mirrored for calls and puts; a sign test for every exit rule (target, hard stop, soft stop, time stop, profit lock, spread take-profit and stop-loss). A mutation run flips each comparison in turn; a surviving mutant fails CI | `cargo test`; `cargo-mutants` on `trading::signal` and the exit rules | REQ-TEST-013 |
| 6 | Replay | Recorded sessions, every 17b lesson fixture and the scenarios of §3 produce the expected journal | replay harness on the simulator | REQ-TEST-004 |
| 7 | Three-path equivalence | T-TEST-014: one recorded session gives identical decisions, trades and P&L through backtest, replay and Dry Run, when the three are given the same equity and no wealth plan lowers a size or refuses an entry; the values of the plan step are left out of the comparison | replay harness, headless binary | REQ-TEST-014, REQ-RSH-003 |
| 8 | Safety-state table | T-SAF-001: one test per cell of the permitted-actions table in 16 §7 (each action in NORMAL, in DEGRADED in scope and in HALTED); T-SAF-002 … T-SAF-005 for the latch, the scoped blocks, risk reduction and the rule that an acknowledgement is not a fill | `cargo test`, replay | REQ-SAF-001, REQ-SAF-002, REQ-SAF-003, REQ-SAF-004, REQ-SAF-005 |
| 9 | Venue conformance | Each capability row of §2, per venue | adapter suites against the IBKR paper account, the tastytrade sandbox and the DXLink data session of §2 | REQ-TEST-005 |
| 10 | Fault injection | Power loss at every row of the crash matrix of 04 §5 (before commit; committed, bytes not written; bytes written, no ack; acked), restart twice, disk full, a commit that hangs and one that completes after its commands were withdrawn, both writers hanging, a trading core that stalls (ADR-0041), venue disconnect mid-replace, feed stall, alert provider down | fault harness with a power-cut block device | REQ-TEST-006 |
| 11 | Performance | Internal budgets in 03 and its load cases (reference, bursts of 10× and 20×, reconnect, durable commit on each OS). A miss is decided by the owner; nothing is optimised ahead of a measurement | `criterion`, HDR histograms | REQ-PERF-006, REQ-PERF-009 |
| 12 | UI | Components, every control, every scenario, visual baselines 1440/1280 px, axe, render budget, network guard. Browser tests replay contract fixtures recorded from the Rust engine by a provider that holds no logic (T-UI-057); a lint fails on rule, sizing, ledger, protection or fill logic under `ui/` (T-UI-056) | Vitest, RTL, fast-check, Playwright, axe-core | REQ-TEST-010, REQ-UI-056, REQ-UI-057 |
| 13 | Forward gate | T-RSH-006: a strategy version without the owner's approval sends no live automated entry. T-RSH-007: the forward report comes from the journal and the approval is refused below the forward minimums | replay harness, journal | REQ-RSH-006, REQ-RSH-007 |
| 14 | Installer smoke test | T-REL-015: on each of the three targets, install, start, simulated-data banner, save a setting, restart, read it back (25 §4) | CI on macOS arm64, Windows x64 and Linux x64 | REQ-REL-015 |

Rules: no skipped or quarantined tests (REQ-TEST-007); a confirmed defect adds a permanent
test before its fix merges; a failing golden value is investigated, never re-blessed to make
CI green; V1 output is never an expected value; a planned test is never reported as passed.

## 2. Venue conformance (REQ-TEST-005)

Two execution venues are certified, `ibkr` and `tastytrade`, and the market-data providers
they bring: IBKR market data and tastytrade's DXLink stream. A direct DXFeed subscription, if
the owner holds one, passes the same data rows before it is used (REQ-MD-016). The simulator is
engine code and is tested by the other layers.

This section defines each capability row, its test and the evidence a run must store. **The
status of each cell lives in 31 and nowhere else**: CERTIFIED, LIMITED (with its stated policy),
UNSUPPORTED or NOT_TESTED per venue and row. A row here and a row in 31 carry the same name.

**Evidence rule.**
- Every cell starts NOT_TESTED. No cell is set from an assumption or from reading notes.
- A cell changes only with official API documentation **and** evidence stored with the test
  run: date, adapter commit, account kind, the requests and the venue's replies.
- A run of M1b has no adapter (27 §3). Its evidence names, in place of the adapter commit, the
  content hash of the spike program, the toolchain and the client-library versions. The
  adapters repeat their rows under their own commit: the IBKR rows in M2, the IBKR combination
  rows T-CONF-006 and T-CONF-018 and the combination part of T-CONF-033 in M4, and the tastytrade
  rows in M5. A cell the adapter
  cannot repeat there goes back to NOT_TESTED.
- Evidence is kept in two layers. The evidence note, one per cell, is in the repository under
  `testdata/conformance/`, in one file per venue or provider; the answers to the licence rows
  of 31 §6 have a file of their own beside them, `licences.md`. A note holds no account number,
  no secret, no price and no quote value, and it carries the SHA-256 of its raw capture. The
  raw capture, which holds the requests and the venue's replies, stays on the owner's machine,
  outside the project folder. It never holds a credential or a token, and it holds a
  placeholder in place of every account number: the capture writer removes them before
  anything reaches the disk (REQ-SEC-003). A capture writer is shown to remove planted values
  before its first run, and an evidence note is scanned for every account number and keychain
  value before it is committed.
- No program stores a market-data value, in any run, until that provider's storing question is
  VERIFIED in 31 §6: the IBKR row on storing quotes and bars for IBKR data, the DXLink row for
  the DXLink stream, and the DXFeed direct row on storing for a direct subscription. Until then a capture keeps message types, field names, presence, times and
  counts; for market data this narrows "the venue's replies" above. The limit price of our own order and
  the price, fee and cash of our own execution are order records, not market data: the raw
  capture keeps them, and the note never does. Once the row is VERIFIED, the raw capture of
  that provider's data may be kept in full.
- IBKR: the paper account, through IB Gateway; a live order only as 27 §3 allows in M7.
- tastytrade: the sandbox first. A smallest-size live order, approved by the owner one order at
  a time, is used only for what the sandbox cannot show, and only under the start-safe rule
  (REQ-DRY-001).
- DXLink stream: a data-only session on the owner's live tastytrade account is evidence for
  the market-data rows T-CONF-021 … T-CONF-030. Such a session sends no order and no
  account-changing request.
- A recorded session may repeat a certified result in CI. It never certifies a cell. A recorded
  session committed for CI follows the note's rule: no account number, no secret, no price and
  no quote value from a venue; synthetic values stand in their place.
- Order: IBKR then tastytrade; SPX, then SPY, then QQQ (REQ-TEST-009). The VIX index has data
  rows only.

### 2a. Execution capabilities (31 §4)

| Test | Capability | What the run must show |
|---|---|---|
| T-CONF-001 | LMT buy and sell | A limit buy and a limit sell of one contract are accepted, acknowledged, and filled or left working at the stated price, each reported with its native identity; which error codes that carry an order id are terminal (31 §5a), and for each terminal code whether the rejection is temporary or permanent (ADR-0041) |
| T-CONF-002 | MKT sell | A market sell of a held contract is accepted and filled; a restriction the venue applies becomes the LIMITED policy; the time from release to fill is recorded, for `ladder.market_order_wait_ms` (ADR-0041) |
| T-CONF-003 | Change a working order in place (`replace_mode` = ATOMIC_AMEND) | A price and a quantity change keep one native order; a fill during the change is reported once; at no moment can two orders fill for the same quantity (REQ-PRT-004, REQ-PRT-015); whether the quantity of a modify is the order's total, fills included (31 §5a) |
| T-CONF-004 | Broker cancel-replace in one request (`replace_mode` = BROKER_CANCEL_REPLACE) | One request cancels and replaces; the old order cannot fill once the new one can; both identities are reported (REQ-PRT-004). Evidence only: a broker replace still counts as two sells (ADR-0012, ADR-0035) |
| T-CONF-005 | Cancel, with terminal confirmation | A cancel ends in a terminal status the adapter can tell apart from "cancel received"; whether that status names the final filled quantity, also when a fill met the cancel (T-FSM-256) |
| T-CONF-006 | Native multi-leg order and leg mapping (vertical, iron condor) | One combo order; each leg's execution is reported and maps to its ContractId; the net price is honoured (REQ-SPR-003, REQ-SPR-006); a combo-level report is told apart from the leg executions (31 §5a) |
| T-CONF-007 | Partial fill events | Each partial fill arrives as its own execution with its own native execution id |
| T-CONF-008 | Order identity echoed (05 §1a) | The reference the engine sends, or the native id it journaled before submit, comes back on every status and execution (REQ-A-028); for tastytrade, whether a client reference is accepted and echoed (05 §1a) |
| T-CONF-009 | Lookup by our id is authoritative, closed and cancelled orders of the session included | The lookup returns the order itself with its final status and filled quantity, also after a reconnect (REQ-A-026) |
| T-CONF-010 | Execution history recovery (window, completeness) | Executions dropped on purpose are recovered from history; the window the venue serves is measured (REQ-ACC-008); whether it is the current day only (31 §5a) |
| T-CONF-011 | Execution corrections and busts | How the venue reports a correction or a bust, with the correction sequence kept (REQ-ACC-001) |
| T-CONF-012 | Late fill after a confirmed cancel | Whether the venue can report a fill after it confirmed the cancel, and under which identity (REQ-A-026) |
| T-CONF-013 | Commission reports | Commission and fees per execution, and when they are final (REQ-ACC-006) |
| T-CONF-014 | Option contract mapping for SPXW, SPY and QQQ (every class in 05 §1) | ContractId to native symbol and back for each class; a mapping that resolves to two ContractIds is refused (REQ-A-015) |
| T-CONF-015 | Sign-in at start and re-authentication | Sign-in, token renewal through the one serialized token store, and the venue's daily restart or session expiry (17b L-21) |
| T-CONF-016 | Reconnect and resync | After a forced disconnect, open orders, executions and positions are resynced and nothing is sent again (REQ-A-013) |
| T-CONF-017 | Native OCO or broker-side stop | Recorded for information; not used in V2.0 (25 §10) |
| T-CONF-018 | Buy-to-close of one leg of a spread, with a fresh position query after the fill | The prerequisite of automatic buyback (REQ-SPR-012, REQ-SPR-013) |
| T-CONF-019 | Expiry: exercise, assignment and cash-settlement reporting | The events the venue reports for an expired, exercised, assigned and cash-settled lot, and when (REQ-ACC-013); what the venue gives for a cash-settled index lot when it sends no event (31 §5a) |
| T-CONF-020 | Rate and pacing limits for orders | The measured limit and the venue's reply when it is exceeded; the adapter's declared pacing matches it (REQ-A-031) |
| T-CONF-031 | Account summary: equity, buying power and how often they refresh | Net liquidation value and buying power are reported with a time; the refresh interval is measured, because the RiskAuthority accepts a summary only inside its age limit (REQ-RSK-005, 30 §3) |
| T-CONF-032 | A sell accepted while a buy on the same contract works | With one contract held and a limit buy for the same contract working below the market, a limit sell of the held contract above the market is accepted, or is refused with a stated code. The sell never exceeds the held quantity (REQ-PRT-001, ADR-0037) |
| T-CONF-033 | Day order for every order class (13 §5a) | A limit order, a market order and, on the venue's own form, a combination order are accepted as day orders; the run records how the venue names the time in force, in which sessions a day order works, and the terminal status it reports when an unfilled one ends with the session (T-FSM-042, ADR-0040) |

### 2b. Market-data capabilities (31 §5)

Certified per provider, for SPX, SPY, QQQ and the VIX index (REQ-MD-004, REQ-MD-014).

| Test | Capability | What the run must show |
|---|---|---|
| T-CONF-021 | Real-time option quotes with sizes | Bid, ask and both sizes stream for every contract of the scan window; a missing entitlement is reported, never shown as zero |
| T-CONF-022 | Separate bid and ask timestamps | Each side carries its own source time; if it does not, the cell is LIMITED and its policy says which time the engine uses (REQ-MD-014) |
| T-CONF-023 | Greeks and implied volatility | Delta and implied volatility per contract, with their own timestamps; the time between two updates is measured, because the age limit `md.greeks_max_age_ms` is set from it (18 §Open figures) |
| T-CONF-024 | Concurrent subscriptions | The measured number of concurrent subscriptions. This is the certified capacity that REQ-STU-014 reads |
| T-CONF-025 | Enough lines for the scan window of SPX, SPY and QQQ at once | The scan window's contract count against that capacity; a shortfall is a LIMITED cell with a config policy, never a silent narrowing |
| T-CONF-026 | Index values for SPX and VIX | Both indexes stream with timestamps |
| T-CONF-027 | Feed epoch and sequence on reconnect | A reconnect shows as a new epoch; no quote of the old epoch is taken as current (REQ-MD-014, REQ-MD-015) |
| T-CONF-028 | History for live contracts | Candles of each time frame's own basis (2, 5 and 15 minutes) over 10 regular-hours sessions, with the pacing measured, and the time to fill one instrument's scan window (REQ-MD-005, REQ-MD-007) |
| T-CONF-029 | History for expired options | Whether any is served; recorded for research planning (32) |
| T-CONF-030 | Session token life (DXLink) | The token's life is measured and the adapter renews it without a gap in the stream |

Data licence and entitlement rows (31 §6) are answered by documents, not by test runs
(REQ-MD-016, REQ-MD-024). T-MD-024 (§5) proves the engine obeys them.

## 3. Scenario catalogue

Scenarios run on the Rust simulator (`adapters::sim` fed by `adapters::replay`, ADR-0028): the
same evaluator, RiskAuthority, AccountAuthority and protection code as live trading, with the
one fill model (33 §2). Each is built for SPX first, then repeated for SPY and QQQ
(REQ-TEST-009). The UI's browser tests replay contract fixtures recorded from these runs
(REQ-UI-057).

Numbers are stable. A removed scenario's number is never reused: 35, 39, 49, 68, 69 and
71 … 74 are retired (budget grants between accounts, an excluded instrument, plan-driven sizing
and the Studio's removed retirement machinery: ADR-0029, ADR-0023, ADR-0024, ADR-0033).

| # | Scenario | What must happen | Key requirements |
|---|---|---|---|
| 1 | `NORMAL_SESSION` | Quotes stream, scanners evaluate, a few decisions, one trade round trip | REQ-SIG-006 |
| 2 | `BUY_PARTIAL_FILL_PROTECT` | SPX BUY 1000: 200 fill → protection 200; 200 sell; 300 more fill → protection 300; remainder working | REQ-PRT-001, REQ-ACC-003 |
| 3 | `TARGET_HIT` | Protective target fills; broker-zero; receipt PROVISIONAL → FINAL | REQ-ACC-006 |
| 4 | `SHIELD_HARD_STOP_LADDER_TO_MKT` | Loss passes hard stop; RUNG0…RUNG3 never upward; MKT | REQ-PRT-011 |
| 5 | `TIME_STOP_PROFIT_LOCK` | Green at time stop → target to entry + trail, profit lock; later dip cannot reprice lower | REQ-PRT-009 |
| 6 | `SOFT_STOP_REPRICE` | Loss ≥ soft stop after time stop → target to entry − modify % | REQ-PRT-009 |
| 7 | `MAX_HOLD_EXIT` | Max hold reached → market sell via ladder | REQ-PRT-009 |
| 8 | `CANCEL_REPLACE_FILL_RACE` | Fill arrives while a cancel-replace is pending; no oversell; coverage correct | REQ-PRT-004 |
| 9 | `SPREAD_CREDIT_ENTRY_EXIT` | SPX put credit spread as native combo; take-profit at 50% | REQ-SPR-003, REQ-SPR-004 |
| 10 | `SPREAD_PARTIAL_LEG_REFUSED` | Venue without combo support → `COMBO_UNSUPPORTED`; no legging | REQ-SPR-003 |
| 11 | `OSS_SIGNAL_VOG_GO` | OSS ema_cross on SPX 5900C → VOG GO with values → trade | REQ-SIG-002, REQ-SIG-007 |
| 12 | `OSS_SIGNAL_VOG_NO_GO` | VOG NO_GO with named failures; cooldown suppresses repeats | REQ-SIG-009 |
| 13 | `VOG_INSUFFICIENT_DATA_REJECT` | Strike with 142/200 bars → reject with evidence | REQ-SIG-008 |
| 14 | `DRY_RUN_PIPELINE` | Dry Run on: full pipeline, the approved intent goes to the SimBroker and fills by the one fill model, 🧪 DRY book, no wealth posting | REQ-DRY-003, REQ-DRY-004 |
| 15 | `DRY_RUN_MANUAL_BYPASS` | Dry Run on: a manual order still follows the manual route (`ACCOUNT` or `SIM`), not Auto Dry Run | REQ-DRY-005, REQ-DRY-009 |
| 16 | `DRY_RUN_PROTECTS_REAL_EXPOSURE` | Dry Run on with a real position: protection still placed | REQ-DRY-005 |
| 17 | `STALE_FEED_BLOCKS_ENTRY` | Feed stale 15 s → entries blocked on that instrument, exits continue | REQ-MD-002 |
| 18 | `BROKER_DISCONNECT_WITH_OPEN_ORDER` | Venue DOWN with working order; reconnect → SYNCING → sweep → READY | REQ-PRT-014 |
| 19 | `INSTRUMENT_SWITCH_PINNED_PROTECTION` | Switch SPX → SPY with open SPX position: conflict list returned, confirm, SPX protection unchanged | REQ-MD-012 |
| 20 | `CONFIG_APPLY_REJECT_ROLLBACK` | One draft with edits in two sections, an invalid hard stop among them → refused whole: no version is made, no value of the draft is applied, and the draft is no longer held, so a second apply of its `draft_hash` is refused with `UNKNOWN_ID`; the edits saved again with a valid hard stop get another `draft_hash` → one new version that holds the edits of both sections; rollback restores both as one new version; open trade keeps its version | REQ-CFG-003, REQ-CFG-005, REQ-UI-040 |
| 21 | `WEALTH_5_PLAN_TRACKING` | Each plan's book moves only through postings of closed trades of its environment's accounts, never of the DRY book, and the owner's audited actions. No milestone the book has not reached, no shortfall, journey state or week grade changes a quantity, an approval or a block; what the reached stage does is scenario 94; a refused, unsized, lowered or partly filled entry is explained by its Decision record and is not a plan event | REQ-WM-002, REQ-WM-012, REQ-WM-015 |
| 22 | `LATE_FEE_CORRECTION_REVISED` | Fee correction → receipt REVISED, revision 2; wealth corrected once | REQ-ACC-005, REQ-WM-006 |
| 23 | `ALERT_TELEGRAM_FAIL_RETRY` | Telegram down: retries, FAILED_PERMANENT; protection timing unaffected | REQ-ALR-003 |
| 24 | `RESTART_RECONCILE` | Restart mid-trade: replay, shield state restored, reconcile, READY | REQ-PRT-010, REQ-ACC-007 |
| 25 | `CRASH_MATRIX` | Power cut at each crash point of 04 §5, then restart twice: no venue byte before `durable_seq`, no duplicate submission, every order resolved by evidence | REQ-A-013, REQ-A-026 |
| 26 | `REPRICE_RACES` | CANCEL_THEN_PLACE: old sell fills while its cancel is pending; new ack before old cancel confirm; amend rejected; disconnect mid-replace; executable sell quantity never exceeds the long | REQ-PRT-004, REQ-PRT-015, REQ-PRT-016 |
| 27 | `FLAT_WITH_ENTRY_WORKING` | BUY 1000 → 200 fill → 200 exit → 300 fill → 300 exit → cancel 500 (delayed cancel ack) → one receipt, one wealth posting, none earlier | REQ-ACC-011 |
| 28 | `FILL_AFTER_FINAL` | Venue reports a quantity-changing execution after CLOSED_FINAL → continuation trade with protection; FINAL receipt unchanged | REQ-ACC-012 |
| 29 | `UNKNOWN_NOT_FOUND_THEN_FILLS` | Accepted order absent from queries for 90 s, then a fill arrives → stays UNKNOWN, risk reservation held, fill applied and protected; never resent | REQ-A-026 |
| 30 | `SHARED_CONTRACT_ALLOCATIONS` | Two trades on one contract with different targets; manual average beside an automated sell; spread long leg on a contract held long; opposing spread short refused | REQ-A-024, REQ-A-025 |
| 31 | `CONTRACT_ID_SERIES` | SPX AM monthly and SPXW PM on the same date and strike; adjusted SPY class → distinct ContractIds, no chart cross-linking; an order on a class outside the tradeable set is refused `OUT_OF_SCOPE` | REQ-A-015, REQ-G-010 |
| 32 | `MARKETABLE_BUY_NO_FILL` | Every L-26 case in 17b | REQ-TEST-012 |
| 33 | `QUOTE_SIDE_STALE` | Fresh ask with a 6 s old bid → not qualified; unchanged quote with feed liveness → qualified; epoch change → not qualified | REQ-MD-014, REQ-MD-015 |
| 34 | `SPREAD_LEG_EXPOSURE_OWNER_AWAY` | Automatic buyback is enabled for the venue and account. Combo leg diverges, owner silent 60 s → remainder cancelled, naked short bought back, long leg held. Repeated, and the owner cancels the buy → the buyback ends, no second one starts, CRITICAL `spread.leg_exposure` repeats | REQ-SPR-012 |
| 36 | `PREFLIGHT_STALE_AT_DISPATCH` | Token issued, then quote, config or mode changes before send → dispatch re-check refuses; Quick mode re-checks too | REQ-API-009 |
| 37 | `EXPIRY_CASH_SETTLEMENT_SPX` | SPXW long held to PM settlement (lane allows) → receipt PROVISIONAL until the settlement value is recorded; one FINAL; no wealth posting before it | REQ-ACC-013 |
| 38 | `EXPIRY_PHYSICAL_SPY_ASSIGNMENT` | SPY put credit spread, short leg ITM at the close, assigned overnight → combo closed inside the liquidation window when possible; if assigned, stock lot imported as EXTERNAL/UNRESOLVED, CRITICAL, never traded automatically | REQ-ACC-013 |
| 40 | `EXPIRY_EARLY_CLOSE_DAY` | Early-close calendar day (13:00 ET) → spread EOD, liquidation window and restart blackout move with the calendar; no rule fires at the normal-day time | REQ-MD-017 |
| 41 | `RETURN_METRICS_BY_STRUCTURE` | Long call, put credit spread, iron condor, debit spread, averaged entry → each receipt shows its named metric and stored denominator; credit spread return on risk = net ÷ (width − credit) × qty × mult | REQ-ACC-004 |
| 42 | `TARGET_RESOLUTION_ORDER` | Lane with VIX-bucket, instrument and base targets set; config changed after entry → the first set value wins with its source persisted; the open trade's target never changes | REQ-SIG-017 |
| 43 | `LIVE_STARTS_IN_DRY_RUN` | Live Go Live active with Dry Run OFF and an open live position; engine restarts → live Dry Run ON and route SIM after boot; the open position's protection keeps working; automated entries go to the SimBroker; manual orders go to SIM; INFO `mode.started_safe` | REQ-DRY-001 |
| 44 | `GO_LIVE_NEEDS_REAUTH` | Go Live attempted with wrong password, missing TOTP, wrong typed account name, platform not READY, or in paper → each refused with its reason; Dry Run stays ON; success only when all hold; nothing survives a restart | REQ-DRY-010, REQ-UI-051 |
| 45 | `LIVE_ONLY_VENUE_ENVIRONMENT` | Only tastytrade linked; no IBKR → no paper environment exists for it; the account shows LIVE; the startup rule applies; the first-run wizard does not offer paper trading on it | REQ-G-009 |
| 46 | `CONFIG_RECEIPT_TRUTH` | Lane with VIX-bucket target, custom delta tolerance, a lowered risk fraction and a cost cap; config edited mid-trade → the receipt holds every resolved value and source (risk capital, risk fraction and loss per unit included); the open trade keeps its version; the UI shows saved, effective and open-trade versions apart; with a changed `instrument.SPX.strike_window` still waiting at the entry decision, the receipt holds the value in force, not the value of the version it names, and names the field as waiting | REQ-CFG-009, REQ-CFG-011 |
| 47 | `NO_SILENT_CLAMP` | Invalid target, missing delta, price off the tick, sizing that rounds down, quantity above a rail → invalid or missing: refusal with a named reason, nothing substituted; tick snap, rounding down and a quantity lowered by the plan step recorded as adjustments `{configured, applied, reason}`; the quantity above a rail is refused, never reduced | REQ-CFG-010, REQ-SIG-012 |
| 48 | `WEALTH_LADDER_ORACLE_5_PLANS` | Scripted wins, losses, partial exits, fee corrections and a loss that takes the book below its opening balance on WM231K, WM232K, WM235K, WM2310K, WM2320K → engine equals the independent reference calculator to the cent for every week, the week in use and the stage capital after each step included; one posting that completes several weeks gives each of them its statement; the Plan Statement identity holds; closing book of a week = next opening book; the engine posts by itself only net results of closed trades of the environment's accounts and their later corrections, every other posting comes from an owner command, and none is a credit | REQ-WM-003, REQ-WM-011, REQ-WM-014 |
| 50 | `WEALTH_PLAN_JOURNEY_COMPLETE` | Run a plan from week 1 to its final week → states move per T-FSM-173 … 180 and 316; COMPLETE only when book capital has reached the EndWeek figure of the final week; the row of that week stays in use, so automated entries go on with its stage; the completion report equals the postings; no text implies assured completion | REQ-WM-013 |
| 51 | `HISTORY_RESTART_RESUME` | Restart mid-session with partial bars on disk, a gap, and a due scheduled run → stored bars reloaded; states recomputed (not remembered); fill resumes in priority order; catch-up run at once; entries open on an instrument only when its readiness meets the gate | REQ-MD-019 |
| 52 | `HISTORY_TOPUP_ALL_INSTRUMENTS` | 30-minute scheduler with the three enabled instruments, two not selected; one run missed → every enabled instrument topped up, not only the selected one; the missed run raises `marketdata.history_incomplete` and `history_topup_overdue`; the run time is persisted | REQ-MD-020 |
| 53 | `INSTRUMENT_SWITCH_REFILL` | Switch SPX → SPY with gaps in SPY; SPX holds a position → SPY priority 1, gaps refilled, entries on SPY blocked until ready, progress shown; SPX keeps updating and its protection is untouched; no instrument unloaded | REQ-MD-021, REQ-MD-012 |
| 54 | `DXFEED_DROP_AND_REPAIR` | The DXLink stream disconnects 6 minutes, reconnects with a new epoch; token refresh during the repair → contracts GAPPED, then only the missing span re-requested and COMPLETE; OSS skipped them meanwhile; serialized token store used; IBKR fallback shown only if the stream stays down | REQ-MD-023 |
| 55 | `HISTORY_LISTED_LATE_AND_UNAVAILABLE` | A strike listed 40 minutes ago; a strike the vendor cannot supply → LISTED_LATE scanned only after live bars reach the minimum; VENDOR_UNAVAILABLE named and excluded; no bar is invented or interpolated; coverage shows both numbers | REQ-MD-018, REQ-MD-022 |
| 56 | `STUDIO_CREATE_ACTIVATE` | Owner builds a scanner from the catalogue (EMA cross, RSI, ADX), a strategy referencing it by id, validates, previews, applies → DRAFT → ACTIVE; the plan is swapped once; Preview lists fires and places no order; the strategy trades through the normal pipeline; every condition result is in the Decision | REQ-STU-001, REQ-STU-002, REQ-STU-006 |
| 57 | `STUDIO_RENAME_DUPLICATE` | Rename an ACTIVE scanner; duplicate a strategy; rename the duplicate to the original's name → rename changes the name only: no plan swap, no new version, references unaffected. The duplicate has a new id, shares no cooldown or history, and two definitions may carry one name | REQ-STU-005, REQ-STU-015 |
| 58 | `STUDIO_SCANNER_ARCHIVE_SHARED_SUBSCRIPTION` | Two scanners watch SPX 5m, neither used by an ACTIVE or PAUSED strategy; one is archived; later the other → after the first archive the derived subscription set still holds SPX 5m; after the second it does not, and history top-up stops for contracts nothing needs; the sets in use equal a fresh derivation from the plan | REQ-STU-008 |
| 59 | `STUDIO_ARCHIVE_WITH_OPEN_TRADE` | Strategy holds 200 contracts with a Shield and a working target, and has an unfilled entry order; the owner archives it → new entries stop at once and the unfilled entry is cancelled; the strategy is ARCHIVED; the 200 contracts keep their protection, target, stop ladder and ledger rules under the original ConfigReceipt until the trade closes with a FINAL receipt; the UI shows how many of its trades are still open | REQ-STU-009, REQ-CFG-005 |
| 60 | `STUDIO_PENDING_SIGNAL_AFTER_DEACTIVATE` | A TradeProposal is queued; the owner pauses or archives its strategy before the trading core handles it → the proposal is refused (`STRATEGY_NOT_ACTIVE`) and recorded SUPPRESSED; no trade, no TradeId, no venue byte | REQ-STU-007 |
| 61 | `STUDIO_RAPID_CONFIG_CHANGES` | Twenty edits, pauses, resumes and an archive applied within one second, two with a stale draft version → commands serialize; each accepted one swaps the plan once; stale ones are refused; the final plan equals the last accepted command; no half-applied plan is ever observable | REQ-STU-007 |
| 62 | `STUDIO_CRASH_MID_ARCHIVE` | Process killed after the archive is journaled and before the plan swap; restarted twice → boot rebuilds the plan from the journal; the definition is ARCHIVED as journaled; the derived job and subscription sets hold nothing for it | REQ-STU-008, REQ-STU-010 |
| 63 | `STUDIO_RESTART_NO_RESURRECTION` | Archive a scanner and a strategy, restart, replay the journal, restart again → neither returns to the plan or an alert route; no id is reissued; the projection equals the journal | REQ-STU-010 |
| 64 | `STUDIO_ROLLBACK_IMPORT_NO_RESURRECTION` | Roll back to a config version, and import a bundle, both containing archived definitions; then update the app → archived definitions stay ARCHIVED and are listed; a strategy version that names an archived scanner is refused `DEFINITION_ARCHIVED` with the list; everything else is restored; an archived TEMPLATE is not re-added; Restore creates a new DRAFT that must be validated, previewed and applied again | REQ-STU-010, REQ-STU-017 |
| 65 | `STUDIO_CREATE_ARCHIVE_CYCLES` | 200 create → apply → archive cycles of scanners and strategies with subscriptions → the plan-derived job and subscription sets equal the baseline after each cycle and at the end; ids are never reused | REQ-STU-008, REQ-STU-018 |
| 66 | `STUDIO_CAPACITY_REFUSAL` | Activate a scanner whose plan would need more market-data subscriptions than the provider's certified capacity (31); a scanner with more conditions or a deeper group than the catalogue allows → refused with `SLOT_CAPACITY_EXCEEDED` or the validation reason, naming the numbers; nothing partly applied; archived definitions do not count | REQ-STU-014 |
| 67 | `STUDIO_SHARED_SCANNER_ARCHIVE_REFUSED` | Scanner A is used by an ACTIVE strategy and by a PAUSED one; the owner archives A. Repeated with a strategy that starts using A after the archive dialog was opened → refused `DEFINITION_REFERENCED` with the list the engine holds at that moment; no state change; the archive succeeds once no ACTIVE or PAUSED strategy references A | REQ-STU-008, REQ-STU-012 |
| 70 | `STUDIO_LATE_FILL_AFTER_ARCHIVE` | A strategy's working entry is cancel-pending when the strategy is archived, then fills; a second entry is UNKNOWN → the fill is booked and protected under its ConfigReceipt; the strategy stays ARCHIVED and shows the open trade; the UNKNOWN order follows the order machine and no timer releases it | REQ-STU-009, REQ-A-026 |
| 75 | `RISK_SIZE_ROUNDS_DOWN` | Equity $5,000, `risk.per_trade_risk_pct` 1.0, full-premium sizing off, hard stop 0.20; SPY option at 1.20 → budget $50, loss per unit $24, quantity 2 and never 3; cost $240 inside the cost bound; the order price then moves more than one tick → the intent is void and the proposal is sized again | REQ-RSK-002, REQ-RSK-003, REQ-RSK-004 |
| 76 | `RISK_SIZE_BELOW_ONE_NO_TRADE` | Equity $5,000, `risk.per_trade_risk_pct` 1.0, full-premium sizing on; SPX option at 4.00 → loss per unit $400 against a budget of $50; the Decision ends NO_TRADE `SIZE_BELOW_ONE_CONTRACT` with both numbers as evidence, `qty_risk` 0, `qty_plan` "not judged" and the risk settings as what decided, also with a plan whose free capital is $6,150; no TradeId, no order, nothing retried with looser values | REQ-RSK-003, REQ-SIG-018 |
| 77 | `HALT_LATCHED_RESUME` | A HALT-tier invariant fires with a position open (a journal commit failure is injected); the condition recovers; the engine restarts → entries are refused `HALTED_RESUME_REQUIRED`; protection and exits keep working, through `emergency.log` while the journal cannot commit; the platform is still HALTED after the recovery and after the restart; Resume without re-authentication is refused; Resume while a HALT condition is unhealthy is refused; a re-authenticated Resume with every condition healthy ends HALTED | REQ-SAF-001, REQ-SAF-002, REQ-SAF-004 |
| 78 | `STRATEGY_NOT_LIVE_APPROVED_DRY_ONLY` | Live environment after Go Live; strategy version n is approved; an edit creates version n+1; a signal fires for n+1 → the entry runs in Dry Run only, on the SimBroker; a live entry is refused `STRATEGY_NOT_LIVE_APPROVED`; the Studio labels n+1 `DRY RUN ONLY`; approval is refused below the forward minimums; after the owner's re-authenticated approval naming the study, the out-of-sample report and the forward report, n+1 sends live entries; a rename needs no new approval | REQ-RSH-006, REQ-RSH-007, REQ-UI-059 |
| 79 | `DRY_RUN_MEASURED_RESULT` | Dry Run on; an automated entry is approved and filled by the SimBroker on live quotes; later its target or a shield fires → the simulated trade is protected, shielded and closed by the same rules as a real one; entry and exit fills come from the one fill model with fees; the receipt in the DRY book carries a measured P&L that counts toward the version's forward report; nothing posts to wealth and nothing reaches a broker | REQ-DRY-003, REQ-RSH-001, REQ-RSH-007, REQ-WM-005 |
| 80 | `CONFIG_WAITING_VALUES` | A position is open; one draft changes `backups.keep` (`HOT`), `instrument.SPX.strike_window` (`NEXT_FLAT`) and `market.option_bar_sessions` (`RESTART`) → one version, journaled at once; `backups.keep` is in force, the other two wait with both values on the `config` topic and in `config.section`; an entry decision made now has a receipt with the values in force that names the two waiting fields; the engine restarts with the position still open → the `RESTART` value is in force, journaled `ConfigFieldsActivated`, and the `NEXT_FLAT` value still waits; a later version changes `instrument.SPX.strike_window` again → the first waiting value never takes effect and the journal says so; the position closes and no exposure is left → the later value is in force, journaled `ConfigFieldsActivated`; a rebuild from the journal gives the same `config_effective` rows at every step | REQ-CFG-004, REQ-CFG-009, REQ-A-007 |
| 81 | `CONFIG_MODE_FIELDS_REFUSED` | A draft with a valid edit in another section and `mode.environment` → refused whole with `CONFIG_VALIDATION_FAILED` naming the field, no version; the same with `mode.dry_run.paper` and with `mode.dry_run.live`; the owner rolls back to a version saved in the other environment with Dry Run off, which also differs in another setting → the rollback is not refused, and the environment and Dry Run in force are unchanged after the rollback; an import of a bundle from the other environment makes a draft that does not carry `mode.environment`, `mode.dry_run.paper` or `mode.dry_run.live` | REQ-A-005, REQ-CFG-003, REQ-CFG-007 |
| 86 | `NO_SERIES_AND_STALE_GREEKS` | A session date with no series of the instrument → the Decision ends NO_TRADE `NO_SERIES_TODAY`, and no later expiry is chosen. On a normal day the Greeks of the picked strike are older than `md.greeks_max_age_ms`, then have neither a source time nor a receive time → SUPPRESSED `GREEKS_STALE` both times with the strike, the age and the limit; no neighbouring strike is taken in its place | REQ-SIG-005, REQ-SIG-018, REQ-MD-014 |
| 87 | `TRADE_FACTS_KEPT` | An entry is decided with the VIX live, and another with the VIX feed stale → the first trade holds the value of that moment, the second holds none and shows "—"; a rejected order holds the reason code and the venue's own text, shown as text also when it contains markup, with an account number in it masked in the alert and the log; the trade-results curve equals the running sum of the net results of the closed trades at their current receipt revision, moves when a receipt is revised, does not move on a deposit or a withdrawal, and has no point from before the first trade of the journal; every order of the run is recorded as a day order, an entry order still unfilled when its session ends becomes EXPIRED by the venue's event, and no order of the run works in the next session (13 §5a) | REQ-A-007, REQ-SEC-003, REQ-DRY-004 |
| 82 | `STOP_LADDER_ROUNDS` | A hard stop on 2 contracts while the target rests → the target is cancelled and confirmed dead before RUNG0. The market order is rejected with a temporary code; repeated with a market order that still works after `ladder.market_order_wait_ms`, whose cancel meets a fill of 1 → the next round starts only after terminal evidence and the pause, for the quantity left only; CRITICAL `position.exit_not_closed` from the first round on. A permanent code on the market order, by its reply and, repeated, found by a query → ENDED, no further round. A permanent code on a rung → the market order of that round still goes, and the round is the last. The session closes → nothing more is sent. At no step can the sells fill for more than the long. The bid does not fall between two rungs → the order stays as it is and only the step advances; the bid goes stale → the rung is cleared and the market order follows. The re-check before dispatch refuses a rung, and, repeated, an earlier submit on an account with `HISTORY_ONLY` gets no reply → HELD with that cause and CRITICAL, one new try after `ladder.round_pause_ms` or once the comparison of 05 §1a has run; never two tries without a pause | REQ-PRT-011, REQ-PRT-015 |
| 83 | `PROTECTIVE_SELL_REJECTED` | A protective sell is rejected with a temporary code, by its reply and, repeated, after its ack → three quick tries, then CRITICAL `protection.gap` and one try every `protection.slow_retry_s`. The same with a terminal code without a class. A permanent code → no retry; a target moved to another price sends one order, and its permanent rejection sends none for the same version. A code on no certified list → the order keeps its state and counts, and no second sell is sent. The hard stop is breached in SLOW_RETRY and in CANNOT_PLACE → the ladder runs | REQ-PRT-001, REQ-PRT-011, REQ-PRT-015 |
| 84 | `LIQUIDATION_WINDOW` | On an expiry day with an early close: longs on SPY, QQQ and SPXW are held when the window opens → each exits through the ladder, reason `LIQUIDATION_WINDOW`. A long that comes into the window later, and an engine started inside it → the same, and no target sell is placed first. An SPXW long whose lane holds to settlement → not sold by the window, no GAP after the close. A USER_MANAGED long → not sold, CRITICAL `position.owner_managed_at_expiry`. A ladder that ended on a permanent rejection before the window → started once more when it opens; one that ended inside the window → not started again by it. The owner's limit exit rests when the window opens → it is replaced by the ladder; one ordered inside the window → it rests. An entry, automated and manual, for a position that the open window would sell → refused `TRADE_WINDOW_CLOSED`, in preflight and at the re-check. The owner sets USER_MANAGED while a round runs → the rounds end, the order is cancelled, the owner is told that nothing protects the position. Quantity left at the calendar close → EXPIRY_PENDING_SETTLEMENT from EXITING, nothing sent after the close | REQ-ACC-013, REQ-PRT-011, REQ-PRT-013 |
| 85 | `JOURNAL_COMMIT_HANGS` | A commit hangs without an error, with three commands waiting on it: an entry, a protective sell and the cancel of a resting target; then the hard stop is breached → HALTED by `journal_append_failures`; all three are withdrawn; the two creates end NOT_SENT; the target keeps its state and counts. The cancel of the target and the exit go through `emergency.log`, written by its own thread. The hung commit then completes → none of the three is released. A settings change that raises the risk per trade waits on the same commit → answered "not confirmed"; after the Resume it is in force only when the journal already held its record. Resume is refused while the commit hangs; after it, Resume passes through REPLAYING and RECONCILING, and the records of the file are in the journal, in the order made, before anything new is decided. Repeated with a commit that is stored although it returns an error → at the Resume the records that are there already are skipped, the others are inserted, and the commit does not fail. While the journal is down the entry fills further, a soft stop lowers the target and the owner cancels a target → each of the three goes through `emergency.log`; a higher target price waits. A crash between the latch and the refusal records → the latch holds after the restart. Repeated with the emergency writer hanging too → nothing is sent, the core goes on taking events, CRITICAL reaches the owner without the disk. Repeated with a restart before the refusal record is durable → UNKNOWN(`POSSIBLY_SENT`), never a second sell. Repeated with a start on broken storage → HALTED, no position shown, CRITICAL that says what Intellect cannot do; storage repaired and Resume → BOOTING and every step of 04 §6; READY never comes before the state and the shields are loaded | REQ-A-013, REQ-SAF-002, REQ-SAF-004, REQ-ALR-001 |
| 88 | `HARD_STOP_FROM_EVERY_PROTECTION_STATE` | The hard stop is breached in each state of the protection machine with quantity open and a policy that keeps the shields: OBLIGATED, PLACING, COVERED, GAP, REPLACING, OVERLAP_DETECTED, SLOW_RETRY, CANNOT_PLACE → the ladder starts in each; every sell that can still fill is confirmed dead first; with none, RUNG0 leaves in the same decision | REQ-PRT-007, REQ-PRT-011, REQ-PRT-018 |
| 89 | `OWNER_TAKES_OVER` | The owner sends a limit exit while rounds run → the ladder's order is dead before the owner's order is created, and the rounds end when the venue accepts it. That order is refused, rejected, cancelled, expires, then is filled while the entry fills further, each with quantity left → with a stop standing the next round starts; with none, protection places the target again. The hard stop is breached for the first time while the owner's order rests, and, repeated, while it still waits → the order is cancelled and dead, or never created, and the ladder runs. The owner's order is given while a breached stop stands → it replaces the rounds, CRITICAL at once and every 60 s, and the same stop does not cancel it; the price recovers and the stop is breached again → it is replaced. The engine restarts while it rests → nothing is sent beside it. The engine restarts while a flatten runs, under each policy → every order is looked up, the flatten is taken up again, no order is sent twice; with a limit exit ordered before the flatten found working → it is cancelled; with one ordered after it → it rests and the flatten is over; restarted in a later session → dropped with CRITICAL. The owner cancels the target, then a rung, then all orders → each position is USER_MANAGED with nothing placed, its exit ends, CRITICAL. "You manage" is set while the owner's order is being cancelled for a new price, and, repeated, the venue then cancels that order → nothing is placed, CRITICAL both times. "You manage" is set while the owner's order rests, that order is then filled, and the entry fills one more → CRITICAL at the takeover has said that nothing protects the position. The same on a manual trade without a target → CRITICAL when the entry fills again. "You manage" is set before the first fill, and, repeated, while the position is flat and the entry works → CRITICAL at once, and in the second case again when the entry fills. The owner cancels the own limit exit → the next round, or the target again. `orders.modify` on a rung → `ORDER_OF_RUNNING_EXIT`; on the own limit exit → cancelled, dead, and a new one at the new price. Under "You manage" the owner's limit exit rests and the entry fills one more → CRITICAL names 1; one more, after the owner acknowledged it → a new alert names 2; the policy goes back to SYSTEM_MANAGED → it closes | REQ-PRT-011, REQ-PRT-015 |
| 90 | `EXIT_HELD_BY_UNKNOWN_SELL` | The cancel of the target is not answered within `venue.{venue}.ack_timeout_ms` → UNKNOWN, CRITICAL `order.unknown`; the ladder is HELD with `MARKET_SELL_REFUSED_LIVE_SELL` and CRITICAL. The owner resolves the order off-platform → still held while the late-fill watch lasts. The venue then shows the order working → the resolution is void, the order is cancelled again. Repeated with a cancelled status that names 1 filled while the ledger has 0 → held until the execution is in the ledger, then the exit goes on for the quantity left. Repeated with a refused cancel and with an in-place change whose answer never comes. Repeated with a target reported cancelled that the venue then shows working, and with an execution of it that does not complete it → it counts at once, CRITICAL, it is cancelled again, and the sells never stay above the long | REQ-A-026, REQ-PRT-011, REQ-PRT-015 |
| 91 | `TRADING_CORE_STALLS` | The trading core stands still for longer than the critical limit of `engine_heartbeat_age`, with a position open and a stop breached → the watchdog latches HALTED and raises CRITICAL; no command leaves while the core stands. The core moves again → it finds the latch first, no entry is sent, and the exit goes on. Repeated with the watchdog standing still → the core raises the same HALT | REQ-SAF-001, REQ-SAF-002, REQ-SAF-003 |
| 92 | `EXIT_PATH_SEARCH` | A search over the built order, protection, ladder and trade-cycle machines: every event of 08 in every order, up to a declared number of states → every event in every reached state has exactly one row or a named reason to be ignored; the sells that can still fill never exceed the long; every state with quantity left has an order that works, a named next event, or CRITICAL raised; no state comes back to itself by the engine's own answers alone without a pause or CRITICAL; apart from the time that an answer of the venue takes, the net of 13 §6 never speaks first. Then a row is left out by an injected fault, so that a position is held and nothing sells it → the net raises CRITICAL `protection.gap` within 1 s of the critical limit, blocks the key and sends no order. The search includes two allocations on one contract, sales and sells at the broker, an order that comes back after its end, a refused re-check and the submit hold | REQ-A-026, REQ-PRT-011, REQ-PRT-015, REQ-SAF-004 |
| 93 | `OWNER_SELLS_AT_THE_BROKER` | The owner sells a part, then all, at the broker while a target rests, while an exit runs, and while the position is NONE for the engine → every engine sell above the long is cancelled at once with CRITICAL and followed until dead; the target stays only when it is within the long and no exit runs. The owner rests a sell at the broker for a part of the position → the exit and the target go out for the rest, and the engine never cancels it; for the whole position → the exit is HELD and protection waits with CRITICAL, and both go on when there is room. Two automated trades on one contract, one exits → the other one's target works on, and the sells together never pass the contract's long. The owner sells one at the broker while both are open → no allocation is reduced until the owner says which with `positions.assign_execution`, which changes that allocation and nothing else; while an exit is refused for the bound it is HELD with CRITICAL | REQ-PRT-011, REQ-PRT-015, REQ-PRT-017, REQ-PRT-018 |
| 94 | `PLAN_STAGE_BOUNDS_SIZE` | Paper account with equity $200,000, `risk.per_trade_risk_pct` 5.0, full-premium sizing on; the lane's plan WM235K opened with $5,000; SPX option at 4.00 → `qty_risk` 25, `qty_plan` 12, quantity 12, reservation $4,800. A second entry while those 12 are open → free plan capital $200, NO_TRADE `SIZE_BELOW_ONE_CONTRACT`, which names both quantities and the plan as what decided. Nothing open: after a gain of $1,200 → stage $6,150, quantity 15; then a loss of $700, before and after its posting → stage $5,000, quantity 12. A manual spread that names the plan lowers what is free and keeps its own quantity. An entry that a rail refuses on 25 is refused, although 12 would pass. The owner raises the working automated entry from 12 to 13 → refused `INTENT_TERMS_CHANGED`, and the order and its reservation stay at 12 | REQ-RSK-001, REQ-RSK-002, REQ-RSK-003, REQ-RSK-008, REQ-WM-003, REQ-WM-015 |
| 95 | `PLAN_CAPITAL_UNKNOWN_BLOCK` | One plan's paper book gets a drift by an injected fault, with one automated position open on it → its automated entries end NO_TRADE `PLAN_CAPITAL_UNKNOWN` with the cause, Dry Run entries in paper included; the open position keeps its protection and its exit; a manual order that names the plan goes through; entries on another plan and on the same plan in live go on; the safety state is DEGRADED with this scope; Go Live is refused; an update is not refused for it. A REPAIR posting without re-authentication is refused; with it the engine posts the drift with the opposite sign, the drift ends and entries go on. A REPAIR with no drift is refused `WEALTH_COMMAND_REFUSED`. The same block for a book that is not opened, and for a ladder that is missing or fails its check, while an ACTIVE strategy names the plan. A completed plan is not blocked | REQ-WM-015, REQ-SAF-003, REQ-DRY-010 |
| 96 | `PLAN_WEEK_COMPLETES_BY_POSTING` | A WM235K book opened with $20,000 → weeks 1 to 4 complete with the opening; week 5 in use, stage $11,739. A loss of $500 → stage $9,544; a withdrawal of $2,566 → stage $9,125; the week in use stays 5 each time. Several weeks and a Monday pass with no posting → nothing changes. A RESET starts again at week 1 | REQ-WM-003, REQ-WM-011, REQ-WM-013 |
| 97 | `PLAN_BOOKS_KEPT_APART` | One plan, used on a paper account, on two live accounts of two brokers and in Dry Run → a paper result moves only the paper book, a DRY trade moves none, and both live accounts post to the one live book, each posting with its environment and account; paper and DRY risk never count as in use in live. A manual trade with no plan posts nothing. The lane's plan is changed while a trade is open → that trade still posts to the plan stored on it | REQ-WM-003, REQ-WM-005, REQ-WM-015, REQ-SPR-010, REQ-A-029 |
| 98 | `PLAN_NOT_CONNECTED` | An engine whose plans are not connected yet → an automated paper entry is sized by the risk settings alone and its Decision says "plan not connected"; a live automated entry ends NO_TRADE `PLAN_CAPITAL_UNKNOWN`; the forward report says for each trade that no plan was connected. A build that has the plan step sizes no automated entry without a plan: it ends NO_TRADE with the cause `BOOK_NOT_OPENED` until the book is opened. Forty earlier paper trades name the plan; the book is opened with $5,000 → drift $0.00, stage $5,000. An opening or a RESET while a trade on the plan is not final → refused `TRADES_NOT_FINAL`, which names the trade. An entry that ended NOT_ACCEPTED holds up neither; one whose late-fill watch stands holds up both | REQ-RSK-002, REQ-WM-003, REQ-WM-015, REQ-RSH-007 |

### 3a. Second-review adversarial tests (2026-11-14)

Each is a planned test. Status stays NOT_TESTED until it runs in CI against engine code. The
last column is the milestone (27) from which it runs.

| Test | Scenario | Required result | Requirements | From |
|---|---|---|---|---|
| `R2-SELL-SUM` | Two distinct live SELL 200 orders against a 200 long, including on a venue whose adapter claims ATOMIC_AMEND | `executable_sell_qty` = 400; OVERLAP_DETECTED; quarantine; no further sell | REQ-PRT-015, REQ-PRT-018 | M1 |
| `R2-ENV-ISOLATION` | Same account text, contract and native exec ID in paper and live | Separate accounts, allocations and executions; no cross-book dedupe | REQ-A-029 | M1 |
| `R2-EXEC-ID-SCOPE` | Same native execution ID from two accounts and two brokers, then a correction on one | Each booked once; correction lineage kept on the right one | REQ-ACC-001, REQ-A-029 | M1 |
| `R2-IBKR-NATIVE-ID` | New connection `nextValidId`, crash, reconnect with a lower `nextValidId`, amend, open-order recovery, `permId` mapping | Native IDs never reused (pool restarts above the journaled maximum); UUID ↔ int ↔ permId mapping exact; no guessed lookup | REQ-A-028 | M2 |
| `R2-DECLARE-DEAD-LATEFILL` | Owner records an off-platform resolution, position snapshot matches, then a late execution arrives | Quarantine and risk kept in the watch; late fill applied once and protected; no duplicate entry or exit | REQ-A-026 | M1 |
| `R3-WATCH-HISTORY-ONLY` | Off-platform resolution, then execution history and open orders both show nothing for the order before expiry; later the order fills | Watch kept (T-FSM-169), risk still reserved and the key quarantined; the late fill is applied and protected once | REQ-A-026 | M1 |
| `R3-WATCH-TERMINAL-STATUS` | Venue's certified lookup returns the order CANCELLED with filled qty 30, ledger has 20 | Watch kept until the missing 10 are recovered from history; then released (T-FSM-162) | REQ-A-026 | M1 |
| `R3-WATCH-EXPIRY` | Contract expires with the watch open; post-expiry position equals ledger after the report window | Watch released (T-FSM-168); not before the window | REQ-A-026, REQ-ACC-013 | M1 |
| `R2-FIRST-FILL-SNAPSHOT-LAG` | BUY 200 confirmed, last broker snapshot (older than the fill) shows 0 | Protective SELL 200 handed off within budget; trace `bound_source=ledger, snapshot_stale`; no oversell | REQ-PRT-017 | M1 (hard acceptance) |
| `R2-LIVE-DRY-MANUAL` | Live, Auto Dry Run on, manual BUY | Route badge shows the live account in red; confirmation starts `REAL ORDER`; first order after a route change refused until confirmed | REQ-DRY-009, REQ-UI-050 | M1 (UI: now) |
| `R2-AUTO-SPREAD-OWNER-AWAY` | Uncovered short reported, already closed outside Intellect before 60 s | Fresh position shows flat → no BUY sent; alert resolved | REQ-SPR-013 | M4 |
| `R2-MID-VS-TRADE-BARS` | Live MID 5m bars plus vendor TRADE 5m history for one contract | Kept as two series; indicators and VOG read only one; TRADE bars do not count toward 200 | REQ-MD-006 | M1 |
| `R2-GATE-DEPENDENCY` | M0 starts with `DESIGN_FROZEN` typed and its task list approved, and nothing else | The M0 build runs; it holds no venue adapter, no order path and no trading logic (27 §3); a later milestone's code is not merged before the owner approved its task list (T-G-011) | REQ-G-011 | M0 |

Two rows of the 2026-11-14 list are gone with what they tested: the budget-grant expiry test
(ADR-0029; T-RSK-005 now proves that committed risk is never freed by a timeout) and the
feature-baseline mapping test (the baseline workbook is no longer part of the specification).

### 3b. Final regression coverage for the three areas the third review named

| Area | Scenarios and tests that must stay green in every milestone from M1 on |
|---|---|
| Late fills | 27 `FLAT_WITH_ENTRY_WORKING` (delayed cancel ack), 28 `FILL_AFTER_FINAL`, 29 `UNKNOWN_NOT_FOUND_THEN_FILLS`, `R2-DECLARE-DEAD-LATEFILL`, `R3-WATCH-HISTORY-ONLY`, `R3-WATCH-TERMINAL-STATUS`, `R3-WATCH-EXPIRY`, T-FSM-035 (fill before cancel confirm), T-FSM-138, T-FSM-161 |
| Assignment, exercise and settlement | 37, 38, 40, T-FSM-164 … 167, conformance row T-CONF-019 |
| Overlapping protective orders | 8 `CANCEL_REPLACE_FILL_RACE`, 26 `REPRICE_RACES`, `R2-SELL-SUM`, T-FSM-146 … 151, 158, 159, L-19 and L-20 fixtures |
| The exit path (ADR-0041) | 82 … 85 and 88 … 93, T-FSM-241 … 314 |

Scenarios 94 … 98 run from the milestone that connects the plans (M6 at the latest, 27); the part of
98 before the connection runs from M1.

### 3c. Alert regression suite

AT-01 … AT-36 are the acceptance suite of the alert work (M6, 17) and together prove
REQ-ALR-001 … REQ-ALR-008. They were adopted from the
review workbook, which is no longer in the tree, so the suite is written out here and this table
is its only copy. AT-11 (a 30 s Telegram stall never delays exits) and AT-17 also run with the
protection tests from M1. AT-02 (no financial module calls a message provider) is an
architecture test from M0. Two ids are retired and never reused: AT-05 (the text-message
channel) and AT-12 (a second user), both removed by ADR-0032. AT-23 and AT-36 were written for
an inbound provider callback; the engine has no inbound endpoint (REQ-SEC-002), so they test the
provider replies the engine polls for.

| ID | Test | Setup | Must hold | Layer |
|---|---|---|---|---|
| AT-01 | Template fact truth | Order submitted, then acknowledged, then filled, then closed | Only the template of that stage is sent; a fill is never stated before its execution | Unit |
| AT-02 | Single alert owner | Scan all execution and alert code for direct message transport | No financial module calls a message provider | Architecture test in CI |
| AT-03 | Telegram recipient isolation | Two recipients pair independent chats | Each chat receives only what its enrolment routes; nothing is mirrored to another chat | Integration, replay |
| AT-04 | Email verified destinations and bounce | Unverified address, bounce and unsubscribe | No send to an unverified, bounced or suppressed address | Provider fake |
| AT-06 | Durable in-app inbox | The UI's event stream is interrupted after a committed fill, then resyncs | Inbox history is complete after the resync | Integration, UI |
| AT-07 | Templates version and escaping | Missing typed field, injected HTML, two channels | The bad template is rejected; each channel's output is safely escaped | Property, unit |
| AT-08 | Template edit and preview | Preview, validate, Save & Apply, a rejected variant | The effective version is the applied one; a preview sends nothing | Browser test |
| AT-09 | Routing and consent | Different recipient, event and channel settings | Only permitted destinations are chosen | Property, integration |
| AT-10 | Critical alert during a scanner burst | 10,000 scanner events and one coverage-risk alert | The critical lane is not starved; queues stay bounded | Load, fault |
| AT-11 | A 30 s Telegram stall does not block exits | Partial buy and protection while the provider sleeps | Order-state hash and dispatch timing are unaffected | Fault, replay |
| AT-13 | Truthful delivery states | The provider accepted the message and sent no delivery receipt | Status SENT_TO_PROVIDER; nothing says the message was delivered | Integration |
| AT-14 | Dedup and distinct fills | A duplicate source event; two different execution ids | The exact duplicate is suppressed; each genuine fill is alerted | Property, replay |
| AT-15 | Scanner limits and digest | A thousand signal fires from one scanner | Throttled by policy; counts visible; the critical lane is not starved | Load, UI |
| AT-16 | Shield messaging truth | A shield requests an exit and the broker rejects it | The message never says exited or filled; it says action is required | Replay |
| AT-17 | Partials accounting and message | BUY 1000, fill 200, then 300 | Cumulative and remaining values are correct on each event | Replay |
| AT-18 | Close correction notification | Trade final, then a fee or execution correction | A new version with the difference; the original receipt is unchanged | Replay |
| AT-19 | Wealth plan milestone accuracy | Five plans; one trade with a fee correction | The right plan and environment are named; the milestone comes from ledger postings | Replay, property |
| AT-20 | Unknown submit and broker disconnect | Timeout after send, with open exposure | Status unknown, escalation; no blind retry | Fault, replay |
| AT-21 | Config change mid-send | Routing or a template changes while a message is queued | The queued message keeps the version it was created under; a revoked destination is checked before the send | Concurrency |
| AT-22 | Quiet hours and DST | Midnight across both daylight-saving changes | The time zone is correct; a critical alert overrides quiet hours only where the owner allowed it | Clock, property |
| AT-23 | Forged or replayed provider reply | A polled Telegram update with an unknown, expired or already used pairing token; an old update replayed | Rejected, audited, no data changed | Security |
| AT-24 | Privacy masking | A message to an external channel and to a receive-only recipient | Account number masked; no secret or token in any message | Security, unit |
| AT-25 | Dead letter and recovery | The provider rate-limits, then rejects permanently | Bounded retries, then FAILED_PERMANENT, visible to the owner | Provider fake |
| AT-26 | Alerts section navigation | Template, enrolment, routing and timeline tabs | Every interaction works on contract fixtures; no network request | Browser test |
| AT-27 | Malformed UTF-8 and locale fallback | Unknown locale, invalid placeholders | Safe fallback, no injection | Property, unit |
| AT-28 | Escalation to verified recipients only | A critical alert is not acknowledged; an unverified recipient is configured | The escalation reaches verified recipients only | Security, integration |
| AT-29 | Crash before notification enqueue | Domain event committed, dispatcher stopped | Replay rebuilds the alert intent; no trading change | Crash, replay |
| AT-30 | Crash after provider send, before the reply | The provider sent the message; the client timed out | A duplicate may reach the channel; the attempt is visible and reconciled; nothing claims exactly-once delivery | Crash, fault |
| AT-31 | Every provider down | Protection running during a one-hour outage of Telegram and email | No core stall; backlog, retries and alert health are auditable | Soak, fault |
| AT-32 | Enrolment revoked before a retry | The owner revokes a Telegram chat during backoff | No later send; the decision is audited | Concurrency, security |
| AT-33 | Provider latency histograms | Slow email, fast Telegram | Local time and provider time are separate metrics; each p99 is labelled correctly | Benchmark |
| AT-34 | Paper and live delivery isolation | A paper event; a recipient enrolled for live only | Every message names its environment; nothing is routed across environments | Property, UI |
| AT-35 | Critical alert with a missing provider | A critical alert while its provider is not configured | The failed intent and the alert health are persisted; a shield is never blocked | Unit, fault |
| AT-36 | An inbound message never commands a trade | A paired chat sends text shaped like a command; a crafted provider reply | Only pairing and delivery records can change; no broker action results | Security, integration |

### 3d. Removed

The global-market design tests that stood here were removed with the seams they tested
(ADR-0032). The section number is not reused.

### 3e. Scanner and Strategy Studio acceptance tests (REQ-STU-018, ADR-0033)

Every test runs against the Rust engine on the simulator, with Preview on the replay engine
(ADR-0028); none runs on a stand-in. They exist from M1 (27), when definitions, the four states
and the plan swap are built. A test is NOT_TESTED until it has run in CI.

T-STU ids are running numbers and are never reused. Removed with the machinery they tested
(ADR-0033): T-STU-017, 019, 023, 039, 040, 041, 044, 045, 046 and 048.

| ID | Proves | Requirement |
|---|---|---|
| T-STU-001 | A new id is unique, immutable and never reused, including after an archive, across restarts and a duplicated create command | REQ-STU-001 |
| T-STU-002 | Create, duplicate, rename, edit, validate, preview, apply, pause, resume, archive and restore work through the UI contract (19) alone, with no restart and no database edit | REQ-STU-002 |
| T-STU-003 | Every catalogue primitive's parameters reject out-of-bounds values with `RULE_PARAMETER_INVALID`; the builder form is generated from the catalogue and cannot produce an invalid value | REQ-STU-003 |
| T-STU-004 | A definition naming a primitive absent from the catalogue is refused with `RULE_UNSUPPORTED` and never reinterpreted | REQ-STU-003 |
| T-STU-005 | A group nested beyond `studio.max_group_depth` or a scanner beyond `studio.max_conditions_per_scanner` is refused at validation | REQ-STU-003, REQ-STU-014 |
| T-STU-006 | Evaluation reads completed bars only; fewer than `warmup_bars` gives SKIP, never PASS; the same bars always give the same result (golden) | REQ-STU-004 |
| T-STU-007 | Group order is deterministic and short-circuits; every evaluated and every skipped condition appears in the Decision | REQ-STU-004 |
| T-STU-008 | A strategy stores explicit ScannerIds in its definition version; the stored list never changes when a scanner is later created or renamed | REQ-STU-005 |
| T-STU-009 | Renaming a scanner leaves every strategy version's scanner list and the active plan unchanged | REQ-STU-005, REQ-STU-015 |
| T-STU-010 | A strategy with an empty scanner list evaluates nothing and creates no proposal | REQ-STU-005 |
| T-STU-011 | Validate names the failing path and evidence; an invalid or unsupported definition is rejected with a named reason; Apply without a matching Preview is refused `PREVIEW_REQUIRED` | REQ-STU-006 |
| T-STU-012 | Preview runs the draft read-only on recorded bars: it places no order, sends no message, changes no subscription and writes no ledger or journal record other than its own audit entry | REQ-STU-006 |
| T-STU-013 | The evaluation plan swaps atomically: under concurrent evaluation no plan mixes old and new members (model-checked) | REQ-STU-007 |
| T-STU-014 | A TradeProposal from a paused or archived strategy or scanner, or from a version that is not ACTIVE in the plan held when it arrives, is refused before any order record exists | REQ-STU-007 |
| T-STU-015 | After a scanner is archived the derived job set holds no job for it, a queued proposal from it is refused and its cooldown is gone | REQ-STU-008 |
| T-STU-016 | A subscription needed by two definitions stays in the derived set after the first is archived and leaves it after the second; the sets in use equal the derived sets exactly | REQ-STU-008 |
| T-STU-018 | Archiving a strategy with 200 open contracts keeps their Shield, target, stop ladder, ConfigReceipt and ledger behaviour identical to a run without the archive (replay equality) | REQ-STU-009 |
| T-STU-020 | An archived definition is not active after restart, journal replay, crash recovery, rollback, import or an app update | REQ-STU-010 |
| T-STU-021 | **Restore.** Restore is an explicit command that creates a new DRAFT, which must pass validate, preview and apply again; an archived definition cannot be applied or resumed directly (`DEFINITION_ARCHIVED`); a restored strategy version starts without a live approval (16 §8) | REQ-STU-010 |
| T-STU-022 | After an archive no trade, execution, decision, receipt, ledger line or audit record is changed or removed; an archived definition is readable at every version a record references | REQ-STU-011 |
| T-STU-024 | **Derived sets unchanged.** After 200 create-apply-archive cycles the job and subscription sets derived from the plan equal the baseline, after each cycle and at the end; no id repeats | REQ-STU-008, REQ-STU-018 |
| T-STU-025 | Before an archive the inspection lists what the engine reports as affected: strategies, alert routes, open trades and working orders | REQ-STU-012 |
| T-STU-026 | The engine judges an archive on the state it holds when the command is applied, never on what the UI showed: a referrer gained since the dialog opened refuses it with the current list; a changed count of open trades alone does **not** refuse it | REQ-STU-012 |
| T-STU-027 | At boot each definition's lifecycle state in the projection equals the last lifecycle event in the journal; a tampered row is corrected from the journal and reported; every `body_hash` is recomputed | REQ-STU-010 |
| T-STU-028 | The invariant `studio_plan_mismatch` (20) fires when the active plan holds a definition version that is not ACTIVE, or when the job and subscription sets in use differ from the sets derived from the active plan and the open trades (12 §9.8), and blocks that strategy's entries | REQ-STU-007, REQ-STU-008 |
| T-STU-029 | Activation is refused with `SLOT_CAPACITY_EXCEEDED` and the numbers when the active plan would need more market-data subscriptions than the provider's certified capacity (31); archived definitions do not count | REQ-STU-014 |
| T-STU-030 | Duplicate copies the body only: new id, state DRAFT, no shared cooldown, history or runtime state | REQ-STU-015 |
| T-STU-031 | The UI evaluates no rule and holds no lifecycle authority: the lint of REQ-UI-056 finds none in `ui/`, and a UI-only test cannot make a paused strategy trade | REQ-STU-016 |
| T-STU-032 | A starter template can be edited, paused and archived; the change survives a restart, and an app update does not re-add or overwrite it | REQ-STU-017 |
| T-STU-033 | Twenty rapid commands in one second serialize; stale-version commands are refused; the final plan equals the last accepted command; every version is in the audit history | REQ-STU-007 |
| T-STU-034 | A crash at every step of an archive (after the journal commit, before the plan swap, after it), restarted twice, ends in the same final state | REQ-STU-008, REQ-STU-010 |
| T-STU-035 | **Versions are immutable.** Editing strategy X writes version n+1; version n, its scanner list and every ConfigReceipt naming it are unchanged; an update of a stored version is refused; a restart and a replay rebuild the same versions; the UI diff matches | REQ-STU-001, REQ-STU-011 |
| T-STU-036 | A config rollback or import leaves an archived definition ARCHIVED and edits no stored version; a strategy version it would restore that names an ARCHIVED scanner is refused `DEFINITION_ARCHIVED` with the list (12 §9.7) | REQ-STU-010, REQ-CFG-003 |
| T-STU-037 | A historical trade still shows, from its ConfigReceipt and the version it entered under, every scanner it used, after those scanners and the strategy are archived and after a restart | REQ-STU-011 |
| T-STU-038 | A signal evaluated before a pause or an archive whose TradeProposal arrives after it is refused: `SCANNER_NOT_ACTIVE` when its scanner was paused while the strategy stays ACTIVE, `STRATEGY_NOT_ACTIVE` when the strategy version is no longer ACTIVE; both carry scanner id and version and leave a SUPPRESSED Decision | REQ-STU-007 |
| T-STU-042 | A fill arriving on a cancel-pending or LATE_FILL_WATCH entry after the archive is booked and protected under its own decision's ConfigReceipt; the strategy stays ARCHIVED and shows the open trade; an UNKNOWN entry order is resolved only by venue lookup or a recorded owner resolution, never by a timer | REQ-STU-009, REQ-A-026 |
| T-STU-043 | **Plan before proposals.** Killed after a lifecycle event is journaled and before the plan is swapped, restarted twice: the trading core holds the plan rebuilt from the journal before it accepts any proposal; no entry of a deactivated version is approved | REQ-STU-007, REQ-STU-010 |
| T-STU-047 | **Open trades keep their data.** After its strategy is archived, an open trade's contract keeps its quotes, history and Shield evaluation until the trade closes | REQ-STU-009, REQ-PRT-009 |
| T-STU-049 | **Archive.** One command moves an ACTIVE, PAUSED or DRAFT definition to ARCHIVED; it leaves the evaluation plan in the same swap; it stays listed as archived, read-only, with every version readable; nothing is purged | REQ-STU-002, REQ-STU-008, REQ-STU-011 |
| T-STU-050 | **Shared scanner.** Archiving a scanner that an ACTIVE or PAUSED strategy references is refused `DEFINITION_REFERENCED` with the list; nothing changes; no new strategy version is written; the archive succeeds once no such strategy references it | REQ-STU-008 |

Failure of any of these means something of an archived definition kept running, a record was
changed, or an entry slipped past a pause or an archive. It is fixed in the engine, never worked
around in the UI.

### 3f. Trade study and Options page tests

The T-STUDY tests prove REQ-UI-054. The T-INTEL tests prove REQ-UI-055 and REQ-MD-010;
T-INTEL-009 also proves REQ-MD-018.

| ID | Proves | Passes when |
|---|---|---|
| T-STUDY-001 | **Trade study is computed, not stored.** Opening a study of a trade inside market.db's retention writes nothing; the response's lines equal the indicator library applied to the raw bars; `trade_windows` holds raw bars only | A study writes no row; the stored window decodes to the same raw bars the market store holds; no indicator value is in any table |
| T-STUDY-002 | **Window survives retention.** After the market store drops a trade's bars, its study still opens from `trade_windows` and draws the same candles, lines and fills as before | Identical response before and after the drop; a trade with no window says the bars are not kept |
| T-STUDY-003 | **Fills are exact.** Each fill is drawn at its own time inside its bar and at its own price, and the instrument price shown is the price at that fill | Fill x lies inside the bar that contains its time; two fills in one bar do not share a position |
| T-INTEL-001 | **Expected move is the stated formula.** For every watched instrument the expected move equals `spot × ATM IV × √(minutes left ÷ (365 × 1440))`, its range is centred on the spot, and ATM IV is the mean of the Δ50 call and put IV | The stored figures equal a recomputation from the chain; the range is symmetric about the spot |
| T-INTEL-002 | **Put/call and flow use Δ10–70 only.** Strikes outside the band add nothing to either premium; the ratio is puts over calls | Adding a Δ05 strike changes no figure |
| T-INTEL-003 | **Gamma walls sit on the right side of the spot.** The call wall is the largest call GEX at or above the spot, the put wall the largest put GEX at or below it, and the regime follows the sign of net GEX | Wall strikes and regime match a recomputation |
| T-INTEL-004 | **Moxy aggregate is Moxy of the summed bars of COMPLETE strikes.** Calls and puts apart, Δ10–70, today's session only; a strike with short, holed or stale history is left out and counted; fewer than four complete strikes on a side gives no aggregate and the page says it is warming | The series equals the indicator library applied to the summed bars |
| T-INTEL-005 | **The signal is the stated vote.** Two more up than down is BULL, two more down than up is BEAR, otherwise NEUTRAL; fewer than three voters says it cannot tell; price and gamma never vote | Table of vote cases passes |
| T-INTEL-009 | **History state is recomputed from stored bars.** A contract is COMPLETE only with the minimum bars, history over the ten-session window (or to its listing time), no hole inside a session and a current newest bar; one listed late is named and left out of readiness | Table of states passes; no bar is invented |
| T-INTEL-006 | **Unknown is not zero.** With too little history, HV20 shows the sessions used, IV rank is unknown with a reason, and a card with no figure shows "—" | No unknown figure renders as 0 |
| T-INTEL-007 | **Stale keeps the last figures.** A failed refresh keeps the last snapshot, marks the feed STALE and says the figures may be old; a first failure says the data is unavailable | Browser test |
| T-INTEL-008 | **The page has no order control and shows the same readiness as the Dashboard.** The option data quality figures equal the Dashboard strip's for the same instrument | No button on the page sends a command; the figures are equal |

## 4. Test ids

**Rule.** A test id mirrors its requirement id: REQ-RSK-002 is proven by T-RSK-002, in the
area of the requirement (`T-G`, `T-A`, `T-RSK`, `T-SAF`, `T-ACC`, `T-MD`, `T-SIG`, `T-PRT`,
`T-SPR`, `T-WM`, `T-DRY`, `T-ALR`, `T-CFG`, `T-RSH`, `T-SEC`, `T-REL`, `T-UI`, `T-PERF`,
`T-TEST`). A requirement may have further tests: a scenario, a conformance row or a suite names
the requirements it covers. A retired requirement has no test, and a test never cites one.

**Running numbers.** These ranges do not mirror a requirement. They keep their numbers and are
never reused:

| Range | One per | Defined in |
|---|---|---|
| `T-FSM-nnn` | Transition row | 08 |
| `T-API-nnn` | Operation of the UI contract (its contract test, REQ-API-002) | 19 |
| `T-A-030 … T-A-037` | Crash-matrix row and its restart cases | ADR-0011, 04 §5 |
| `T-A-038 … T-A-041` | ContractId test | 05 §1 |
| `T-A-042 … T-A-046` | Storage check | 10 |
| `T-PRT-019 … T-PRT-021` | Further replace-race case of scenario `REPRICE_RACES` | ADR-0012 |
| `T-STU-nnn` | Studio acceptance test | §3e |
| `T-STUDY-nnn`, `T-INTEL-nnn` | Trade study and Options page test | §3f |
| `T-CONF-nnn` | Capability row (001 … 020 and 031 … 033 execution, 021 … 030 market data) | §2 |
| `T-L-nnn` | Lesson row | 17b §1 |
| `AT-nn` | Alert test | §3c |
| `R2-…`, `R3-…` | Adversarial test | §3a |

**Where the mirror id is taken.** Three areas hold running numbers that a mirror id would
collide with, so their requirement tests are named apart:

| Requirement | Its test | Why |
|---|---|---|
| REQ-A-030, REQ-A-031, REQ-A-032 | `T-AREQ-030`, `T-AREQ-031`, `T-AREQ-032` | T-A-030 … T-A-046 are running numbers |
| REQ-API-001 … REQ-API-010 | `T-APIREQ-001` … `T-APIREQ-010` | T-API ids number the operations of 19 |
| The STU requirements | The T-STU ids of §3e, by the Requirement column | T-STU ids are running numbers |

## 5. Requirement tests defined here

The tests of the risk authority, the safety states, research and evidence are listed here with
the spec that states each in full. The other rows are the tests of requirements that have no
test table in their own spec. "From" is the milestone (27) that builds the feature.

| Test | Requirement | Proves | From |
|---|---|---|---|
| T-G-010 | REQ-G-010 | The registry holds exactly SPX, SPY and QQQ as tradeable and the VIX as analytics-only; a venue, instrument or option class outside the closed sets is refused `OUT_OF_SCOPE`; no order can name the VIX | M0 (types), M1 |
| T-G-011 | REQ-G-011 | The start gates hold: `R2-GATE-DEPENDENCY` (§3a) | M0 |
| T-AREQ-030 | REQ-A-030 | Option-series records are append-only and versioned; every order, execution and trade stores the series version it was created under; a deliverable adjustment is a new option class; a series change that alters settlement, multiplier or deliverable while exposure is open is refused | M1 |
| T-AREQ-031 | REQ-A-031 | Each adapter declares its capabilities, permissions, authentication needs, pacing limits and order semantics; an action the declaration does not support is refused with a reason before routing and is never emulated; changing the declaration changes the outcome with no change in `trading` | M2 |
| T-AREQ-032 | REQ-A-032 | Every time-of-day rule names its IANA zone: a rule saved without one is rejected; a 09:35 window in one zone is never converted silently to another; session rules give the right instants across both daylight-saving changes, and offset rules (`open+5m`) follow an early close | M1 |
| T-RSK-001 | REQ-RSK-001 | Proposal → intent → order: an intent whose terms differ from its proposal is refused `INTENT_TERMS_CHANGED`; the account cannot be called without an ApprovedIntent (30 §8) | M1 |
| T-RSK-002 | REQ-RSK-002 | Property: for every capital, fraction, price, multiplier and stop, quantity × loss per unit never exceeds the risk budget; a strategy can lower the fraction and never raise it; for every stage capital and every amount in use the quantity is the smaller of the risk quantity and the plan quantity, and an entry refused on the risk quantity is refused with every plan (30 §8) | M1, the plan part M6 |
| T-RSK-003 | REQ-RSK-003 | Property: rounding is down; below one contract is NO_TRADE, and its evidence names both quantities and which one decided; a move of more than one tick voids the intent (30 §8) | M1 |
| T-RSK-004 | REQ-RSK-004 | Property: cost never exceeds the cost bound or buying power; each refusal carries its evidence; a change that adds exposure to a manual entry or a spread is judged for the new total before it is sent, on an automated entry more quantity or a higher limit, each by itself, is refused with `INTENT_TERMS_CHANGED`, and a refused change leaves the order and its reservation as they were (30 §5, §8) | M1 |
| T-RSK-005 | REQ-RSK-005 | Replay of a losing streak: committed risk never exceeds risk capital; reservations survive a restart; nothing is freed on a timeout; no approval on a stale broker summary (30 §8) | M1 |
| T-RSK-006 | REQ-RSK-006 | An expired intent is refused; the account can refuse an intent and cannot alter a term (30 §8) | M1 |
| T-RSK-007 | REQ-RSK-007 | A manual quantity that breaks a rail is refused, never resized (30 §8) | M1 |
| T-RSK-008 | REQ-RSK-008 | After any sequence of wins and losses the risk settings are unchanged; a limit rises only by the re-authenticated owner command; on all five ladders no loss, withdrawal or negative correction raises the stage capital (30 §8) | M1, the ladders M6 |
| T-SAF-001 | REQ-SAF-001 | One test per cell of the permitted-actions table in 16 §7; the platform is in exactly one safety state at every journal position | M1, the wealth rows M6 |
| T-SAF-002 | REQ-SAF-002 | HALTED latches after the condition recovers and across a restart; Resume needs re-authentication and is refused while any HALT condition is unhealthy (scenario `HALT_LATCHED_RESUME`) | M1 |
| T-SAF-003 | REQ-SAF-003 | Each cause in the block table of 16 §7 blocks new exposure in its stated scope and no wider, with its reason code; outside the scope the platform behaves as NORMAL | M1, the wealth rows M6 |
| T-SAF-004 | REQ-SAF-004 | A sell within the attributable long, a buy that closes an attributable short spread leg and the cancel of an entry order succeed in every safety state and every Dry Run setting | M1 |
| T-SAF-005 | REQ-SAF-005 | Property: an order acknowledgement changes no position, lot, protection obligation, P&L or receipt; only an execution identified by ExecKey does | M1 |
| T-MD-024 | REQ-MD-024 | With a provider's terms not recorded as verified in 31, nothing of that provider is written to `recordings/` and the Dashboard says so; once recorded, the recorder writes | M2 |
| T-MD-025 | REQ-MD-025 | For every time frame the stored retention of underlying and VIX bars is at least the longest history that a catalogue condition or a figure of 11 §4 needs on it; a catalogue entry with a longer `warmup_bars` lengthens the retention with no other change, and so does a figure that needs more; a condition with the longest warm-up on the daily frame warms up from stored bars; with a catalogue whose conditions need fewer daily bars than HV20, the store still holds the 21 daily closes HV20 reads; option bars keep their own retention | M1 |
| T-A-007 | REQ-A-007 | On the write connection an insert that would replace a journal row is refused, through each of the table's unique keys (10 §1) | M1 |
| T-A-017 | REQ-A-017 | A resend returns the original answer and has no second effect; when the journal row of a key cannot be read, the command is not run and HALT `database_integrity` follows; when the lookup itself fails a flatten runs, and sent twice it never sells more than is held; when the row is found and damaged the same flatten is not run again, and one with a new key is (10 §4) | M1 |
| T-REL-012 | REQ-REL-012 | Migrations are forward-only and run only after a successful backup; an `intellect.db` of a newer build is refused with no schema and no row changed; a newer `market.db` is set aside and refilled, and the engine starts (10 §10) | M1 |
| T-SIG-018 | REQ-SIG-018 | A session with no qualifying setup ends with no trade; after a FAIL nothing is evaluated again with looser values; every configured condition, filter, window and threshold is unchanged at the end of the run; a rule changes only through a version the owner applied | M1 |
| T-WM-015 | REQ-WM-015 | `trading::wealth` returns no quantity, approval or block; `trading::risk` imports from it only the type of the stage capital, and `trading::signal` and `trading::account` do not import it (06 L19); one proposal judged on one account state under each of the five plans and under none gives the same risk quantity and the same rail results, and never a quantity above the risk quantity; a changed projection, journey state, week grade or unreached milestone changes no Decision; a Decision that was judged without a plan says so (scenarios 94, 95 and 98) | M1 (imports), M6 |
| T-WM-016 | REQ-WM-016 | The ladder is labelled hypothetical; the projection is computed from the owner's closed trades with its sample size and includes losing weeks; below `wealth.projection_min_trades` the page shows "not enough trades" and no number | M6 |
| T-CFG-003 | REQ-CFG-003 | One draft with edits in two sections makes exactly one version; a draft with one invalid value makes none and applies no value of it; a draft that carries `mode.environment` or a `mode.dry_run.*` field is refused `CONFIG_VALIDATION_FAILED` and makes none; a draft or a rollback that changes nothing makes none; a draft is named by the hash of its content, and an apply that names a replaced or dropped draft is refused `UNKNOWN_ID`; a rollback makes one new version; an outcome of an earlier apply that arrives after a newer one was sent is not shown as the newer one's (scenarios 20 and 81, T-FSM-103, T-FSM-106) | M0 (one field), M1 |
| T-CFG-004 | REQ-CFG-004 | Per class: a `HOT` or `NEXT_TRADE` value is in force from the version's committed record and not before; a `NEXT_FLAT` or `RESTART` value waits with both values kept and published; no new exposure in the field's scope is approved while a `NEXT_FLAT` value takes effect; a waiting value survives a restart; `ConfigFieldsActivated` is journaled when it takes effect; a later version replaces a waiting value and its record says so; a rollback's fields take effect by class (scenario 80, T-FSM-235 … T-FSM-239) | M1 |
| T-CFG-009 | REQ-CFG-009 | The receipt is in the record of the entry decision; its resolved values are the values in force at that decision and not the body of the version it names; it names every field that was waiting then (scenarios 46 and 80) | M1 |
| T-RSH-001 | REQ-RSH-001 | Each row of the one fill model: no fill on an unqualified quote, never at the mid, never more than the displayed size, latency respected; backtest, replay, Dry Run and simulated manual orders use the same model (33 §8) | M1 |
| T-RSH-002 | REQ-RSH-002 | The recorder writes every scanned contract, the underlying and the VIX for a session; a replay of the file reproduces the quotes in order (33 §8) | M2 |
| T-RSH-003 | REQ-RSH-003 | A study reproduces its results exactly from its commit, checksums and settings, through the same engine code as live trading (33 §8) | M3 |
| T-RSH-004 | REQ-RSH-004 | The backtest refuses a study whose hypothesis is not in the registry with a split and pass criteria; every run is recorded, pass or fail (32 §8) | M3 |
| T-RSH-005 | REQ-RSH-005 | A report without a variant count, without separate out-of-sample figures or with fees below the fee schedule fails validation (32 §8) | M3 |
| T-RSH-006 | REQ-RSH-006 | Without a journaled, re-authenticated approval a version runs in Dry Run only and a live entry is refused `STRATEGY_NOT_LIVE_APPROVED`; an edit makes a new, unapproved version; a withdrawal takes effect at once and open trades continue (16 §8, scenario `STRATEGY_NOT_LIVE_APPROVED_DRY_ONLY`) | M3 |
| T-RSH-007 | REQ-RSH-007 | The forward report is generated from the journal and matches the trades in it, says for each trade whether a wealth plan was connected and counts the Decisions in which the plan's quantity was zero; approval is refused below `research.forward_min_sessions` or `research.forward_min_trades` (32 §8) | M3 |
| T-RSH-008 | REQ-RSH-008 | No report or screen text states or implies an expected or guaranteed profit; every result shows its sample size and uncertainty (32 §8) | M3 |
| T-APIREQ-010 | REQ-API-010 | The desktop shell and the headless binary serve the same generated contract: one contract test suite passes on both; neither holds business logic (dependency test) | M0 |
| T-REL-015 | REQ-REL-015 | The installer smoke test on each of the three targets (25 §4) | M0 |
| T-REL-016 | REQ-REL-016 | A second start on the same data directory starts no engine, opens no database and brings the running window to the front | M0 |
| T-UI-056 | REQ-UI-056 | The lint fails on a planted rule evaluation, sizing, ledger, protection or fill computation under `ui/`, and passes on the tree | M1 |
| T-UI-057 | REQ-UI-057 | Browser tests run on contract fixtures recorded from the Rust engine; the provider that replays them imports no logic (dependency test) | M1 |
| T-UI-058 | REQ-UI-058 | The top bar shows nothing extra in NORMAL, `DEGRADED` with its scope and reason, and `HALTED` with the cause and a Resume control that asks for re-authentication | M1 |
| T-UI-059 | REQ-UI-059 | The Studio shows for every strategy version whether it is approved for live entries and labels one without approval `DRY RUN ONLY`; the approval dialog lists the registered study, the out-of-sample report and the forward report | M3 |
| T-TEST-003 | REQ-TEST-003 | Every golden vector records its provenance; CI rejects a vector with none or with provenance V1 | M1 |
| T-TEST-013 | REQ-TEST-013 | The truth-table suite of layer 5; a mutation that flips any comparison fails it | M1 |
| T-TEST-014 | REQ-TEST-014 | One session: identical decisions, trades and P&L through backtest, replay and Dry Run, when the three are given the same equity and no wealth plan lowers a size or refuses an entry; the values of the plan step are left out of the comparison (33 §8) | M1 |
