# 26 — Testing

Regression safety is designed in: every rule in this spec has a planned test ID, every V1
incident is a replay fixture, and the engine is deterministic so any recorded session can be
replayed bit-for-bit.

## 1. Layers

| # | Layer | What it proves | Tooling | Requirement |
|---|---|---|---|---|
| 1 | Unit | Every FSM transition (T-FSM-001…133), shield rule, ladder step, tick rounding, posting rule | `cargo test` | REQ-TEST-001 |
| 2 | Property | Balanced ledger; no oversell; ≤ 1 protective order per ExposureKey; duplicate fill has no effect; ≤ 1 trade per signal; spread leg conservation; deterministic replay | `proptest` (engine), fast-check (mock) | REQ-TEST-002 |
| 3 | Golden | Indicators, VOG decisions and sizer results equal values captured from V1 on recorded SPX and ES bars | `insta` | REQ-TEST-003 |
| 4 | Replay | Recorded sessions and every 17b lesson fixture produce the expected journal | replay harness | REQ-TEST-004 |
| 5 | Venue conformance | Place, amend, cancel, combo, partial fill, reject, disconnect, unknown order — per venue, per order type | adapter suites against paper accounts and recorded sessions | REQ-TEST-005 |
| 6 | Fault injection | Power loss at every row of the ADR-0011 crash matrix (after enqueue, after append before flush, after flush before send, after send before ack), restart twice, disk full, venue disconnect mid-replace, feed stall, alert provider down | fault harness with a power-cut block device | REQ-TEST-006 |
| 7 | Performance | Internal budgets in 03-latency; no hot-path allocation | `criterion`, allocation-counting allocator, HDR | REQ-PERF-006, REQ-PERF-008 |
| 8 | UI | Components, every control, every scenario, visual baselines 1440/1280 px, axe, render budget, network guard | Vitest, RTL, Playwright | REQ-TEST-010 |
| 9 | Shadow | V2 beside V1 on the same market data; decision diff within tolerance | shadow runner | REQ-TEST-008 |

Rules: no skipped or quarantined tests (REQ-TEST-007); a confirmed defect adds a permanent
test before its fix merges; a failing golden value is investigated, never re-blessed to make
CI green.

## 2. Venue conformance matrix

Status per cell: CERTIFIED, LIMITED (with stated policy), UNSUPPORTED, NOT_TESTED. Every cell
starts NOT_TESTED; a cell changes only with official API documentation **and** paper-account
evidence stored with the test run (REQ-TEST-005, review H08). The earlier "UNSUPPORTED
(place-then-cancel)" cells were assumptions and are withdrawn.

| Capability | IBKR | Tastytrade | Schwab | Tradier |
|---|---|---|---|---|
| LMT buy / sell | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |
| MKT sell | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |
| `replace_mode` = ATOMIC_AMEND | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |
| `replace_mode` = BROKER_CANCEL_REPLACE | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |
| Cancel, with terminal confirmation | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |
| Native combo (vertical, IC) and leg mapping | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |
| Partial fill events | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |
| Client order ID accepted and echoed | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |
| Client order ID lookup is authoritative (includes closed and cancelled orders of the session) | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |
| Execution history recovery (window, completeness) | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |
| Execution corrections and busts | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |
| Late fill after cancel confirm | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |
| Commission reports | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |
| Option contract mapping (every class in 05 §1) | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |
| Startup authentication and re-authentication | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |
| Reconnect + resync | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |
| Native OCO / broker-side stop | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |
| Auto-buyback prerequisites (single-leg buy-to-close on a spread leg, fresh position query after fill) | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |
| Expiration: exercise, assignment and cash-settlement reporting | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |

Data venues are certified separately: DXFeed direct (without Tastytrade), DXFeed via
Tastytrade, IBKR market data — per instrument, for quote side timestamps, epoch on reconnect,
Greeks and history (REQ-MD-014, REQ-MD-016).

Certification order per venue: **SPX → SPY → ES → NQ → QQQ → IWM** (REQ-TEST-009).

## 3. Scenario catalogue (Phase 1 mock and Phase 2 replay)

Built SPX first, then repeated for SPY, ES, NQ, QQQ and IWM (REQ-MOCK-005).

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
| 14 | `DRY_RUN_PIPELINE` | Dry Run on: full pipeline, SimBroker fill, 🧪 DRY book, no wealth posting | REQ-DRY-003, REQ-DRY-004 |
| 15 | `DRY_RUN_MANUAL_BYPASS` | Dry Run on: manual order still goes to the (mock) broker | REQ-DRY-005 |
| 16 | `DRY_RUN_PROTECTS_REAL_EXPOSURE` | Dry Run on with a real position: protection still placed | REQ-DRY-005 |
| 17 | `STALE_FEED_BLOCKS_ENTRY` | Feed stale 15 s → entries blocked on that instrument, exits continue | REQ-MD-002 |
| 18 | `BROKER_DISCONNECT_WITH_OPEN_ORDER` | Venue DOWN with working order; reconnect → SYNCING → sweep → READY | REQ-PRT-014 |
| 19 | `INSTRUMENT_SWITCH_PINNED_PROTECTION` | Switch SPX → SPY with open SPX position: 409, confirm, SPX protection unchanged | REQ-MD-012 |
| 20 | `CONFIG_APPLY_REJECT_ROLLBACK` | Invalid hard stop rejected; valid one applied; rollback restores; open trade keeps its version | REQ-CFG-003, REQ-CFG-005 |
| 21 | `WEALTH_5_PLAN_PROGRESSION` | Each plan advances weeks only through postings | REQ-WM-002 |
| 22 | `LATE_FEE_CORRECTION_REVISED` | Fee correction → receipt REVISED v2; wealth corrected once | REQ-ACC-005, REQ-WM-006 |
| 23 | `ALERT_TELEGRAM_FAIL_RETRY` | Telegram down: retries, FAILED_PERMANENT; protection timing unaffected | REQ-ALR-003 |
| 24 | `RESTART_RECONCILE` | Restart mid-trade: replay, shield state restored, reconcile, READY | REQ-PRT-010, REQ-ACC-007 |
| 25 | `CRASH_MATRIX` | Power cut at each ADR-0011 crash point, then restart twice: no venue byte before `durable_seq`, no duplicate submission, every order resolved by evidence | REQ-A-013, REQ-A-026 |
| 26 | `REPRICE_RACES` | CANCEL_THEN_PLACE: old sell fills while its cancel is pending; new ack before old cancel confirm; amend rejected; disconnect mid-replace; executable sell quantity never exceeds the long | REQ-PRT-004, REQ-PRT-015, REQ-PRT-016 |
| 27 | `FLAT_WITH_ENTRY_WORKING` | BUY 1000 → 200 fill → 200 exit → 300 fill → 300 exit → cancel 500 (delayed cancel ack) → one receipt, one wealth posting, none earlier | REQ-ACC-011 |
| 28 | `FILL_AFTER_FINAL` | Venue reports a quantity-changing execution after CLOSED_FINAL → continuation trade with protection; FINAL receipt unchanged | REQ-ACC-012 |
| 29 | `UNKNOWN_NOT_FOUND_THEN_FILLS` | Accepted order absent from queries for 90 s, then a fill arrives → stays UNKNOWN, reservations held, fill applied and protected; never resent | REQ-A-026 |
| 30 | `SHARED_CONTRACT_ALLOCATIONS` | Two trades on one contract with different targets; manual average beside an automated sell; spread long leg on a contract held long; opposing spread short refused | REQ-A-024, REQ-A-025 |
| 31 | `CONTRACT_ID_SERIES` | SPX AM monthly and SPXW PM on the same date and strike; ES options on two future months; adjusted SPY class → distinct ContractIds, no chart cross-linking | REQ-A-015 |
| 32 | `MARKETABLE_BUY_NO_FILL` | Every L-26 case in 17b | REQ-TEST-012 |
| 33 | `QUOTE_SIDE_STALE` | Fresh ask with a 6 s old bid → not qualified; unchanged quote with feed liveness → qualified; epoch change → not qualified | REQ-MD-014, REQ-MD-015 |
| 34 | `SPREAD_LEG_EXPOSURE_OWNER_AWAY` | Combo leg diverges, owner silent 60 s → remainder cancelled, naked short bought back, long leg held | REQ-SPR-012 |
| 35 | `BUDGET_LEASE_CRASH` | Two accounts request budget at once; crash with leases outstanding; stale summary → no grant; Σ leases ≤ owner budget throughout | REQ-A-027 |
| 36 | `PREFLIGHT_STALE_AT_DISPATCH` | Token issued, then quote, config or mode changes before send → dispatch re-check refuses; Quick mode re-checks too | REQ-API-009 |
| 37 | `EXPIRY_CASH_SETTLEMENT_SPX` | SPXW long held to PM settlement (lane allows); SPX AM monthly with settlement value published next morning | Receipt PROVISIONAL until the settlement value is recorded; one FINAL; no wealth posting before it | REQ-ACC-013 |
| 38 | `EXPIRY_PHYSICAL_SPY_ASSIGNMENT` | SPY put credit spread, short leg ITM at the close, assigned overnight | Combo closed inside the liquidation window when possible; if assigned, stock lot imported as EXTERNAL/UNRESOLVED, CRITICAL, never traded automatically | REQ-ACC-013 |
| 39 | `EXPIRY_ES_EXERCISE_INTO_FUTURE` | ES long call ITM at expiry is exercised | Option lot closed at intrinsic; futures lot in the named month, EXTERNAL/UNRESOLVED; trade FINAL only after the broker report | REQ-ACC-013 |
| 40 | `EXPIRY_EARLY_CLOSE_DAY` | Early-close calendar day (13:00 ET) | Spread EOD, liquidation window and restart blackout move with the calendar; no rule fires at the normal-day time | REQ-MD-017 |
| 41 | `RETURN_METRICS_BY_STRUCTURE` | Long call, put credit spread, iron condor, debit spread, averaged entry | Each receipt shows its named metric and stored denominator; credit spread return on risk = net ÷ (width − credit) × qty × mult | REQ-ACC-004 |
| 42 | `TARGET_RESOLUTION_ORDER` | Lane with VIX-bucket, instrument and base targets set; config changed after entry | The first set value wins with its source persisted; the open trade's target never changes | REQ-SIG-017 |
| 43 | `LIVE_STARTS_IN_DRY_RUN` | Live Go Live active with Dry Run OFF and an open live position; engine restarts | Live Dry Run ON and route SIM after boot; the open position's protection keeps working; automated entries go to the SimBroker; manual orders go to SIM; INFO `mode.started_safe` | REQ-DRY-001 |
| 44 | `GO_LIVE_NEEDS_REAUTH` | Go Live attempted with wrong password, missing TOTP, wrong typed account name, platform not READY, or in paper | Each refused with its reason; Dry Run stays ON; success only when all hold; nothing survives a restart | REQ-DRY-010, REQ-UI-051 |
| 45 | `LIVE_ONLY_VENUE_ENVIRONMENT` | Only Tastytrade linked; no IBKR | No paper environment exists; the account shows LIVE; startup rule applies; first-run wizard does not offer paper trading on it | REQ-G-009 |
| 46 | `CONFIG_RECEIPT_TRUTH` | Lane with VIX-bucket target, custom delta tolerance, rounding mode UP and a cap; config edited mid-trade | The receipt holds every resolved value and source; the open trade keeps its version; the UI shows saved, effective and open-trade versions apart | REQ-CFG-009, REQ-CFG-011 |
| 47 | `NO_SILENT_CLAMP` | Invalid target, missing delta, price off the tick, quantity above a configured cap | Invalid or missing → refusal with a named reason, nothing substituted; tick snap and cap recorded as adjustments `{configured, applied, reason}` | REQ-CFG-010 |
| 48 | `WEALTH_LADDER_ORACLE_5_PLANS` | Scripted wins, losses, partial exits, fee corrections and a seed-floor loss on WM231K, WM232K, WM235K, WM2310K, WM2320K | Engine equals the independent reference calculator to the cent for every week; Plan Statement identity holds; closing book of a week = next opening book | REQ-WM-011, REQ-WM-014 |
| 49 | `PLAN_DEVIATION_RECORDED` | Entry refused by a rail; entry above buying power; 200 of 1,000 filled; tick snap; cap applied; shield reprice | One PLAN_DEVIATION of the right kind each, planned and executed dollars shown side by side; the quantity is never silently reduced | REQ-WM-012 |
| 50 | `WEALTH_PLAN_JOURNEY_COMPLETE` | Run a plan from week 1 to its final week | States move per T-FSM-173 … 180; COMPLETE only after the final roll posting; the completion report equals the postings; no text implies assured completion | REQ-WM-013 |
| 51 | `HISTORY_RESTART_RESUME` | Restart mid-session with partial bars on disk, a gap, and a due scheduled run | Stored bars reloaded; states recomputed (not remembered); fill resumes in priority order; catch-up run at once; entries open on an instrument only when its readiness meets the gate | REQ-MD-019 |
| 52 | `HISTORY_TOPUP_ALL_INSTRUMENTS` | 30-minute scheduler with six enabled instruments, one inactive; one run missed | Every enabled instrument topped up, not only the active one; the missed run raises `marketdata.history_incomplete` and `history_topup_overdue`; the run time is persisted | REQ-MD-020 |
| 53 | `INSTRUMENT_SWITCH_REFILL` | Switch SPX → ES with gaps in ES; SPX holds a position | ES priority 1, gaps refilled, entries on ES blocked until ready, progress shown; SPX keeps updating and its protection is untouched; no instrument unloaded | REQ-MD-021, REQ-MD-012 |
| 54 | `DXFEED_DROP_AND_REPAIR` | DXFeed disconnects 6 minutes, reconnects with a new epoch; token refresh during the repair | Contracts GAPPED, then only the missing span re-requested and COMPLETE; OSS skipped them meanwhile; serialized token store used; IBKR fallback shown only if DXFeed stays down | REQ-MD-023 |
| 55 | `HISTORY_LISTED_LATE_AND_UNAVAILABLE` | A strike listed 40 minutes ago; a strike the vendor cannot supply | LISTED_LATE scanned only after live bars reach the minimum; VENDOR_UNAVAILABLE named and excluded; no bar is invented or interpolated; coverage shows both numbers | REQ-MD-018, REQ-MD-022 |

### 3b. Final regression coverage for the three areas the third review named

| Area | Scenarios and tests that must stay green in every slice from S2 on |
|---|---|
| Late fills | 27 `FLAT_WITH_ENTRY_WORKING` (delayed cancel ack), 28 `FILL_AFTER_FINAL`, 29 `UNKNOWN_NOT_FOUND_THEN_FILLS`, `R2-DECLARE-DEAD-LATEFILL`, `R3-WATCH-HISTORY-ONLY`, `R3-WATCH-TERMINAL-STATUS`, `R3-WATCH-EXPIRY`, T-FSM-035 (fill before cancel confirm), T-FSM-138, T-FSM-161 |
| Assignment, exercise and settlement | 37 – 40, T-FSM-164 … 167, venue cells "Expiration: exercise, assignment and cash-settlement reporting" |
| Overlapping protective orders | 8 `CANCEL_REPLACE_FILL_RACE`, 26 `REPRICE_RACES`, `R2-SELL-SUM`, T-FSM-146 … 151, 158, 159, L-19 and L-20 fixtures |

### 3c. Alert regression suite (A1 v3.1 workbook, Alert Regression sheet)

AT-01 … AT-36 are adopted unchanged as the alerts slice acceptance suite; their setups and
assertions live in `docs/baseline/parity-v3.1-csv/Alert_Regression.csv`. AT-11 (a 30 s Telegram
stall never delays exits) and AT-17 also run in the protection slice. AT-02 (no financial module
calls a message provider) is an S0 architecture test.

### 3a. Second-review adversarial tests (2026-11-14)

Each is a planned test. Status stays NOT_TESTED until it runs in CI against engine code.

| Test | Scenario | Required result | Requirements | Slice |
|---|---|---|---|---|
| `R2-SELL-SUM` | Two distinct live SELL 200 orders against a 200 long, including on a venue whose adapter claims ATOMIC_AMEND | `executable_sell_qty` = 400; OVERLAP_DETECTED; quarantine; no further sell | REQ-PRT-015, REQ-PRT-018 | S3 |
| `R2-ENV-ISOLATION` | Same account text, contract and native exec ID in paper and live | Separate accounts, allocations and executions; no cross-book dedupe | REQ-A-029 | S2 |
| `R2-EXEC-ID-SCOPE` | Same native execution ID from two accounts and two brokers, then a correction on one | Each booked once; correction lineage kept on the right one | REQ-ACC-001, REQ-A-029 | S2 |
| `R2-IBKR-NATIVE-ID` | New connection `nextValidId`, crash, reconnect with a lower `nextValidId`, amend, open-order recovery, `permId` mapping | Native IDs never reused (pool restarts above the journaled maximum); UUID ↔ int ↔ permId mapping exact; no guessed lookup | REQ-A-028 | S0b |
| `R2-DECLARE-DEAD-LATEFILL` | Owner records an off-platform resolution, position snapshot matches, then a late execution arrives | Quarantine and risk kept in the watch; late fill applied once and protected; no duplicate entry or exit | REQ-A-026 | S3 |
| `R3-WATCH-HISTORY-ONLY` | Off-platform resolution, then execution history and open orders both show nothing for the order before expiry; later the order fills | Watch kept (T-FSM-169), risk still reserved and the key quarantined; the late fill is applied and protected once | REQ-A-026 | S3 |
| `R3-WATCH-TERMINAL-STATUS` | Venue's certified lookup returns the order CANCELLED with filled qty 30, ledger has 20 | Watch kept until the missing 10 are recovered from history; then released (T-FSM-162) | REQ-A-026 | S3 |
| `R3-WATCH-EXPIRY` | Contract expires with the watch open; post-expiry position equals ledger after the report window | Watch released (T-FSM-168); not before the window | REQ-A-026, REQ-ACC-013 | S3 |
| `R2-LEASE-EXPIRE-OPEN` | Owner budget 1,000; account A commits 800 in an open trade; A's lease expires; B asks for 800 | B refused; only A's unspent 200 returned. Repeated with a partial entry, an open spread and an UNKNOWN protective order | REQ-A-027 | S2 |
| `R2-FIRST-FILL-SNAPSHOT-LAG` | BUY 200 confirmed, last broker snapshot (older than the fill) shows 0 | Protective SELL 200 handed off within budget; trace `bound_source=ledger, snapshot_stale`; no oversell | REQ-PRT-017 | S3 (hard acceptance) |
| `R2-LIVE-DRY-MANUAL` | Live, Auto Dry Run on, manual BUY | Route badge shows the live account in red; confirmation starts `REAL ORDER`; first order after a route change refused until confirmed | REQ-DRY-009, REQ-UI-050 | S4 (UI: now) |
| `R2-AUTO-SPREAD-OWNER-AWAY` | Uncovered short reported, already closed outside Intellect before 60 s | Fresh position shows flat → no BUY sent; alert resolved | REQ-SPR-013 | S6 |
| `R2-MID-VS-TRADE-BARS` | Live MID 5m bars plus vendor TRADE 5m history for one contract | Kept as two series; indicators and VOG read only one; TRADE bars do not count toward 200 | REQ-MD-006 | S1 |
| `R2-GATE-DEPENDENCY` | Start S0 with `DESIGN_FROZEN` and no prior benchmarks | S0 harness builds and runs; no adapter can reach a broker; trading slices stay locked until `S0_CERTIFIED` | REQ-MOCK-007 | S0 |
| `R2-FEATURE-144` | The reviewer's 144-row baseline against 29-parity-register | Every baseline ID mapped or carries an owner-signed deferral | REQ-UI-049 | before `DESIGN_FROZEN` |

## 4. Test ID areas

`T-A` architecture · `T-ACC` accounting · `T-MD` market data · `T-SIG` signals ·
`T-PRT` protection · `T-SPR` spreads · `T-WM` wealth · `T-DRY` dry run · `T-ALR` alerts ·
`T-CFG` config · `T-API` endpoint contracts · `T-SEC` security · `T-REL` release ·
`T-UI` interface · `T-PERF` performance · `T-FSM` state transitions · `T-L` V1 lessons ·
`T-TEST` meta (shadow, certification) · `T-PAR` V1 parity (29-parity-register).
